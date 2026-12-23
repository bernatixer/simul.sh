#!/usr/bin/env python3
"""Exercise the packaged Rust app with real PTYs and disposable local CLIs."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
from benchmark import TestCopy, wait_for


def check_updates(tmp):
    executable = str(Path(tmp) / "updates-test")
    root = Path(__file__).resolve().parent.parent
    subprocess.run(["/usr/bin/clang", "-fobjc-arc", "-Wall", "-Wextra", "-Werror",
                    "-O2", "-mmacosx-version-min=14.0", "-framework", "AppKit",
                    "native/updates_test.m", "-o", executable], cwd=root, check=True)
    subprocess.run([executable], check=True)
    print("Passed update checks with local release data")


def check_clipboard(tmp):
    executable = str(Path(tmp) / "clipboard-test")
    root = Path(__file__).resolve().parent.parent
    subprocess.run(["/usr/bin/clang", "-fobjc-arc", "-Wall", "-Wextra", "-Werror",
                    "-O2", "-mmacosx-version-min=14.0", "-IVendor/Ghostty/zig-out/include",
                    "-framework", "AppKit", "-framework", "ImageIO", "-framework", "CoreGraphics",
                    "native/clipboard_test.m", "-o", executable], cwd=root, check=True)
    subprocess.run([executable], check=True)
    print("Passed clipboard tests on a private pasteboard")


def check_window(app):
    app.add(1)
    first = app.status()["visible"]
    app.add(2)
    second = app.status()["visible"]
    initial = app.status()["live"]
    assert set(initial) == {first, second}

    def keys(sequence):
        app.cmd(sequence + "\nwait 0.2")
        state = app.status()
        assert not state["errors"] and not state["storage"], state
        return state

    assert not keys("key 11 1048576 b")["sidebar"]
    assert keys("key 11 1048576 b")["sidebar"]
    assert keys("key 18 1048576 1")["visible"] == first
    wait_for(lambda: app.status()["frames"] == [first], message="Hidden frame retained")
    assert keys("key 48 262144 tab")["visible"] == second
    assert second in app.status()["frames"]
    # Send Space by key code so AppKit supplies the text from its reusable buffer.
    keys("key 0 0 a\nkey 49 0\nkey 0 0 a\nkey 36 0 return")
    assert "received-a a" in app.cmd("screen")
    assert "received-a" not in app.cmd("screen shell-1")
    assert app.status()["live"] == initial

    assert keys("key 45 1179648 n")["draft"] == "claude"
    assert keys("key 48 131072 tab")["draft"] == "shell"
    folder = app.root / "other project"
    folder.mkdir()
    app.cmd(f"directory {folder}\ndirectory")
    state = keys("key 11 0 b\nkey 36 0 return")
    assert state["selected"] == "b" and len(state["live"]) == 3, state
    parent, child = state["sessions"][1:]
    assert child["workingDirectory"] == str(folder)
    wait_for(lambda: (folder / "pid").exists(), message="Shell did not start in the selected folder")
    assert parent["folderID"] == child["folderID"]
    keys("rename")
    assert keys("key 8 0 c\nkey 53 0 escape")["selected"] == "b"
    keys("rename")
    assert keys("key 8 0 c\nkey 36 0 return")["selected"] == "c"
    state = keys("key 13 1048576 w")
    assert state["sessions"][2]["isArchived"] and state["live"] == initial
    state = keys("select c\nkey 0 1179648 a")
    assert not state["sessions"][2]["isArchived"]
    assert state["visible"] == child["id"]
    state = keys("type exit\npress return")
    wait_for(lambda: app.status()["sessions"][2]["isArchived"], message="Exit did not archive")
    state = keys("select shell-2\nsleep")
    assert state["sessions"][1]["sleptAt"] and second not in state["live"]
    state = keys("select shell-2")
    assert state["visible"] == second and state["live"][second] != initial[second]
    assert second in keys("type work\npress return")["working"]
    keys("type wait\npress return\nselect shell-1")
    state = app.status()
    assert second in state["waiting"] and second not in state["working"], state
    assert second not in keys("select shell-2")["waiting"]
    keys("type finish\npress return")
    state = keys("resize\nnew\nkey 13 1048576 w")
    assert state["visible"] == second and len(state["live"]) == 2

    pending = app.root / "cancelled"
    pending.mkdir()
    state = keys(f"session shell {pending}\nclose")
    assert state["sessions"][-1]["isArchived"] and not (pending / "pid").exists()
    assert set(state["live"]) == {first, second}
    return first, second


def check_claude_reminder(app, folder, session_id):
    app.cmd("type work\npress return\ntype reply\npress return\nselect shell-1")
    wait_for(lambda: session_id in app.status()["waiting"], message="Missing completion alert")
    app.cmd("select claude\nselect shell-1")
    assert session_id not in app.status()["waiting"]

    # Claude sends this reminder without any new input from the user.
    (folder / "remind").touch()
    wait_for(lambda: "reminder sent" in app.cmd("screen claude"), message="Missing idle reminder")
    app.cmd("wait 0.2")
    assert session_id not in app.status()["waiting"], "A read reply became unread again"

    app.cmd("select claude\ntype work\npress return\ntype finish\npress return\nselect shell-1")
    wait_for(lambda: session_id in app.status()["waiting"], message="Missing next completion alert")
    app.cmd("select claude")


def check_agents(app):
    for name in app.agents:
        folder = app.root / name
        folder.mkdir()
        app.cmd(f"session {name} {folder}")
        wait_for(lambda: (folder / "arguments").exists(), message=f"{name} did not launch")
        args = (folder / "arguments").read_text().splitlines()
        session = app.status()["sessions"][-1]
        assert session["agentID"] == name
        if name == "claude":
            assert args == ["--session-id", session["id"].lower()]
            check_claude_reminder(app, folder, session["id"])
        elif name == "codex":
            assert 'tui.terminal_title=["run-state"]' in args
        assert not any("dangerously" in arg for arg in args)
        app.cmd("type exit\npress return")
        wait_for(lambda: app.status()["sessions"][-1]["isArchived"], message=f"{name} exit")


def run(bundle):
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        check_updates(tmp)
        check_clipboard(tmp)
        with TestCopy(bundle, tmp, ("claude", "codex", "opencode")) as app:
            first, second = check_window(app)
            print("Passed keyboard, focus, frame release, folders, rename, archive, sleep and attention")
            check_agents(app)
            app.cmd("settings\nwait 0.3")
            assert not app.status()["errors"]
            saved = json.loads((app.data / "sessions.json").read_text())
            assert saved["version"] == 1 and len(saved["sessions"]) == 7
            app.cmd("quit")
            wait_for(lambda: not app.owned(), message="Quit did not close the app")
        with TestCopy(bundle, tmp) as app:
            state = app.status()
            assert state["visible"] == first and list(state["live"]) == [first]
            assert state["sessions"] == json.loads((app.data / "sessions.json").read_text())["sessions"]
            assert state["sessions"][1]["id"] == second
            app.cmd("select shell-2\nwait 0.3")
            assert app.status()["visible"] == second
            # A second writer must block both the save and the pending launch.
            database = app.data / "sessions.json"
            previous = database.read_bytes()
            foreign = previous + b"\n"
            database.write_bytes(foreign)
            blocked = app.root / "external"
            blocked.mkdir()
            app.cmd(f"session shell {blocked}\nwait 0.2")
            state = app.status()
            assert state["storage"] and state["errors"] and not (blocked / "pid").exists()
            assert database.read_bytes() == foreign
            database.write_bytes(previous)
            app.cmd("close")
            assert not app.status()["storage"]
        print("Passed CLI arguments, exit, quit, session restore and child cleanup")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run this test without Python's -O flag.")
    run(Path(sys.argv[1]) if len(sys.argv) > 1 else Path("Build/Simul.app"))
