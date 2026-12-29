# Contributing to Simul

Build steps are in the [README](README.md). [AGENTS.md](AGENTS.md) covers
live sessions and releases. Keep a test copy separate from the installed app.

## How it works

The Rust app starts in `src/main.rs`. Cargo builds the app and compiles the
Objective-C files in `native/` with Apple's Clang. The last Swift version
is available at the [v0.12.0 tag](https://github.com/bernatixer/simul.sh/tree/v0.12.0).

- `src/ui/` draws the GPUI views. `actions.rs` handles user input.
  `mac.rs`, `native/mac.m` and `native/settings.m` connect the window to
  AppKit controls, menus, preferences and notifications.
- `native/updates.m` checks the public GitHub release list. The
  [latest release endpoint](https://docs.github.com/en/rest/releases/releases#get-the-latest-release)
  skips prereleases, which would hide every 0.x build from `scripts/release.sh`.
  Checks use the bundle version and accept published `vX.Y.Z` tags.
- `native/installer.m` connects the sidebar and Settings to Sparkle. Only
  packaged builds link the framework. Simul starts the download on click
  and waits for **Restart now** before asking macOS to quit and relaunch.
- `model.rs` owns the session list and its order. `store.rs` reads and
  writes the same versioned JSON as 0.12.0. It holds a lock on the data
  folder and checks the previous contents before replacing the file.
- `sessions.rs` owns terminal lifetimes. `launch.rs` resolves the login
  environment and builds the command on a worker. A launch can attach a
  terminal only while its original request is current.
- `terminal.rs` owns one Ghostty surface per live session. `native/terminal.m`
  and `native/clipboard.m` call the vendored C API. A hidden terminal keeps
  its PTY and drops the last Metal frame. `activity.rs` handles turn and
  notification events. `usage.rs` queries provider limits.

## Session behavior

- **Resume.** Each session is tied to one exact conversation, never "the
  latest in this folder": Claude gets the session's UUID (`--session-id`,
  later `--resume`); Codex's thread is found afterwards and resumed by id, or
  the session starts fresh. OpenCode and shells always start fresh.
- **Attention.** Simul highlights sessions you aren't looking at that finished a
  turn, sent a notification, rang the bell, or finished a shell command.
- **Limits.** Asked of the agents themselves (`claude /usage` in safe mode,
  `codex app-server`); nothing shown for token-priced plans.
- **Environment.** Agents get your login shell's PATH and never inherit
  whatever launched Simul (e.g. another agent's `CLAUDE_CODE_*` variables).
- **Look.** Fonts, colors and keys come from `~/.config/ghostty/config`; the
  window takes its colors from the terminal background.

## Vendored Ghostty

`Vendor/Ghostty` is a submodule pinned to an exact commit and never edited in
place. `scripts/build-ghostty.sh` applies the patches in `Vendor/patches`:
`runtime-metallib.patch` so it builds without Xcode (Metal shaders compile at
runtime, and `libghostty.a` is installed directly instead of as an
xcframework), and `hyperlink-at.patch`, which lets Simul ask whether a cell
is an OSC 8 link. To upgrade,
bump the submodule, refresh the patch, rebuild, and smoke-test agents, vim,
Unicode, mouse, clipboard, IME and resize.

## Testing the interface

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
scripts/build-app.sh
python3 -B scripts/test-app.py
python3 -B scripts/test-updater.py
```

The Python checks open a separate process with a private temporary directory,
test CLIs and a restricted PATH. They check ownership before signaling the
process. The Rust driver in `src/dev.rs` requires `SIMUL_TEST_MODE=1`,
`SIMUL_DEV_HOOKS=1` and an absolute `SIMUL_DATA_DIR`. Test mode skips the
login probe, provider usage checks and conversation discovery.

The updater test serves local updates for a disposable AppKit app.
It uses Swift and CryptoKit to generate a temporary key. It checks
restart cancellation, relaunch and rejection of modified feeds and ZIPs.

To compare against 0.12.0, unpack that release into a separate directory.
The benchmark runs each app with zero, one, five and ten shells. It checks
that each shell is still running and echoes input after switching.

```sh
ditto -x -k Build/Simul-0.12.0.zip Build/Swift-0.12.0
python3 -B scripts/benchmark.py Build/Swift-0.12.0/Simul.app Build/Simul.app --rounds 4
```

## Signing updates

Update the package version in `Cargo.toml` and `Cargo.lock` together before a
release. The bundle version comes from Cargo. The release script checks it
against the requested tag.

`scripts/sparkle.sh` downloads the pinned Sparkle distribution into
`Build/` and checks its SHA-256 digest. The release script checks the
public key for the `sh.simul.app` Keychain account against `SUPublicEDKey`
in `Support/Info.plist`. Sparkle’s `generate_appcast` signs the ZIP and
`appcast.xml` together. Approve the Keychain prompt on the release Mac
if asked. A dry run signs both files locally without publishing.

Keep the same signing key across releases. A new release Mac needs the
existing key. See [Sparkle’s signing instructions](https://sparkle-project.org/documentation/).
The app itself still uses ad hoc code signing. Versions through 0.15.1
need one manual update to a build that includes Sparkle.
