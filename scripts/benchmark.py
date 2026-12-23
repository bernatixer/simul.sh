#!/usr/bin/env python3
"""Compare macOS process footprints with the same ten idle Ghostty shells."""

import argparse
import ctypes
import json
import os
from pathlib import Path
import plistlib
import signal
import statistics
import subprocess
import tempfile
import time
import uuid

SHELL = r"""#!/bin/sh
if [ "$1" = -l ]; then
    case "$*" in
        *'command -v'*) echo /usr/bin/false ;;
        *) echo "PATH=/usr/bin:/bin" ;;
    esac
    exit 0
fi
case "$PWD/" in
    "${0%/*}/fixture.d"/*) ;;
    *) exit 2 ;;
esac
printf '%s\n' "$$" > pid
printf '%s\n' "$@" > arguments
printf '%s\n' "$$" >> children
printf 'ready %s\n' "$$"
while IFS= read -r line; do
    printf 'received-%s\n' "$line"
    printf '%s\n' "$line" >> received
    case "$line" in
        work) printf '\033]9;4;1;43\007' ;;
        wait) printf '\033]777;notify;Fixture;Waiting\007' ;;
        finish) printf '\033]9;4;0\007' ;;
        reply)
            printf '\033]9;4;0\007'
            while [ ! -f remind ]; do sleep 0.1; done
            printf '\033]777;notify;Claude Code;Claude is waiting for your input\007reminder sent\n'
            ;;
        exit) exit 0 ;;
    esac
done
"""


def footprint(pid):
    # rusage_info_v0 starts with a 16-byte UUID followed by ten uint64_t fields.
    usage = (ctypes.c_uint64 * 12)()
    if ctypes.CDLL(None, use_errno=True).proc_pid_rusage(pid, 0, ctypes.byref(usage)) != 0:
        raise OSError(ctypes.get_errno(), "proc_pid_rusage")
    return usage[9] / 1024**2


def running(pid):
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


def wait_for(predicate, seconds=10, message="test copy timed out", interval=0.01):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if predicate():
            return
        time.sleep(interval)
    raise RuntimeError(message)


class TestCopy:
    def __init__(self, bundle, data, agents=()):
        self.app = Path(bundle).resolve()
        self.data = Path(data).resolve()
        self.token = "simul-test-" + str(uuid.uuid4())
        self.shell = self.data / "fixture"
        self.root = self.data / "fixture.d"
        self.log = self.data / "devlog"
        self.errors = self.data / "stderr"
        self.pid = None
        self.agents = agents
        self.version = plistlib.loads((self.app / "Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
        self.rust = self.version != "0.12.0"

    def __enter__(self):
        self.root.mkdir(exist_ok=True)
        self.shell.write_text(SHELL)
        self.shell.chmod(0o700)
        # Swift probes the login shell during setup. Run the same script once
        # for both apps so only one side doesn't pay for a brand new executable.
        subprocess.run([self.shell, "-l", "-c", "/usr/bin/env"], check=True,
                       stdout=subprocess.DEVNULL)
        path = "/usr/bin:/bin"
        if self.agents:
            path = f"{self.data}:{path}"
            for name in self.agents:
                stub = self.data / name
                stub.write_text(SHELL)
                stub.chmod(0o700)
        env = dict(SIMUL_DATA_DIR=self.data, SIMUL_DEV_HOOKS=1, SIMUL_TEST_MODE=1,
                   SHELL=self.shell, PATH=path, HISTFILE="/dev/null")
        offset = self.log.stat().st_size if self.log.exists() else 0
        args = ["open", "-n", "-g", "--stderr", str(self.errors)]
        for key, value in env.items():
            args.extend(["--env", f"{key}={value}"])
        subprocess.run(args + [str(self.app), "--args", self.token], check=True)
        self.pid = int(subprocess.check_output(
            ["pgrep", "-n", "-f", f"Simul.app/Contents/MacOS/Simul.*{self.token}"]))
        try:
            if self.rust:
                wait_for(lambda: self.log.exists() and b"ready" in self.log.read_bytes()[offset:])
            time.sleep(2)
            if not self.owned():
                raise RuntimeError("Simul exited during launch")
        except BaseException:
            self.close()
            raise
        return self

    def owned(self):
        if not self.pid:
            return False
        command = subprocess.run(["ps", "-p", str(self.pid), "-o", "command="],
                                 capture_output=True, text=True).stdout
        return self.token in command and "Simul.app/Contents/MacOS/Simul" in command

    def send(self, commands):
        if not self.owned():
            raise RuntimeError("Test copy has exited")
        offset = self.log.stat().st_size if self.log.exists() else 0
        (self.data / "devcmd").write_text(commands + "\n")
        start = time.monotonic_ns()
        os.kill(self.pid, signal.SIGUSR1)
        return offset, start

    def reply(self, commands, offset):
        def output():
            return self.log.read_bytes()[offset:].decode(errors="replace") if self.log.exists() else ""

        wait_for(lambda: "done" in output().splitlines(), message=f"No reply to {commands!r}")
        return output()

    def cmd(self, commands):
        offset, _ = self.send(commands)
        return self.reply(commands, offset)

    def status(self):
        return json.loads(self.cmd("status").splitlines()[0])

    def add(self, i):
        folder = self.root / f"shell-{i}"
        folder.mkdir(exist_ok=True)
        command = f"session shell {folder}"
        offset, start = self.send(command)
        pid = folder / "pid"
        wait_for(lambda: pid.exists() and pid.stat().st_size, interval=0.001,
                 message=f"Shell {i} did not start")
        elapsed = (time.monotonic_ns() - start) / 1e6
        self.reply(command, offset)
        return elapsed

    def close(self):
        if self.owned():
            os.kill(self.pid, signal.SIGTERM)
            wait_for(lambda: not self.owned(), message="Test copy did not close")
        for path in self.root.glob("*/children"):
            for child in map(int, path.read_text().splitlines()):
                wait_for(lambda: not running(child), message=f"Shell {child} still running")
            path.unlink()
        for path in self.root.glob("*/pid"):
            path.unlink()

    def __exit__(self, exc, value, trace):
        if exc and self.errors.exists():
            print(self.errors.read_text()[-1600:])
        self.close()


def measure(bundle):
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp, TestCopy(bundle, tmp) as app:
        if not app.rust:
            # SwiftUI can defer its first window when the display is locked.
            if "window id=" not in app.cmd("window\nsize 1440 900\nwait 0.3\nlayout"):
                raise RuntimeError("The Swift window did not open")
        else:
            width, height = app.status()["size"]
            if abs(width - 1440) > 1 or abs(height - 900) > 1:
                raise RuntimeError(f"Unexpected Rust viewport {width} x {height}")
        binary = app.app / "Contents/MacOS/Simul"
        result = dict(version=app.version, executable_bytes=binary.stat().st_size,
                      bundle_bytes=sum(f.stat().st_size for f in app.app.rglob("*") if f.is_file()))
        launches = []
        for i in range(11):
            if i:
                launches.append(app.add(i))
            if i not in (0, 1, 5, 10):
                continue
            time.sleep(3)
            sizes = []
            cpu = []
            for _ in range(7):
                sizes.append(footprint(app.pid))
                cpu.append(float(subprocess.check_output(["ps", "-p", str(app.pid), "-o", "%cpu="])))
                time.sleep(0.25)
            pids = {int(f.read_text()) for f in app.root.glob("*/pid")}
            if len(pids) != i or not all(running(pid) for pid in pids):
                raise RuntimeError("Shell count changed")
            result[i] = dict(mib=round(statistics.median(sizes), 2), cpu=statistics.median(cpu))
            print(app.version, i, result[i], flush=True)

        result["launch_ms"] = [round(ms, 2) for ms in launches]
        if app.rust:
            state = app.status()
            if len(state["live"]) != 10 or state["frames"] != [state["visible"]]:
                raise RuntimeError("Expected ten terminals and one visible frame")
        for i in range(1, 11):
            app.cmd(f"select shell-{i}\nwait 0.25\ntype check{i}\npress return\nwait 0.2")
            if f"received-check{i}" not in app.cmd("screen").splitlines():
                raise RuntimeError(f"Shell {i} did not echo input")
            if app.rust:
                state = app.status()
                if state["visible"] not in state["frames"]:
                    raise RuntimeError(f"Shell {i} has no frame")
        return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("swift", type=Path)
    parser.add_argument("rust", type=Path)
    parser.add_argument("--rounds", default=3, type=int)
    args = parser.parse_args()
    results = []
    for n in range(args.rounds):
        pair = [args.swift, args.rust]
        for app in pair[::-1] if n % 2 else pair:
            results.append(measure(app))
    print(json.dumps(results))
