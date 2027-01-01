# Changelog

Notable changes to Aidle. Versions follow [Semantic Versioning](https://semver.org); before 1.0, anything may change.

## [Unreleased]

### Added
- Clicking an agent's alert in the floating mascot's bubble opens that conversation in the mini chat, instead of taking you to the main window
- A first-run screen when `git` or Claude Code is missing, or Claude Code is signed out, with the commands to copy and a button to check again. Installing Claude Code no longer requires restarting the daemon
- A conductor (Maestro) built in: one conversation in the sidebar that hands your requests to agents in other workspaces, shows them as task cards and is woken by the daemon when one finishes, needs you or fails. It cannot edit files or run commands
- The conductor can message a session in automatic permission mode after you approve it: a card shows the workspace and the whole text, and nothing else is sent
- The MCP server can stop a session, archive a workspace and start a task without a repository (in a `Scratch` one)
- Mascot characters: pixel art in the `aidle.character/1` format, with two built-ins, and import, export and preview in Settings → Character
- Draw characters by asking the conductor, which previews them as an image before saving
- A floating mascot in the desktop app (off by default), with alerts in a bubble, a mini chat with the conductor, a menu bar icon and a global shortcut (Ctrl+Alt+M), both present only while it is on
- A fact of the day said by the mascot in its speech bubble (off by default, Settings → Floating mascot): real "On this day" entries from Wikipedia in your language, shuffled, with no filler text when the source is unreachable. The mini chat is also larger (460×700)
- Scripts with a name: besides setup, run and archive, add as many as you like in Settings → repository (or `namedScripts` in `aidle.json`) and start them from the Scripts button in the dock; each opens in a tab with its name
- An MCP server in the daemon (`POST /mcp`) so an agent can act as a conductor: start tasks in new workspaces, wait for them and read the results. Sessions it starts still ask you for permission, and at most 8 agents work at once
- Repository memory (off by default, in Settings → repository): a new conversation starts with up to three notes from earlier conversations in the same repository, found by keyword, and the chat shows which ones were used
- Search across all conversations (⌘K, or Ctrl+K): finds what you and the agents wrote, ignoring case and accents, and opens the workspace. Finished workspaces are included
- Guardrails on permission requests: read-only commands inside the worktree go through without a card, clearly destructive ones (`sudo`, `rm -rf` outside the worktree, force push, `curl | sh`, edits outside the worktree) are refused with the reason, and everything else still asks. Repositories can add `allow`, `deny` and `ask` rules in `aidle.json`
- Finished shows filters (period, outcome, repository, search), a day-by-day activity heat map, charts over time and cost by model and repository, and a skeleton while loading
- Sidebar sections to group workspaces, with drag and drop and collapsible groups
- `aidle.json` in the repository overrides scripts and copied files, after you approve it
- Autocomplete in the message field: `/` for Claude Code commands and skills, `@` for worktree files and agents
- Add and remove MCP servers from the message field
- Arrow up on an empty field brings back messages already sent
- Messages written while Claude is working wait in a queue and go out in order; "Send now" interrupts the current turn and sends one first
- Files Claude saves to `.context/` show up as cards in the chat, can be opened and downloaded to your Downloads folder; new sessions tell Claude to save them there
- A dot in the sidebar marks a workspace whose agent finished while you were not looking, until you open it
- The sidebar lists workspaces by status or by folder (one at a time), with "Needs you" on top, Done collapsed, and repository filters you can combine
- A workspace created without a name takes its title from the first words of your first message, so it is easy to tell apart from `ws-xxxxxx`; the folder and branch keep the generated name

### Changed
- Agent notifications are a choice of all, only what needs you, or off, instead of on or off
- Routines set to "Do it on its own" run in automatic permission mode instead of stopping to ask about commands
- A turn in progress now survives a daemon restart
- MCP status and account limits show before the first turn; context and limits update during a turn
- The message field grows as you type

## [0.0.1] - 2026-12-08

First packaged build (macOS, Apple Silicon).

### Added
- Headless daemon with a token-protected local REST and WebSocket API
- Workspaces as git worktrees, with setup and run scripts
- Claude Code sessions with streaming, permission requests, plans and questions
- Diff review with line comments, file browser and terminals
- Pull requests through `gh`, with background merge detection
- Routines that run a prompt on a schedule
- Web UI and Tauri desktop app

[0.0.1]: https://github.com/JonatasAlves9/aidle/releases/tag/v0.0.1
