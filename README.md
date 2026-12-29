<img src="docs/assets/banner.png" alt="Simul: one player, many boards" width="100%">

# Simul

**One player, many boards.** A native macOS app for running several coding
agents side by side — Claude Code, Codex, OpenCode or a plain shell — each in
a real terminal, one keystroke apart (`⌘1`…`⌘9`).

Named after a chess *simul*, where one player walks between many boards and
plays wherever a move is waiting. [simul.sh](https://simul.sh)

- **Real terminals.** Every session is a [Ghostty](https://ghostty.org)
  terminal running the agent's own CLI, with your login, config and MCPs —
  Simul never talks to provider APIs or touches credentials.
- **Picks up where you left off.** Each session reopens its own conversation.
- **Knows what needs you.** Sessions show when an agent is working and when
  it's done; plan limits for Claude and Codex sit at the bottom.

Early and personal: macOS 14+, Apple Silicon. [FEATURES.md](FEATURES.md) lists
everything it does; [CHANGELOG.md](CHANGELOG.md) what changed when.

## Building

Simul uses Rust and GPUI. It links Ghostty 1.4.0 directly.
The first app build downloads and verifies Sparkle for in-app updates.
Install Apple's Command Line Tools and [rustup](https://rustup.rs/).
`rust-toolchain.toml` selects Rust 1.100.1 in this checkout. Ghostty needs
Zig 0.17.0. You can build the app without Xcode or Swift.

```sh
git submodule update --init Vendor/Ghostty
curl -fsSL https://ziglang.org/download/0.17.0/zig-aarch64-macos-0.17.0.tar.xz | tar xJ -C Vendor
mv Vendor/zig-aarch64-macos-0.17.0 Vendor/zig

scripts/build-ghostty.sh   # builds libghostty.a (a few minutes, once)
scripts/build-app.sh       # signs and smoke-tests Build/Simul.app
cargo test --locked
python3 -B scripts/test-app.py
```

To try the build while another Simul is running, give it a separate folder.

```sh
open -n --env SIMUL_DATA_DIR="$HOME/.simul-rust-preview" "$PWD/Build/Simul.app"
```

The preview keeps sessions in that folder and settings in memory. It disables
automatic update checks, installation, macOS notifications and the menu bar item.
Agents still use your CLI logins.
Installing over the running app ends its sessions.

## License

[MIT](LICENSE) © Bernat Torres.

Simul builds on [Ghostty](https://github.com/ghostty-org/ghostty) (MIT,
© Mitchell Hashimoto and Ghostty contributors), included as a submodule and
linked into the app; its license ships with it and must accompany any
distributed build.

[GPUI](https://github.com/zed-industries/gpui) is licensed under Apache 2.0.
The app includes its license and a list of the Rust packages in the Mac build.

The app includes [Sparkle](https://sparkle-project.org/) and its license.

Claude, Codex/OpenAI and OpenCode names and logos are trademarks of their
respective owners, used only to show which agent a session runs. Simul is not
affiliated with or endorsed by them.
