# Changelog

What changed in each Simul release. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[semver](https://semver.org), and stay 0.x until session storage and resume
are settled.

New work goes under **Unreleased**. `scripts/release.sh X.Y.Z` expects that
section renamed to `## [X.Y.Z] - YYYY-MM-DD` and uses it as the release notes.

## [Unreleased]

## [0.15.2] - 2026-12-30

### Added
- Click **Update available** to download a signed update. The sidebar
  shows progress, then **Restart now**. Simul asks before stopping
  running sessions or discarding unsaved changes.

If you're using the public 0.15.1 release or earlier, install 0.15.2
manually once. You can then download future updates from the sidebar.

## [0.15.1] - 2026-12-29

### Changed
- Session cards grow taller with the window. Titles and paths sit closer
  to the agent logo, with the keyboard shortcut below it. The selected
  card is light gray and folders are dark gray.
- Timers show `<1m` for the first minute, then whole minutes or hours.
- Unread replies have a blue title and a blue outline around the agent
  logo in place of the small dot.
- Removed Copy Folder Path and Show in Finder from the session menu.
  Rename and Sleep now sit together.

### Fixed
- Fixed a duplicate Claude notification that could appear after you read
  a reply and switched sessions, especially if the reply ended in a question.

## [0.15.0] - 2026-12-26

### Added
- Session cards show questions and approval requests, plus counts of active
  subagents and background shells. Hover over a count for details.
- Build Simul from source with one command on simul.sh.

### Changed
- The sidebar uses a graphite highlight for the selected session. Questions
  and approval requests stay amber, even on the selected card.
- Each session has its own card. Collapsed folders show how many sessions
  need an answer and how much work is still running.
- The demo on simul.sh now shows launch folders and screenshot previews.

## [0.14.0] - 2026-12-23

### Added
- Simul checks GitHub for updates daily and shows new versions below Archive
  in the sidebar. You can also choose Simul → Check for Updates…

### Fixed
- Claude Code's idle reminder no longer brings back the notification and
  unread badge for a reply you've already seen.

## [0.13.1] - 2026-12-17

### Changed
- Rebuilt Simul in Rust with GPUI. Existing sessions, folder order,
  preferences and Ghostty settings carry over from 0.12.0.
- Removed the old Swift app and tests. The icon and banner generator now
  uses Clang and AppKit.
- Simul asks before sending a paste that Ghostty flags as unsafe. Terminal
  programs that need permission to access the clipboard get a denial.
- Hidden terminals release their last rendered frame after a second. Their
  processes and scrollback stay alive.

### Fixed
- Fixed a bug where pressing Return worked but typed letters never
  reached the terminal.
- Simul no longer freezes when you choose a different working folder for
  a new session.
- Simul refuses to overwrite session data when another copy has changed
  it or a newer version wrote a format Simul can't read.

## [0.12.0] - 2026-12-16

### Changed
- All sessions now open directly in Ghostty. Simul keeps existing session
  names and conversation IDs. New sessions with no title use the launch
  folder’s name until you rename them.
- Removed the native Chat view, the mode switch and ⇧⌘C. Simul leaves old
  drafts, attachments and queued messages on disk and never sends them.
- Removed the Review panel and ⇧⌘R. Simul leaves existing review files and
  Git worktrees on disk.

## [0.11.0] - 2026-11-16

### Changed
- Rebuilt Chat for Claude and Codex with streamed replies, Stop, and in-chat
  permission prompts and questions.
- Save drafts, image attachments and queued messages per session. Reconnect
  reconciles delivery with provider history; unconfirmed messages need a manual retry.
- Use light colours across the window while Chat is open, with a grey sidebar
  and neutral selection. Keep the sidebar's session names and launch folders.
- Show the reported model and effort as read-only labels. Remove the duplicate
  session header from Chat.
- Render Markdown tables, lists, quotes and labelled code blocks with Copy.
  Wrap message thumbnails and offer full tool output with Copy.
- Name new unnamed Chat sessions from their conversation while preserving
  supplied names. Copy folder paths or show them in Finder from the session menu.

### Fixed
- Keep HTML prompts visible and hide discarded Claude conversation branches.
- Prevent overlapping sends and preserve unconfirmed messages across restarts.
- Preserve reading position while scrolling through a streaming conversation.
- Show Jump to latest only when the conversation's bottom is offscreen,
  including after clicking or selecting text.

## [0.10.0] - 2026-11-15

### Changed
- Removed workflows and the Runs view.

## [0.9.0] - 2026-11-15

### Added
- Chat (⇧⌘C): Claude sessions can show their conversation as a chat
  instead of the terminal, with tool calls folded into one line and a
  message box that types into the session, with pasted images as tokens in
  the text. Light or dark, shared with Review.

## [0.8.3] - 2026-11-03

### Changed
- Embedded Ghostty updated to 1.4.0; building now needs Zig 0.17.0.

### Fixed
- Freezes after display sleep/wake or changing displays, which could lock
  up the whole app when sleeping or closing a session.

## [0.8.2] - 2026-11-02

### Added
- Review and fix can take a pull request: the folder switches to its branch
  and the review is against its base.

### Changed
- A workflow's reviewer sessions stay out of the sidebar while they review;
  the run's page lists them, with Watch to open one.

## [0.8.1] - 2026-11-01

### Added
- Workflows: Review can be switched off, so Ship a change can just push,
  fix CI and merge.

### Changed
- Starting a workflow: you set it up on its own graph, each stage holding its
  settings and saying what it will do, instead of a long form.

### Fixed
- Starting a workflow with no reviewer picked stopped it at Review; now it
  says so before it starts.
- The workflow start page lagged while typing.

## [0.8.0] - 2026-11-01

### Added
- Workflows: a routine Simul runs on a session, stage by stage, asking you
  only when it needs you. Fresh reviewer sessions (Claude, Codex or both)
  review the change, the session's agent fixes what they find, your checks
  run, and it repeats until nothing is left. Four come built in: Ship a
  change (through a draft PR, CI, bot comments and merge with your OK),
  Review and fix (local), Review a pull request (again on every push;
  findings arrive in Review as drafts) and Watch after merge.
- Runs (⌥⌘R, or Agent | Review | Runs in the title bar): the session's runs
  (or every session's) with what each is doing, what it needs from you on
  top, its stages top to bottom with what happened in each, and each finding
  from found to verified fixed. A session's card shows its run, in purple
  when it needs you, and you get a notification.
- Your own workflows: make one from a built-in one and edit its stages and
  inputs in a form, or have the session's agent write one from a description.

## [0.7.1] - 2026-10-31

### Changed
- Delete Metadata is the last item in a session's menu, in red.
- Inline rename fields look softer: a light inset with an accent halo.
- When the title bar is too narrow for it, the Agent | Review switch shows
  icons instead of labels.

### Fixed
- A click anywhere outside an open rename (title bar, empty sidebar space)
  saves it instead of leaving the field open.
- ↩ on the new-session page starts the highlighted agent even when the title
  field isn't focused.
- In a normal (not full-screen) window, the Agent | Review switch and
  Settings button no longer overlap the + button.

## [0.7.0] - 2026-10-31

### Added
- Review (Agent | Review switch in the title bar, ⇧⌘R): see everything a
  session's branch changed, full width, mark files viewed (cleared when they
  change again), and send line comments (hover a line, click +) to the
  agent as one prompt. Files are collapsible GitHub-style cards with
  per-file `+/−` stats; the top bar counts the lines left to review. Diffs show
  side by side or unified (remembered), in dark or light colours (the
  toolbar's gear, remembered).
- Review understands the change: blocks moved within or across files fold
  to a jump link, whitespace-only edits are dimmed or folded, the top bar
  sums it up ("40 lines changed · 2 moved · 11 whitespace": changed lines,
  moved blocks, whitespace-only line pairs), and Python, JavaScript and
  TypeScript files get syntax colours, a function strip, and click-a-name to
  highlight it and list its other uses in the repo in a drawer beside the
  diff.
- Review sources: pick what to review from the folder pill: the session
  folder, the repo's other worktrees, a pull request (paste a link or
  number, or pick yours or review-requested via `gh`) or any folder. Claude
  sessions open on their agent's worktree. The base follows the source; PRs
  get a Simul worktree only when none of yours has them checked out, and you
  can remove Simul's from the picker.
- Submit review on GitHub… for pull requests: Comment, Approve or Request
  changes with chosen comments (the agent's only when ticked); comments
  GitHub can't take inline go in the summary when "Add to summary" is on.
  Posted comments show "On GitHub".
- Ask agent to review: an Overview pane above the files with a one-line
  summary, a change map, design-level concerns (Keep / Dismiss) and a short
  tour; with Claude it presses Return when the input box was empty. The
  agent's short line comments (the problem, then the fix) come in as drafts marked "by agent"; Keep makes one yours, so Send
  to Agent counts and sends it; asking again replaces the drafts not kept.
  Ones Simul can't place are kept with a reason and "Ask agent to fix".
- Review marks the words that changed inside a changed line pair, and its
  light colours are GitHub's, syntax colours included.
- Review looks like GitHub's Files changed page: one toolbar (file tree and
  Overview toggles, progress, a gear for Split / Unified and Light / Dark,
  base, source, refresh, Ask agent to review, Send to agent, and a green
  Submit review on pull requests), no bottom bar; 20 pt diff lines with
  50 pt line-number cells; file headers with copy path, comment count, a
  Viewed checkbox and a "…" menu (copy path, open, reveal, expand or
  collapse all files).
- Review file tree on the left: folders first, single-child folders
  joined, status icons, viewed ticks, comment counts and concern dots; click
  a file to go to it, the file at the top of the diff is highlighted, and
  "Filter files…" filters the tree and the diff. The sidebar button hides it.
- Hunk expanders: ↑ / ↓ show 20 more unchanged lines around a hunk, ↕ the
  rest when 20 or fewer are left, and hunks join once the gap is shown.
  Revealed lines get syntax colours too.
- Keyboard review: j / k next / previous file, n / p hunk, v marks the file
  viewed and moves on, c comments on the hunk, ⌥↓ / ⌥↑ next / previous
  concern, ? lists them. The current hunk has a blue bar in the gutter. Only
  while the review shows and you aren't typing.
- Comment on several lines by dragging down the gutter (or its "+"), as on
  GitHub; the lines turn yellow.
- Suggested changes on pull requests: Suggest in the comment box adds a
  ```suggestion block of the lines to edit; the comment shows it as a
  small diff, and Submit review posts it for GitHub to apply.
- The agent's review can group files into layers (Files | Layers in the
  tree, and the diff follows that order), give a risk level with its reason
  and a 1–5 review effort, and on a second review marks concerns "New" or
  "Still open", with the ones gone listed under "Resolved since last review".

## [0.6.1] - 2026-10-20

### Changed
- Remove Stop Session from the session menus. Archive sits at the bottom of
  the context menu, with Archive and Delete Metadata in amber instead of red.
- Session cards show their launch folder without branch or worktree badges,
  which could describe a different checkout from the one the agent is using.

### Fixed
- Folder headers open or close immediately on a single click, while
  double-clicking still renames them. Double-clicks follow the macOS timing setting.

## [0.6.0] - 2026-10-19

### Added
- Double-click a folder's header to rename it; a single click still opens or
  closes it, and the chevron does so at once.
- Drag cards inside a folder to reorder them.
- Right-click menus in Simul's own style, with an icon per action.

### Fixed
- Renaming a card or folder now focuses the field with its text selected,
  ready to type.

## [0.5.2] - 2026-10-19

### Added
- Rename a folder: right-click its header ▸ Rename Folder.

### Changed
- The selected session's card is lighter, so it's easier to see where you are.

## [0.5.1] - 2026-10-18

### Added
- Drag a session onto another session or a folder to group them; drag one out of its folder to take it out.

## [0.5.0] - 2026-10-18

### Added
- ⇧⌘N / ⇧⌘T starts a session in the same folder as the one you're viewing, so review agents sit together under the session that started them. Click a folder's header to collapse it.
- Sleep (right-click or the Session menu) stops a session and keeps it in a Sleeping list at the bottom of the sidebar; selecting it wakes it and resumes its conversation.
- ⌃⇥ switches to the session you were viewing before.

## [0.4.4] - 2026-10-16

### Changed
- The sidebar no longer shows the app version at the bottom.

### Fixed
- A session that asks you a question or for permission mid-turn no longer shows as working at the same time; it works again once you answer.
- Hovering a link in Claude shows the pointing hand, including links shown as a short name ("Docs").

## [0.4.3] - 2026-10-13

### Fixed
- Codex sessions no longer show as finished while Codex is still thinking or waiting on a background command.

## [0.4.2] - 2026-10-12

### Fixed
- A session's unread dot no longer stays on after you switch back to Simul with that session already open.

## [0.4.1] - 2026-10-12

### Added
- The app version at the bottom of the sidebar.

### Fixed
- Pasted images no longer go missing in Codex once an earlier message
  had images, and hovering `[Image #N]` shows the right image.

## [0.4.0] - 2026-10-10

### Added
- macOS notifications when a session you aren't looking at needs you,
  also while Simul is in front. For Claude they show the start of its
  reply (or its own message, e.g. a permission request); other agents get
  a short status. Clicking one opens the session; looking at the session
  removes it. Toggle in Settings.

## [0.3.0] - 2026-10-10

### Added
- ⌘V pastes images: an image on the clipboard is saved and pasted as its
  path, which Claude Code turns into an attachment. Ctrl+V keeps working as
  before.
- Copied files (e.g. from Finder) paste as their full paths.
- Hovering an `[Image #N]` that was pasted in Simul (⌘V or Ctrl+V) shows
  the image in a popover.

## [0.2.0] - 2026-10-07

### Added
- Menu bar item: Simul's mark with a count of sessions waiting for you; its
  menu lists what's waiting and what's working, and opens or starts sessions.
  Can be hidden in Settings.
- Session menu lists your sessions by name with their ⌘1…⌘9 shortcuts.
- New-session page: ⇥ / ⇧⇥ cycle the highlighted agent, ↩ starts it.
- Working sessions show a light orbiting the agent tile (an outline only with
  Reduce Motion).
- Build check: `scripts/build-app.sh` launches the app and fails if it keeps
  using CPU while idle.
- Version comes from the latest `vX.Y.Z` git tag; `scripts/release.sh` builds
  and publishes a release.

### Changed
- "New Session" moved to the File menu (⌘N, and ⌘T as before).
- A turn only counts as finished when progress stays off for 2.5 s, so brief
  gaps between an agent's steps no longer flag the session.
- With the sidebar shown, the terminal starts at the top of the window.
- macOS window tabs are turned off (Simul is one window with its own sidebar).
- Stop is disabled for sessions that aren't running.

### Fixed
- The app could freeze, using 100% CPU, after the menu bar item was added
  (its setting was rewritten on every redraw, triggering another redraw).
- Provider logos were read from disk on every sidebar redraw.
- An empty band below the notch in full screen.
- The menu bar's working time didn't update; it now shows when the turn
  started.

## [0.1.0] - 2026-10-04

First version, built and run locally.

### Added
- Several coding agents side by side (Claude Code, Codex, OpenCode or a
  plain shell), each in a real Ghostty terminal running the agent's own CLI.
- Sidebar of session cards: ⌘1…⌘9 switching, drag to reorder, inline rename,
  archive (newest first, with ages), stop, folder and git branch.
- Each session resumes its own conversation: Claude by session id, Codex by
  the thread found at turn end; never "the latest in this folder".
- Attention badge when a session you aren't viewing finishes a turn, sends a
  notification or rings the bell; working sessions show elapsed time.
- Plan limits for Claude and Codex, asked of the agents themselves; Simul
  handles no credentials.
- New-session page with agent picker, folder choice and an optional
  skip-permissions flag; Settings for defaults, closing and display.
- ⌘W closes the selected session (asks first for a running agent), ⌘B toggles
  the sidebar.
- Agents run directly in their terminal's PTY and quit with the app (which
  asks first); a tmux backend exists but isn't exposed as a setting.
- Agents get your login shell's PATH and never inherit Simul's launch
  environment.
- Fonts, colors and keys from `~/.config/ghostty/config`; the window takes
  the terminal's background color.
- Session metadata stored as versioned JSON with a backup copy.

[Unreleased]: https://github.com/bernatixer/simul.sh/compare/v0.15.2...HEAD
[0.15.2]: https://github.com/bernatixer/simul.sh/compare/v0.15.1...v0.15.2
[0.15.1]: https://github.com/bernatixer/simul.sh/compare/v0.15.0...v0.15.1
[0.15.0]: https://github.com/bernatixer/simul.sh/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/bernatixer/simul.sh/compare/v0.13.1...v0.14.0
[0.13.1]: https://github.com/bernatixer/simul.sh/compare/v0.12.0...v0.13.1
[0.12.0]: https://github.com/bernatixer/simul.sh/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/bernatixer/simul.sh/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/bernatixer/simul.sh/compare/v0.9.0...v0.10.0
[0.4.1]: https://github.com/bernatixer/simul.sh/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/bernatixer/simul.sh/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/bernatixer/simul.sh/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/bernatixer/simul.sh/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/bernatixer/simul.sh/releases/tag/v0.1.0
