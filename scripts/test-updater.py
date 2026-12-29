#!/usr/bin/env python3
"""Exercise the real Sparkle driver against disposable, locally signed app bundles."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import plistlib
import signal
import subprocess
import tempfile
import threading
import time
import uuid


def run(*args):
    subprocess.run(args, check=True)


def build(app, sdk, info):
    contents = app / "Contents"
    mac = contents / "MacOS"
    mac.mkdir(parents=True)
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    run("ditto", sdk / "Sparkle.framework", contents / "Frameworks/Sparkle.framework")
    run("clang", "-fobjc-arc", "-Wall", "-Wextra", "-Werror", "-DSIMUL_SPARKLE",
        "-mmacosx-version-min=14.0", "-F", sdk, "-framework", "Sparkle", "-framework", "AppKit",
        "-Wl,-rpath,@executable_path/../Frameworks", "native/installer.m", "native/installer_test.m",
        "-o", mac / "UpdateProbe")
    run("codesign", "--force", "--sign", "-", app)


def exercise(root, sdk, url, key, public, scenario):
    work = root / scenario
    app = work / "UpdateProbe.app"
    feed = root / "www/appcast.xml"
    archive = root / "www/Simul-0.0.2.zip"
    log = work / "events"
    info = plistlib.loads(Path("Support/Info.plist").read_bytes())
    info.update(CFBundleName="UpdateProbe", CFBundleDisplayName="UpdateProbe",
                CFBundleExecutable="UpdateProbe", CFBundleIdentifier="sh.simul.probe." + uuid.uuid4().hex,
                SUPublicEDKey=public, TestLog=str(log), TestURL=url, LSUIElement=True,
                CFBundleShortVersionString="0.0.1", CFBundleVersion="1")
    build(app, sdk, info)
    new = work / "new/UpdateProbe.app"
    run("ditto", app, new)
    info.update(CFBundleShortVersionString="0.0.2", CFBundleVersion="2")
    plist = new / "Contents/Info.plist"
    plist.write_bytes(plistlib.dumps(info))
    run("codesign", "--force", "--sign", "-", new)
    archive.unlink(missing_ok=True)
    run("ditto", "-c", "-k", "--keepParent", new, archive)
    run("scripts/sign-update.sh", archive, feed, url, "--ed-key-file", key)
    if scenario == "bad-feed":
        feed.write_bytes(feed.read_bytes().replace(b"<title>", b"<title>Changed ", 1))
    if scenario == "bad-zip":
        data = bytearray(archive.read_bytes())
        data[len(data) // 2] ^= 1
        archive.write_bytes(data)
    run("open", "-n", "-g", "--env", f"SIMUL_DATA_DIR={work}", app)
    events = []
    try:
        until = time.monotonic() + 40
        while time.monotonic() < until:
            if log.exists():
                events = [line.partition(" ")[2] for line in log.read_text().splitlines()]
                if "0.0.2" in events or "Retry update" in events:
                    break
            time.sleep(0.1)
        print(scenario, [e for e in events if not e.endswith("%")], flush=True)
        version = plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleVersion"]
        if scenario == "valid":
            assert version == "2" and events[-1] == "0.0.2"
            assert any(e.endswith("%") for e in events)
            assert events.count("Restart now") == 2 and "Cancelled" in events and "Confirmed" in events
        else:
            assert version == "1" and "Retry update" in events and "Restart now" not in events
    finally:
        if log.exists():
            for pid in {int(line.split()[0]) for line in log.read_text().splitlines()}:
                cmd = subprocess.run(["ps", "-p", str(pid), "-o", "comm="], text=True, capture_output=True)
                if cmd.stdout.strip() == str(app / "Contents/MacOS/UpdateProbe"):
                    os.kill(pid, signal.SIGTERM)


def main():
    os.chdir(Path(__file__).resolve().parents[1])
    sdk = Path(subprocess.check_output(["scripts/sparkle.sh"], text=True).strip())
    with tempfile.TemporaryDirectory(dir=Path("Build").resolve()) as tmp:
        root = Path(tmp)
        key = root / "test.key"
        # This temporary key never enters the login Keychain or the served directory.
        public = subprocess.check_output(["swift", "-e", """
            import Foundation
            import CryptoKit
            let key = Curve25519.Signing.PrivateKey()
            try key.rawRepresentation.base64EncodedData().write(to: URL(fileURLWithPath: CommandLine.arguments.last!))
            print(key.publicKey.rawRepresentation.base64EncodedString())
        """, str(key)], text=True).strip()
        (root / "www").mkdir()
        handler = partial(SimpleHTTPRequestHandler, directory=str(root / "www"))
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as http:
            threading.Thread(target=http.serve_forever, daemon=True).start()
            for scenario in ("valid", "bad-feed", "bad-zip"):
                exercise(root, sdk, f"http://127.0.0.1:{http.server_port}", key, public, scenario)
            http.shutdown()


if __name__ == "__main__":
    main()
