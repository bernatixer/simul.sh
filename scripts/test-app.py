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
    def unread():
        return session_id in app.status()["waiting"]

    def ask(text):
        message = {"stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}
        record = dict(timestamp="2099-01-01T00:00:00Z", type="assistant", message=message)
        with (app.data / f"{session_id.lower()}.jsonl").open("a") as out:
            print(json.dumps(record), file=out)
        wait_for(lambda: app.status()["cards"].get(session_id, {}).get("report", {}).get("notice")
                 == {"Question": text}, message="Missing question on Claude card")

    # Read a question before the terminal's completion timer fires.
    app.cmd("type work\npress return\ntype reply\npress return\nselect shell-1")
    ask("Deploy now?")
    wait_for(unread, message="Missing question alert")
    app.cmd("select claude\nselect shell-1\nwait 2.8")
    assert not unread(), "Completion repeated the question alert"

    (folder / "remind").touch()
    wait_for(lambda: "reminder sent" in app.cmd("screen claude"), message="Missing idle reminder")
    app.cmd("wait 0.2")
    assert not unread(), "A read reply became unread again"

    (folder / "remind").unlink()
    app.cmd("select claude\ntype work\npress return\ntype reply\npress return\nselect shell-1")
    wait_for(unread, message="Missing next completion alert")
    app.cmd("select claude\ntype draft\nselect shell-1")
    (folder / "remind").touch()
    wait_for(lambda: app.cmd("screen claude").count("reminder sent") == 2)
    app.cmd("wait 0.2")
    assert not unread(), "Typing a draft let the idle reminder through"
    ask("Run the tests?")
    assert not unread(), "A late transcript repeated the completion alert"
    app.cmd("select claude\npress return")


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
            assert 'tui.terminal_title=["run-state","thread-id"]' in args
        assert not any("dangerously" in arg for arg in args)
        app.cmd("type exit\npress return")
        wait_for(lambda: app.status()["sessions"][-1]["isArchived"], message=f"{name} exit")


def check_cards(app):
    folder = app.root / "shared"
    folder.mkdir()
    prefix = "01a2a852-7519-79a1-b36e-4cce5"
    codex = app.data / "codex"
    events = r"""
        ask)
            printf '\033]0;Working | THREAD...\007'
            printf 'Reason: Deploy to staging?\n'
            printf '\033]9;Approval requested: example\007'
            ;;
        idle)
            printf '\033[2J\033[H\033[20;1H3 background terminals running · /ps to view\n'
            printf '\033]0;Ready | THREAD...\007'
            ;;
        clear) printf '\033[2J\033[H' ;;
    """.replace("THREAD", prefix)
    codex.write_text(codex.read_text().replace("        work)", events + "\n        work)"))

    def launch(name):
        app.cmd(f"session {name} {folder}")
        sid = app.status()["sessions"][-1]["id"]
        wait_for(lambda: sid in app.status()["live"])
        return sid

    def append(thread, **record):
        with (app.data / f"{thread}.jsonl").open("a") as out:
            print(json.dumps(dict(timestamp="2099-01-01T00:00:00Z", **record)), file=out)

    def card(sid):
        return app.status()["cards"].get(sid, {})

    claude = launch("claude")
    codex = launch("codex")
    app.cmd("type ask\npress return")
    wait_for(lambda: card(codex).get("alert") == {"Approval": "Deploy to staging?"})
    app.cmd(f"select {claude}\nselect {codex}\nkey 125 0")
    assert card(codex)["alert"], "Viewing or navigating dismissed approval"
    app.cmd("key 16 0 y")
    wait_for(lambda: card(codex)["alert"] is None, message="Approval shortcut left a stale question")
    app.cmd("press return\ntype idle\npress return")
    for n in range(4):
        item = dict(type="SubAgentActivity", kind="started", agent_thread_id=str(n), agent_path=f"/root/a{n}")
        append(prefix, type="event_msg", payload=dict(type="item_completed", item=item))
    append(claude.lower(), type="user", message={"content": [{"tool_use_id": "0", "type": "tool_result"}]},
           toolUseResult={"backgroundTaskId": "server"})
    wait_for(lambda: len(card(codex)["report"]["agents"]) == 4 and card(codex)["terminals"] == 3,
             message="Missing idle work badges")
    wait_for(lambda: "server" in card(claude).get("report", {}).get("shells", {}))
    assert not card(claude)["report"]["agents"] and not card(codex)["report"]["shells"]
    app.cmd("type clear\npress return")
    wait_for(lambda: card(codex)["terminals"] == 0)
    app.cmd("sleep")
    assert codex not in app.status()["cards"]
    assert "server" in card(claude)["report"]["shells"]
    assert "server" not in (app.data / "sessions.json").read_text()


def run(bundle):
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        with TestCopy(bundle, tmp, ("codex", "claude")) as app:
            check_cards(app)
        print("Passed approvals, background work and session isolation")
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
