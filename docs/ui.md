# UI

React + Vite in `ui/`, talking to the daemon through the [local API](api.md). It needs both processes:

```sh
cargo run -p aidle-daemon          # in one terminal
cd ui && pnpm install && pnpm dev  # in another: http://localhost:5173
```

Deep links: `#/` (Overview), `#/conductor`, `#/workspace/<id>` and `#/settings/<section>` (`#/pet` is the mascot window). `?theme=light` forces the light theme.

## What you can do

| Flow | Where |
|---|---|
| Register a repository (absolute path; in the desktop app, with the folder picker) | empty Overview, "New workspace" with no repositories, or Settings → Add repository |
| Create a workspace (optional name and branch, base picked from a list) and follow the setup; retry what failed | "New workspace" |
| Chat, with streaming replies and tool calls (output collapsed) | workspace |
| Stop the agent | Stop button |
| Pick model (with search) and effort | selector in the corner of the message field |
| Turn on Plan mode (⇧Tab), Accept edits or Auto (Claude Code approves what it considers safe); with none, the agent asks before acting | "+" in the message field |
| Attach files and images (up to 10 MB each): "+", ⌘U, paste or drag | message field |
| Use Claude Code's commands and skills: `/` at the start of the message opens the list (arrows, Enter or Tab) | message field, or "+" |
| Mention a worktree file or an agent: `@` anywhere in the message | message field, or "+" |
| Bring back messages already sent in the session: arrow up on an empty field | message field |
| See MCP servers, their status and tool count; add (HTTP, SSE or local command) and remove `user` and `local` ones; copy the sign-in command for those that need it | blocks icon in the message field |
| See context used, session tokens and cost, the account's 5h and 7d limits and the login type | ring in the message field, which opens the panel above it (limits and login show before the first turn; context and limits update during a turn; tokens and cost at its end) |
| Free up context: summarize the conversation (`/compact`) or start over (`/clear`) | Context column of that panel |
| Allow once, deny, or allow the suggested rule until the session ends | card in the chat, or Overview → "Needs you" |
| Approve a plan (the session leaves Plan mode) or ask to keep planning | card in the chat |
| Answer the agent's questions (one or several options, or free text) | card in the chat |
| Several sessions per workspace, each with its model, mode and cost | "+" button next to the tabs |
| Delete a session (with confirmation if it has a conversation) | "×" on the tab |
| See the diff against the base branch (files start collapsed), filter and mark as "Viewed" (cleared if the file changes) | right panel → Changes |
| Comment on diff lines and send the comments to the agent, or ask for a review | right panel → Changes and "Review" |
| Browse worktree files; a click opens a preview tab (italic) and a double click keeps it, configurable in General (markdown and HTML can toggle to source; code is highlighted) | right panel → All files and Artifacts |
| Real terminals in the worktree, with your shell | dock below the right panel |
| Add scripts with a name in Settings → repository (reinstall the app, lint, a tunnel…) and start any of them from the Scripts button in the dock; each one gets a tab with its name | Settings → repository; dock → Scripts |
| Run the `run` script (with the workspace `$PORT`) and stop it; rerun setup and see its output | dock → Run and Setup |
| Create the pull request (or draft) and send new changes by asking Claude; see checks, reviewers and commits, and merge | top of the right panel and the "PR #n" tab |
| After the merge, continue in the same worktree on a new branch (the message field gets an attachment telling the agent) or archive | PR banner → Continue and Finish |
| Search what you and the agents said in every conversation, finished ones included, and jump to it (⌘K; arrows and Enter) | sidebar → Search |
| See what was finished or archived: date, sessions, tokens and cost; finishing shows a success screen | sidebar → Finished |
| Open the worktree in an installed editor; the one picked from the menu becomes the default | button in the workspace header |
| Change the workspace status; archive (with extra confirmation if there are uncommitted changes) | workspace header |
| Hear a sound and get a notification when an agent finishes or needs you (different sounds; interrupting a turn does not notify) | Settings → General |
| Choose which alerts you get: all, only what needs you, or none | Settings → General or Floating mascot → Agent notifications |
| Describe a task to the conductor and let it start the agents, in any repository or none | sidebar → Maestro |
| Follow the tasks it started, and open one from its card | conductor conversation; "from Maestro" in the sidebar |
| Pick, preview, import, export and delete mascot characters | Settings → Character |
| Draw a character by asking the conductor, see the preview and use it | conductor conversation |
| Keep the mascot on top of other windows, with alerts and a mini chat (desktop app) | Settings → Floating mascot, or the menu bar icon |
| Open or close the mini chat from any app (⌃⌥M, or Ctrl+Alt+M; can be changed or turned off) | Settings → Floating mascot |
| Setup, run and archive scripts, files to copy, base branch; remove a repository | Settings → repository |
| Approve the branch's `aidle.json`, reading the whole file, before its scripts run | setup screen and dock → Run and Setup |
| Group workspaces into your own sections: create, rename, delete, collapse, and drag workspaces in and out (or use the move menu on the item); without a section they are grouped by status, and dropping on a status group sets it | sidebar |
| Collapse the sidebar (⌘B) and right panel (⌥⌘B); the choice is remembered | panel icons in the top bar |
| Go back and forward between screens (⌘[ and ⌘]) | arrows in the top bar |

## The conductor

The sidebar's first entry, under the conductor's name (`Maestro`), with an icon while it is working or waiting for you. The screen is a title and one conversation: no tabs and no right panel. Model, effort, `/` commands, the usage ring and permission cards work as in a workspace. There are no attachments, mentions, MCP servers or permission modes. `/clear` starts the conversation over.

- **Empty state:** "Describe what you need done and Maestro will hand it to an agent."
- **Task cards:** the Aidle tools that name a task (starting, messaging, checking, stopping, archiving, listing and waiting) show as cards with the state, name, "Needs you", PR, repository, branch and the last line of the agent's reply, updated live. A click opens the workspace. A workspace that is gone shows as "Task removed".
- **Conductor in the Overview:** when the conductor itself asks for permission or has a question, it shows in "Needs you" (and in the count and "Waiting on you") under its own name; "Open" goes to its screen.
- **Update rows:** what the daemon writes to wake the conductor shows as "Update from your tasks" with the same cards, not as something you said.
- **Character cards:** the drawing tools show the animated character, with a button per state. A saved one has "Use this" and "Export"; a preview of an unsaved one has neither.
- A tool that fails, or has no card, is a plain tool row.

## Settings → Character

The character in use, large, with a button per state and "live" (what your agents would make it show now); then the gallery, where each one can be used, exported to Downloads or, if it is yours, deleted (with confirmation); and Import. Format and states are in [characters.md](characters.md).

## Settings → Floating mascot

- **Show on screen** (off by default).
- **Agent notifications:** All (default), Only needs you, or Off; the same setting as in General. It covers system notifications and the bubble. Sounds play regardless.
- **Shortcut:** click and press the keys. It needs ⌃, ⌥ or ⌘ (Ctrl or Alt elsewhere) unless it is a function key, and known system shortcuts are refused. "Default" and "Turn off" are beside it. If the system refuses to register it, the previous one stays.
- **Position → Reset position:** bottom-right corner of the primary screen.

In the browser everything but the notification mode is disabled.

## Floating mascot

A small window of the desktop app, always on top, with the active character ([desktop/README.md](../desktop/README.md#floating-mascot)). Drag it to move it; its position is remembered. A click opens or closes the mini chat, a right click offers Hide, Open Aidle and Settings.

**States**, first match wins: waiting (a session needs you), error (8 s), done (4 s), thinking (the conductor is working), working (another agent is), idle, sleeping (after 10 minutes without activity). See [characters.md](characters.md#states).

**Bubble:**

- Alerts that need you (permission, question, plan, error, failed setup) stay until resolved or dismissed. The newest shows, with "+N more waiting".
- Finished tasks show for 6 seconds, and those that arrive together become "N tasks finished". An alert that needs you covers them.
- A click on an alert from an agent opens that agent's conversation in the mini chat; the conductor's own alerts open the conductor's. Several finished tasks go to the Overview, and a setup failure to its workspace in the main window.
- While the mascot is on screen, the bubble replaces system notifications.

**Mini chat:** the conductor's conversation, the same one as in the main window, or the one of an agent that asked for you (the back arrow returns to the conductor), in a 460×700 window (smaller when the screen is). Esc or the arrow closes it, and the draft stays. A link or "Open in Aidle" goes to the main window.

**Fact of the day:** with Settings → Floating mascot → Fact of the day on, the character says an "On this day" event (from Wikipedia) in a speech bubble beside the character, drawn in pixels with a tail towards it, 5 s after the window opens, for 25 s, and again with another one every 4 min. A bubble with an alert always comes first, and with the mini chat open there is none. The bubble has buttons for another fact and to dismiss it. With no answer from the source there is no bubble, never filler text.

**Shortcut and menu bar:** both exist only while the mascot is on screen; turning it off releases the shortcut and removes the icon, and the shortcut field in Settings is disabled until it is back. The shortcut opens the mini chat and closes it when it is open and focused. The menu bar icon has Hide Maestro, Open Aidle and Quit. With the mascot on screen, closing the main window only hides it, so hiding the mascot while the main window is hidden brings the main window back.

The window's behavior was not verified natively over full-screen apps, across all Spaces or with several monitors, nor was the shortcut pressed; Windows and Linux (X11 and Wayland) were not tried at all.

## How it stays up to date

`ui/src/state/sync.ts` opens the WebSocket, waits for `hello`, fetches `/snapshot` and the history of open sessions, and only then applies what arrived in the meantime. If the connection drops, the UI says so, retries and goes through the same path again. `state/server.ts` mirrors the daemon's data; `state/chat.ts` turns stored events into chat rows. Types come from `ui/src/api/generated/`.

Preferences (preview tabs, default editor, send key, default model and mode, theme, motion, usage panel open, notification mode and sounds, mascot visibility and shortcut) live in `localStorage`; the app's two windows tell each other about changes. The shell keeps the mascot's position. Everything else, characters included, lives in the daemon.

## Design decisions

- **Notifications come from the UI** (`state/alerts.ts`), from live events: once the app quits there is no alert. The sound plays whatever the notification mode ("None" silences it); the notification is skipped if that workspace is already on screen. The conductor alerts only when it needs you or fails, not at the end of each reply. Sounds are synthesized, with no audio files.
- **Style:** `data-terminal`, dark by default, with a light variant. Every selection (tab, navigation item, mode) is a 1 px line in the accent color, as wide as the label. The accent color never does more than that. Other colors only identify file types, syntax and git state.
- **Shell:** a 264 px labeled sidebar. Aidle's navigation is the workspaces, which need a visible name, repository and state.
- **Typography:** Public Sans for text and JetBrains Mono for numbers and identifiers. Fonts bundled with `@fontsource` (they work offline).
- **Each screen answers a question:** Overview answers "what needs me now?". The workspace answers "what did the agent do and what do I need to decide?".
- **The command in a permission request is never truncated.** Whoever approves it has to read all of it.
- **So is a message the conductor wants to send to an automatic session.** Its card names the workspace and session and shows the whole text as plain text, with "Send message" and "Don’t send".
- **Tool calls are plain rows**, without a frame. Only the permission request gets a card.
- **Agent text is markdown** (`react-markdown`, no embedded HTML). Images become links: loaded automatically, they could leak data through the URL.
- **A character only becomes canvas pixels:** never SVG or HTML.
- **Agent HTML is untrusted:** it is shown in an `iframe` without scripts and with a CSP that loads nothing external.
- **The right panel refreshes itself** when a tool finishes, the turn changes or the window gains focus; there is also a refresh button. Unsent comments live only in the tab's memory.
- **The top bar is the title bar:** one 44 px row per column (navigation, workspace title, PR banner), which drags the window in the app. On macOS the window buttons sit on it. Collapsing the right panel only hides it: terminals stay connected.
- **Create PR and pushing changes are requests to Claude:** one click sends the message with instructions attached, and it writes the title and description, commits, pushes and opens the PR (in Ask mode, asking permission for each command). "Add instructions first" leaves the request in the message field to be completed. Merging asks for confirmation and says where it goes.
- **Narrow screens** (up to 1100 px) show a toggle between Chat and "Changes & files".
- **Nothing fake on screen:** what the daemon does not do yet does not show up.

## From the prototype, not back yet

The clickable prototype (fake data) is in the history, at commit `d99a466`. These return when the daemon has the backend:

- **M4:** GitHub account screen (today the login is `gh`'s, done in a terminal).
- **No milestone:** the Overview's "Parallel runs" strip (needs a state history the daemon does not store; "Agents at work" takes its place) and settings that had no effect (environment variables, MCP, agent limit etc.).

The CSS for those screens is still in `ui/src/index.css`.

## Limitations

- The chat is not virtualized: very long conversations may get slow.
- The conductor's conversation is not in search or Finished.
- The task update rows and the daemon's wake-ups were only exercised with the fake agent.
- Tested in Chromium on macOS. Windows and Linux are not validated, and there are no automated UI tests.
