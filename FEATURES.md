# Simul features

Everything Simul does today, by area. For what changed when, see
[CHANGELOG.md](CHANGELOG.md). Keep this file describing the current app:
update it in the same change that adds, alters or removes a feature.

## Sessions

- **Agents:** Claude Code, Codex, OpenCode, or a plain shell. Each runs its own
  CLI with your login, config and MCPs; Simul never calls provider APIs or
  handles credentials.
- **Real terminals:** every session is a Ghostty 1.4.0 terminal. Fonts, colors
  and keys come from `~/.config/ghostty/config`.
- Switching sessions keeps each terminal and its scrollback alive. After
  one second out of view, a terminal releases its last rendered frame.
- **Resume:** each session is tied to one exact conversation, never "the
  latest in this folder". Claude gets the session's id (`--session-id`, later
  `--resume`); Codex's thread is found when its first turn ends and resumed by
  id. OpenCode and shells start fresh.
- **Lifetime:** agents run directly in their terminal and quit with the app;
  quitting asks first while sessions are running. Conversations stay in the
  agents' own storage.
- **Environment:** agents get your login shell's PATH and never inherit
  whatever launched Simul (such as another agent's `CLAUDE_CODE_*` variables).
- **Skip permissions:** optional per session; adds the agent's own flag
  (e.g. Claude's `--dangerously-skip-permissions`).
- **Extra arguments** per agent, in Settings.

## Pasting

- ⌘V with an image on the clipboard saves it and pastes its path; Claude
  Code turns that into an `[Image #N]` attachment. Ctrl+V still lets the
  agent read the clipboard itself.
- Files copied in Finder paste as their full paths, escaped for the shell.
- Simul asks before sending a paste that Ghostty flags as unsafe. It denies
  clipboard requests from terminal programs when Ghostty requires approval.
- Hovering an `[Image #N]` shows that image in a popover, for images pasted
  in Simul since it launched (⌘V or Ctrl+V). Simul learns each image's
  number by reading the screen right after the paste. Pasted images are kept
  in `~/Library/Caches/Simul/pastes` and cleared on launch.

## Starting a session

- ⌘N or ⌘T opens the new-session page: pick an agent, a folder and an
  optional title.
- ⇧⌘N or ⇧⌘T does the same, but the new session joins the current one's
  folder (making one with the current session if needed).
- ⇥ / ⇧⇥ cycle the highlighted agent, ↩ starts it (wherever focus is on the page).
- Defaults (agent, folder, skip permissions) are set in Settings and
  remembered.

## Sidebar

- Each session has a separate card with its agent logo, title and launch folder.
  A lighter gray card marks the selected session. You can hide the path in
  Settings. It shows where the session started, even if the agent changes
  checkouts.
- If you leave the title blank, Simul uses the name of the launch folder.
  You can rename the session at any time.
- Hover a session for its full launch folder. Right-click to copy the folder
  path or show it in Finder.
- ⌘1…⌘9 jump to the first nine visible sessions; drag cards to reorder.
  ⌃⇥ goes back to the session viewed before.
- Folders: sessions started with ⇧⌘N sit together in a box titled after
  the first one until renamed (double-click its header, or right-click ▸
  Rename Folder); click its header to collapse it immediately (not remembered
  across launches). A folder shows only while two or more of its sessions are
  awake; drag cards inside it to reorder them, and drag its header to move
  the folder as one. A collapsed folder shows how many sessions need an
  answer and the total counts of subagents and background shells.
  Dropping a card on the middle of another card or folder groups them;
  dragging a card out of its folder takes it out.
- Sleep (right-click or Session menu) stops a session and lists it under
  Sleeping, above Limits, with how long it has slept. Selecting it wakes it
  and resumes its conversation; it rejoins its folder.
- Double-click a card (or right-click ▸ Rename) to rename it inline; Return
  or a click anywhere else saves, Escape cancels.
- Right-click opens Simul's own menu (an icon per action; ⌃-click works too):
  rename, copy folder path, show in Finder, sleep or wake, unarchive, archive,
  delete metadata. Archive (amber)
  and Delete Metadata (red, last) keep the agent's conversation.
- Archived sessions sit behind a footer button, newest first, with their
  age; selecting one shows it, Unarchive brings it back.
- ⌘B shows or hides the sidebar.

## Knowing what needs you

- **Working:** a light orbits the agent logo, with the time since the turn
  started (a still outline with Reduce Motion). An agent that stops
  mid-turn to ask something counts as waiting, not working, until you
  answer.
- **Questions and approvals** appear in amber on the session card. Opening
  the session keeps the question visible. Answer in the terminal as usual.
  Hover over a shortened question to read it in full.
- **Background work** stays visible when the main agent goes idle. The robot
  counts active subagents and the terminal counts background shells. Hover
  for names or descriptions when available. In Codex, use `/ps` to see
  the commands running in background terminals.
- Simul reads new events from the current Claude Code or Codex conversation
  and checks terminal notifications and Codex's background terminal count.
  It skips transcript details if it can't identify the conversation. These
  details stay in memory and disappear when you stop or sleep a session.
  Cards can also show a question or a failed test, build or deployment
  from the end of a reply.
- **Unread replies:** a blue dot marks a session you aren't viewing that
  finished a turn, sent a notification, rang the bell or finished a shell
  command. Viewing the session clears it.
- **Notifications:** a session that needs you posts a macOS notification,
  unless Simul is in front showing that session. For Claude: the start
  of its last reply, read from Claude's own transcript (or its message, such as a permission request).
  Other agents: "Finished, waiting for you" or "Needs your attention".
  Simul sends one notification per session until you view it. Clicking
  the notification opens the session and clears the notification and badge.
  Claude's idle reminder won't bring them back for the same reply.
  You can turn notifications off in Settings.
- **Menu bar:** Simul's mark with the number of sessions waiting. Its menu
  lists waiting and working sessions (with when each started working),
  starts a new session or opens Simul. Can be hidden in Settings.
- **Plan limits:** Claude's and Codex's usage windows at the bottom of the
  sidebar, asked of the agents themselves (`claude /usage` in safe mode,
  `codex app-server`). Nothing is shown for token-priced plans. Can be hidden
  in Settings.

## Closing and archiving

- ⌘W closes the selected session; a running agent asks first (can be turned
  off in Settings). Closed sessions are archived.
- ⇧⌘A archives or unarchives the selected session; archiving stops it.
- Sessions whose agent exits on its own are archived automatically.
- Delete Metadata removes a session from Simul only; the agent's
  conversation is untouched.

## Window

- Sessions share one window without tabs. The title bar holds the sidebar
  toggle and Settings button. The new session button appears when the
  sidebar is open.
- The window uses the terminal background, with a slightly lighter sidebar.
- Full screen keeps everything below the notch on notched displays.

## Updates

- Simul checks GitHub once a day while it’s running. **Update available**
  appears below Archive with the new version number. Click it to see the
  details and a link to the release on GitHub. If you hide the sidebar,
  look for the arrow next to Settings.
- Choose **Simul → Check for Updates…** to check now. You can turn off
  automatic checks in **Settings → Updates**. Test copies with a separate
  data folder only check when you ask.
- Simul never downloads or installs a new version on its own. Finish your
  work before replacing the app, since quitting stops running sessions.

## Data

- Session metadata is versioned JSON in
  `~/Library/Application Support/Simul/sessions.json`, with the previous
  copy kept as `sessions.json.prev`.
- Data from the app's earlier name (AgentSessions) is moved over once.
- Simul locks the session folder and checks for external edits before it
  saves. When the main file is corrupt, it tries the previous copy. It
  refuses to overwrite an unsupported format.

## Requirements

- macOS 14 or later, Apple Silicon.
- Built locally for now; there is no signed download yet (see README).
