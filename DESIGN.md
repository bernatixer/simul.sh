# Design decisions

Why features are built the way they are. FEATURES.md says what the app
does; CONTRIBUTING.md how the code is laid out. Update this when a decision
below changes.

## Session names

If you leave a session unnamed, Simul uses the launch folder’s name.
Renaming a session keeps its place in the sidebar. Simul keeps the saved
names of older sessions, including names that came from a prompt or provider.

## Terminal sessions

Every session opens in Ghostty. Switching sessions keeps each running
terminal alive so it keeps its scrollback and selection.

Claude and Codex keep conversation history in their own storage. Simul
saves the conversation ID with the session so two sessions in the same
folder can resume different conversations. If Simul has no ID to resume,
it starts a new conversation.
