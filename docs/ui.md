# UI

React + Vite in `ui/`, talking to the daemon through the [local API](api.md). It needs both processes:

```sh
cargo run -p aidle-daemon          # in one terminal
cd ui && pnpm install && pnpm dev  # in another: http://localhost:5173
```

Deep links: `#/` (Overview), `#/workspace/<id>` and `#/settings/<section>`. `?theme=light` forces the light theme.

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
| Setup, run and archive scripts, files to copy, base branch; remove a repository | Settings → repository |
| Approve the branch's `aidle.json`, reading the whole file, before its scripts run | setup screen and dock → Run and Setup |
| Group workspaces into your own sections: create, rename, delete, collapse, and drag workspaces in and out (or use the move menu on the item); without a section they are grouped by status, and dropping on a status group sets it | sidebar |
| Collapse the sidebar (⌘B) and right panel (⌥⌘B); the choice is remembered | panel icons in the top bar |
| Go back and forward between screens (⌘[ and ⌘]) | arrows in the top bar |

## How it stays up to date

`ui/src/state/sync.ts` opens the WebSocket, waits for `hello`, fetches `/snapshot` and the history of open sessions, and only then applies what arrived in the meantime. If the connection drops, the UI says so, retries and goes through the same path again. `state/server.ts` mirrors the daemon's data; `state/chat.ts` turns stored events into chat rows. Types come from `ui/src/api/generated/`.

Preferences (preview tabs, default editor, send key, default model and mode, theme, motion, usage panel open, notifications and sounds) live in `localStorage`. Everything else lives in the daemon.

## Design decisions

- **Notifications come from the UI** (`state/alerts.ts`), from live events: with the window closed there is no alert. The sound always plays; the notification is skipped if that workspace is already on screen. Sounds are synthesized, with no audio files.
- **Style:** `data-terminal`, dark by default, with a light variant. Every selection (tab, navigation item, mode) is a 1 px line in the accent color, as wide as the label. The accent color never does more than that. Other colors only identify file types, syntax and git state.
- **Shell:** a 264 px labeled sidebar. Aidle's navigation is the workspaces, which need a visible name, repository and state.
- **Typography:** Public Sans for text and JetBrains Mono for numbers and identifiers. Fonts bundled with `@fontsource` (they work offline).
- **Each screen answers a question:** Overview answers "what needs me now?". The workspace answers "what did the agent do and what do I need to decide?".
- **The command in a permission request is never truncated.** Whoever approves it has to read all of it.
- **Tool calls are plain rows**, without a frame. Only the permission request gets a card.
- **Agent text is markdown** (`react-markdown`, no embedded HTML). Images become links: loaded automatically, they could leak data through the URL.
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
- Tested in Chromium on macOS. Windows and Linux are not validated, and there are no automated UI tests.
