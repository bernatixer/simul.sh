# Working on Simul

Simul runs coding agents in Ghostty terminals on macOS. Rust and GPUI draw
the interface. Objective-C connects to AppKit and libghostty. See README.md
for setup and CONTRIBUTING.md for the architecture. FEATURES.md covers what
the app does today and DESIGN.md explains why.

## The user's Simul is live

You are probably running inside the user's Simul right now, and so are their
other agents. Killing that app ends every session in it, including yours.

- Never run `scripts/install.sh`, `killall Simul`, or `pkill -f` with a
  pattern matching `Simul.app`: they hit the user's running copy. Stop only
  processes you started, by PID.
- Never plain `open` a build: it may just bring the user's Simul to the
  front. Use `open -n` with its own data folder (below).
- Installing a build into `/Applications` is the user's call; ask, and say
  it will end their running sessions.

## Build, try, test

```sh
scripts/build-app.sh   # Build/Simul.app, then scripts/smoke.sh (idle-CPU check)
open -n --env SIMUL_DATA_DIR=$HOME/.simul-dev Build/Simul.app   # try it
cargo test --locked    # model, storage and launch logic
python3 -B scripts/test-app.py   # packaged app with isolated test sessions
```

- `open -n` starts a separate copy owned by macOS; a copy started from your
  shell gets killed when your command finishes. Note its PID right after
  launching (`pgrep -n -f Build/Simul.app`, the newest match) and stop only
  that PID later; the user may run their Simul from `Build/` too.
- `SIMUL_DATA_DIR` keeps a test copy away from the user's real sessions.
  The test copy keeps preferences in memory and disables notifications and
  the menu bar item. Never change the user's saved settings during tests.
- If idle CPU fails the smoke check, look for a redraw loop or repeated
  `cx.notify()` calls. Fix the cause and keep the CPU limit in place.

## Code rules

- Only update model state, notify GPUI or write UserDefaults when a value
  changes. Guard callbacks from system controls such as status items and
  windows against writing the same value back. A loop here froze the app
  before 0.2.0.
- Keep disk and process work out of `render`. Cache results as in
  `src/assets.rs` or move the work into the model.
- Generate small thumbnails once, off the main thread. Never keep full-size
  images in memory for display. No animations that run forever.
- Match the surrounding code: comment density, naming, small files.

## With every change

- Add a line under `## [Unreleased]` in CHANGELOG.md for anything a user
  would notice (Added / Changed / Fixed).
- Update FEATURES.md in the same change if what the app does changed.

## Commits and releases

- Commit only when the user asks.
- Commits are authored as `Bernat Torres <bernat.torres.bellido@gmail.com>`
  (set in this repo's git config); don't change it.
- Release, only when asked: rename `## [Unreleased]` to
  `## [X.Y.Z] - YYYY-MM-DD` (adding a fresh empty Unreleased above it),
  commit, then `scripts/release.sh X.Y.Z`. It builds, zips, tags, pushes the
  tag and creates a GitHub release; `--dry-run` stops before tagging.
  Versions stay 0.x for now; releases are ad-hoc signed, for the user's own
  Mac only.
- `scripts/make-icon.sh` regenerates `Resources/AppIcon.icns` and the
  README banner and og:image (`docs/assets/`) from the dot-matrix art.
- The website (simul.sh) is `docs/`: plain HTML, CSS and JS, no build step,
  served by GitHub Pages from `main`. `docs/CNAME` is managed by GitHub.
- `Vendor/Ghostty` always shows as modified: build-ghostty.sh patches it in
  place. Never commit inside it or edit it by hand (see CONTRIBUTING.md).
