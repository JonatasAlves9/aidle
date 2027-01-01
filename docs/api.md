# Daemon local API

Implemented in `crates/aidle-daemon/src/api/`. Bodies and responses are the DTOs in `dto.rs`, with TypeScript types generated into `ui/src/api/generated/`. JSON in camelCase; times in epoch ms.

## Access

- The daemon listens only on `127.0.0.1` (port 7433, or `AIDLE_PORT`).
- On first run it writes a token to `<data>/token` (`~/.aidle/token`, 0600 on Unix; on Windows it inherits the user folder's ACL).
- Everything except `GET /health` requires `Authorization: Bearer <token>`. Browsers send no headers on WebSockets, so `?token=` works there too. The conductor's agent has a second, narrower token that opens only `POST /mcp` (see [The conductor's token](#the-conductors-token)).
- `Host` must be loopback (against DNS rebinding). `Origin`, when present, must be **that of the address being called** (`http(s)://<Host>`; this is how the UI arrives through the Vite proxy), be the desktop app's (`tauri://localhost`, or `http://tauri.localhost` on Windows), or be listed in `AIDLE_ALLOWED_ORIGINS` (comma-separated). The last two get CORS (preflight allows `GET, POST, PUT, PATCH, DELETE` with the `authorization` and `content-type` headers), and the token is still required. Any other page on `localhost` is refused: the API runs commands on your machine.
- In development the Vite proxy reads the token from the file and injects the header: the UI calls `/api/...` without knowing the token. Anyone who can reach the Vite server can use the API, so do not expose it on the network.

### Remote access (phones)

Off by default. A second server, separate from the local one, serves the same API to paired devices:

- Opt in with `PUT /remote` `{"lan": bool, "tailscale": bool}` (local server, main token). `lan` listens on `0.0.0.0:7434` (`AIDLE_REMOTE_PORT`); `tailscale` runs `tailscale serve --bg --https=443` to it, so the phone uses `https://<machine>.<tailnet>.ts.net` with a valid certificate. With only `tailscale`, the server stays on loopback. The choice survives restarts.
- The remote server **does not accept the main token**, and the device tokens do not work on the local one. `Host` is not checked there (it is reached by IP or `*.ts.net`); the protection is the bearer token, which browsers never send on their own.
- Pairing: `POST /remote/pairing` returns an 8-character code valid for 5 minutes and a `payload` for the QR (`{"v":1,"urls":[...],"code":"..."}`). The phone calls `POST /pair` `{"code", "name"}` on the remote server and gets `{"device_id", "token"}`. The code works once and is burned after 5 wrong tries.
- `GET /remote` returns the state (listening, LAN URL, Tailscale state, paired devices without their tokens); `DELETE /remote/devices/{id}` revokes one. Administration is only on the local server.
- Limits: the LAN is plain HTTP (use Tailscale away from home); turning it off closes the port and refuses new requests, but a WebSocket already open stays until it closes.

Errors: `{"error": {"code", "message"}}` with `400 invalid`, `401 unauthorized`, `403 forbidden`, `404 not_found`, `409 conflict`, `500 git|internal` and `503 agent_unavailable`.

## Routes

| Method and path | Body | Response |
|---|---|---|
| `GET /health` | | `{status, version}` |
| `GET /requirements` | | `RequirementsDto`: whether `git` and Claude Code are installed and signed in (`ready`), checked again on every call. The first-run screen uses it |
| `GET /snapshot` | | `SnapshotDto`: non-archived repositories, workspaces and sessions, plus `lastEventId`. Includes the conductor workspace (`kind`), but not its repository |
| `GET /repositories` | | `RepositoryDto[]` |
| `POST /repositories` | `{path}` (absolute; any folder inside the repository) | `201 RepositoryDto` |
| `GET /repositories/{id}` | | `RepositoryDto` |
| `PATCH /repositories/{id}` | `RepositoryPatchBody` (absent keeps, `null` clears the script; `memory` turns repository memory on or off; `namedScripts` replaces the whole list of named scripts, see below) | `RepositoryDto` |
| `DELETE /repositories/{id}` | | `204`; `409` while it has open workspaces or a routine uses it |
| `GET /repositories/{id}/branches` | | `string[]`: local and remote branches |
| `GET /history` | | `WorkspaceHistoryDto[]`: archived workspaces (not the conductor's), newest first, with PRs and usage per session |
| `GET /search?q=&limit=` | | `SearchHitDto[]`: messages from every conversation (also finished workspaces) that contain all the words in `q`, best match first; `limit` defaults to 20, max 50. Words match as prefixes from 3 letters, ignore case and accents, and English variations count as one (`round`, `rounded`). The `snippet` marks what matched between `\u0001` and `\u0002`. Tool calls and outputs are not indexed, and neither are the conductor's conversation and the `[task update]` messages |
| `POST /conductor` | | `ConductorResponse`: `{name, workspace, session}` of the [conductor](#conductor), creating what is missing |
| `POST /mcp` | one JSON-RPC message | the MCP server (see [MCP server](#mcp-server)); `202` for notifications, `400` for batches and invalid JSON, `405` for `GET` |
| `GET /routines` | | `RoutineDto[]`, each with its last run |
| `POST /routines` | `RoutineBody` | `201 RoutineDto` |
| `PATCH /routines/{id}` | `RoutineBody` (the whole form; without `allowedRules`, rules are kept) | `RoutineDto` |
| `DELETE /routines/{id}` | | `204`; the workspaces it created stay |
| `POST /routines/{id}/run` | | `202 RoutineRunDto`; `409` if the previous run is still working or waiting for you |
| `GET /routines/{id}/runs` | | `RoutineRunDto[]`: the 30 most recent |
| `GET /workspaces?repositoryId=&includeArchived=` | | `WorkspaceDto[]` |
| `POST /workspaces` | `{repositoryId, name?, baseBranch?, branch?}` | `202 WorkspaceDto` (`creating`) |
| `GET /workspaces/{id}` | | `WorkspaceDto` |
| `PATCH /workspaces/{id}` | `{status}` | `WorkspaceDto` |
| `POST /workspaces/{id}/retry-setup` | | `202 WorkspaceDto`; only if `failed` |
| `POST /workspaces/{id}/continue` | | `ContinueResponse`: after a merge, a new branch in the same worktree |
| `POST /workspaces/{id}/archive` | `{force?}` (optional) | `{workspace, warning}`; `409` with uncommitted changes and no `force` |
| `GET /editors` | | `EditorDto[]`: editors installed on this machine, plus the file manager |
| `POST /workspaces/{id}/open` | `OpenWorkspaceBody` | opens the worktree in the editor (only ids from `GET /editors`) |
| `GET /workspaces/{id}/catalog?refresh=` | | `CatalogDto`: commands and skills, agents, MCP servers, account limits and login type |
| `POST /workspaces/{id}/mcp` | `McpServerBody` | `204`; saves the server in Claude Code (`user` or `local` scope) |
| `DELETE /workspaces/{id}/mcp/{name}?scope=` | | `204` |
| `GET /workspaces/{id}/changes` | | `ChangeDto[]`: everything that differs from the base, committed or not, plus new files |
| `GET /workspaces/{id}/diff?path=` | | `FileDiffDto`: unified diff of one file |
| `GET /workspaces/{id}/files` | | `string[]`: worktree files (git-ignored ones are left out) |
| `GET /workspaces/{id}/file?path=` | | `FileContentDto`: text, base64 image, or just the size if binary |
| `GET /workspaces/{id}/artifacts` | | `ArtifactDto[]`: what is in `.context/` (except attachments), newest first |
| `POST /workspaces/{id}/artifacts/export?path=` | | `ExportedDto`: copies one `.context/` file to the Downloads folder (never overwrites: `name (1).ext`) and returns where it went |
| `POST /workspaces/{id}/attachments?name=` | the file bytes (up to 10 MB) | `201 AttachmentDto`: the path under `.context/attachments/`, to cite in the message |
| `GET /workspaces/{id}/pr` | | `PullRequestStatusDto`: the PR, what is left to commit and push, or `unavailable` with the reason |
| `POST /workspaces/{id}/pr` | `{title, body?, draft?}` | `201`; commits pending work with the title, pushes and opens the PR |
| `POST /workspaces/{id}/pr/push` | `{message}` | commits pending work and pushes to the PR |
| `POST /workspaces/{id}/pr/merge` | `{method: squash\|merge\|rebase, headOid}` | merge on GitHub; the branch stays |
| `GET /workspaces/{id}/setup-log` | | `{log}`: output of the setup run at creation, or `null` |
| `GET /workspaces/{id}/terminals` | | `TerminalDto[]` |
| `POST /workspaces/{id}/terminals` | `{kind: shell\|setup\|run\|script, name?, cols?, rows?}` | `201 TerminalDto`; `setup` and `run` replace the previous one, and a `script` replaces the previous one with the same name (names ignore case); `kind: script` needs `name`, the name of one of the repository's named scripts; `409` without the script |
| `DELETE /terminals/{id}` | | `204`; ends the process and forgets the terminal |
| `POST /terminals/{id}/stop` | | `204`; Ctrl+C, then kill after 3 s |
| `GET /workspaces/{id}/sessions` | | `SessionDto[]` |
| `POST /workspaces/{id}/sessions` | `{model?, effort?, permissionMode?, title?}` | `201 SessionDto` |
| `DELETE /sessions/{id}` | | `204`; ends the agent and erases the conversation |
| `GET /sessions/{id}` | | `SessionDto` (with `costUsd` and `pendingPermissions`) |
| `PATCH /sessions/{id}` | `{model?, effort?, permissionMode?, title?}` | `SessionDto`; model, effort and mode can change at any time, including mid-turn |
| `POST /sessions/{id}/messages` | `{text}` | `202`; `409` if a turn is in progress |
| `POST /sessions/{id}/cancel` | | `204` (idempotent) |
| `POST /sessions/{id}/permissions/{requestId}` | `{decision: allow\|deny\|always, message?, answers?}` | `204`; `404` if the request is no longer active |
| `GET /sessions/{id}/events?afterId=&limit=` | | `SessionEventDto[]` (default 500, maximum 2000) |

Archiving removes the worktree and **keeps the branch**.

**Attachments:** the name is reduced to its last component, each attachment gets its own folder, and `.context/attachments/` has a `.gitignore` that ignores everything. If the repository has a symlink on that path, the upload is refused (`409`). Over the limit, `413`.

**Reading the worktree:** the five routes are read-only and return `409` if the workspace has no worktree. `path` is relative to the root; paths that escape it (including through symlinks) are refused with `400`. The comparison is against the point where the branch left the base (`merge-base`), and `.context/` does not count as a change. Diffs and text are cut at 400 KB (`truncated`), images over 5 MB are not sent, and the artifact list stops at 200.

**Agent questions** (`AskUserQuestion`) arrive as `permission_request`; answer with `allow` and `answers`, an object mapping `question text → answer` (multiple options joined by `", "`). **Plans** (`ExitPlanMode`) too: `allow` approves, and the agent leaves `plan` mode, which the session then reflects (`session.updated`).

**Sending to an automatic session** (`toolName: "SendToAutomaticSession"`) is the daemon's own `permission_request`, in the conductor's conversation: its agent called `send_message` for a session in automatic permission mode. `input` is `{workspaceId, workspace, sessionId, session, text}`, and `text` is exactly what will be sent. `requestId` starts with `aidle-approval-`. It takes only `allow` or `deny` (with an optional `message` for the conductor); `always` and `answers` are `400`. `allow` sends the message before answering: if it cannot be sent (8 agents already working, the target started working or was archived) the answer is `409` with the reason and nothing is sent. No guardrail or `aidle.json` rule applies to it.

Its `permission_resolved` has `decision` `allow`, `deny` or `expired`; `expired` comes with `reason`: the send failed after your approval, you did not answer within 10 minutes, the turn was stopped or ended, the call was dropped, or the daemon restarted.

**Effort** (`effort`) is `low`, `medium`, `high`, `xhigh` or `max`; empty uses the Claude Code default.

**Catalog and MCP:** the daemon starts a `claude` just to ask (`initialize`, `mcp_status` and `get_usage`), sending nothing to the model, and keeps the answer for 60 s. It answers as soon as commands are known; while MCP servers are still connecting, `complete` is `false` and asking again returns the newer state. The user's session start hooks run during that query. The answer leaves out server configuration, which may hold secrets. Adding and removing go through `claude mcp`; the server JSON is passed as an argument, so headers and variables show in the process list while it runs. After a change, idle agents are stopped and resume with `--resume` on the next message.

**Workspace fields.** Every `WorkspaceDto` has `kind` (`work`, or `conductor` for the conductor's own workspace) and `parentSessionId` (the conductor session that started it with `start_task`, `null` otherwise).

## Conductor

The conductor is one built-in conversation that hands work to other workspaces ([ADR 0009](adr/0009-built-in-conductor.md); flow in [architecture.md](architecture.md#conductor)).

`POST /conductor` takes no body and returns its `name` (`Maestro`), `workspace` and `session`. The first call creates an internal empty repository, a workspace of `kind: conductor` and its single session in `ask` mode; later calls return the same ones. It starts no agent: that happens with the first message, through the ordinary `POST /sessions/{id}/messages`. The web UI calls it as soon as it is connected. It answers `409` if the workspace cannot be made ready.

The conductor refuses some ordinary operations, all with `409`: a second session in its workspace, changing its session's `permissionMode`, and archiving its workspace. Creating a workspace in its repository is `400`. Deleting its session is allowed: the next `POST /conductor` makes a new one, and tasks started by the old one no longer report to it.

### Task updates

When a session in a workspace started by the conductor finishes a turn, stops for you or fails, the daemon writes to the conductor's conversation. It is stored as a `user_message` whose payload, besides `text`, carries a marker:

```json
{
  "text": "[task update]\n- fix-login (workspaceId: …, sessionId: …): finished\n  Last reply: …",
  "source": "task_update",
  "tasks": [{ "workspaceId": "…", "sessionId": "…", "state": "finished" }]
}
```

`state` is `finished`, `needs_user`, `failed` or `not_sent` (a [message waiting for your approval](#conductor-messages-to-automatic-sessions) that a daemon restart dropped; the ids are those of its target). The text also quotes the agent's last reply, the error and the pending requests, each put on one line and cut at 600 characters.

- Notices are held for 3 seconds so that close ones arrive together, one per session (the newest state wins).
- They are delivered only while the conductor is idle, at most 6 times per minute.
- A notice that went stale before delivery (the request was answered, the session is working again, or it was archived or deleted) is dropped.
- Stopping or archiving a task sends no notice, and drops the one it had queued.
- If the conductor's last turn used more than 80% of its context window, the daemon first sends `/compact`, as a `user_message` with `source: "auto_compact"` (no `tasks`). Clients show it as a note, not as something you typed.
- The queue lives only in memory: restarting the daemon loses it. Pressing Stop on the conductor does not: its turn ends and the queued notices are delivered as usual. Deleting the conductor's conversation clears its queue.

The wake-up flow is tested with the fake agent only, not with the real `claude`.

## Fact of the day

The only call the daemon makes to a site by itself (apart from `gh`): one `GET` to the Wikipedia "On this day" feed, with the language and the date, nothing from the user or the projects. The answer is kept in memory for 12 hours per language and day, and a failure for 10 minutes. `curiosities_url` in the config changes the source or, set to `None`, turns it off (tests do).

| Method and path | Body | Response |
|---|---|---|
| `GET /curiosities?lang=&month=&day=` | | `CuriosityDto[]`: `{text, year}`, the events of "On this day" from Wikipedia (births are left out); `lang` is `en`, `pt`, `es`, `fr`, `de` or `it`; `400` for another language or date, `502` when Wikipedia does not answer |

## Characters

The mascot's characters, in the [`aidle.character/1` format](characters.md). They need the daemon token; the conductor uses the MCP tools instead.

| Method and path | Body | Response |
|---|---|---|
| `GET /characters` | | `CharacterSummaryDto[]`: `{id, name, size, builtin, active}`, built-ins first, then yours by name |
| `GET /characters/{id}` | | the document, byte for byte as stored; `404` |
| `PUT /characters/{id}` | the document (the raw JSON file) | `201` if new, `204` if replaced; `400` with the validator's message, also when the `id` inside differs from the path; `409` for a built-in id |
| `DELETE /characters/{id}` | | `204`; `404`; `409` for a built-in. Deleting the active one falls back to `goatee` |
| `GET /characters/active` | | the active character's document |
| `PUT /characters/active` | `{id}` | `204`; `404` |
| `POST /characters/{id}/export` | | `ExportedDto`: writes `<id>.character.json` to the Downloads folder, never overwriting |

Saving, deleting and activating send `characters.changed` on the WebSocket.

## WebSocket

`GET /ws?token=…&lastEventId=…`. Only the daemon sends (`ServerMessage`); commands go over REST.

| `type` | Content | Stored? |
|---|---|---|
| `hello` | `lastEventId`: highest event id in the database. Always the first message | |
| `workspace.updated` | the whole `workspace` (includes setup progress) | no |
| `session.updated` | the whole `session` (state, model, cost, pending requests) | no |
| `session.event` | `event` (types and payloads in [domain-model.md](domain-model.md#session-events)) | yes |
| `session.delta` | `sessionId`, `text`: a chunk of a streaming reply | no |
| `routines.changed` | routines or runs changed: fetch `/routines` again | no |
| `sections.changed` | `sections`: the whole list | no |
| `characters.changed` | no content: a character was saved, deleted or activated, fetch `/characters` again | no |
| `resync` | the client missed messages: redo the snapshot | |

**First load:** open the WebSocket, wait for `hello`, then fetch `/snapshot` and the history of open sessions. Events arriving through both paths are recognized by `id`.

**Reconnection:** open with `lastEventId=<last seen>`; session events stored after it are replayed (up to 5000, otherwise `resync`). Since `*.updated` is not stored, fetch `/snapshot` again.

**Streaming:** build the text from `session.delta` and replace it with the `assistant_message` when it arrives.

`session.usage` (`{sessionId, contextTokens, contextWindow, limits}`) is the usage of a turn in progress. Like `session.delta`, it is not stored; the final `usage` event replaces it.

## Pull requests

They talk to GitHub through `gh` ([ADR 0006](adr/0006-github-via-gh.md)), which must be installed and logged in; `git push` uses the user's credentials. `.context/` never goes into a commit, and there is no `--force`.

Publishing is refused (`409`) while the agent is mid-turn or if the worktree left the workspace branch. GitHub errors come back as `502` with the `gh` message. The merge only happens if the PR's last commit is still `headOid`.

The workspace status follows PR state **changes**: an open PR (even one created by the agent) moves `backlog`/`in_progress` to `review`; a merge moves it to `done`. The daemon finds changes when someone queries `GET .../pr` and, in the background, every 5 minutes (`AIDLE_PR_CHECK_SECS`; `0` disables it, minimum 60 s), which reaches the UI as `workspace.updated`.

The background check is frugal with `gh`: only ready, non-archived workspaces with a linked and still `open` PR (with none, nothing is called); each round runs one `gh auth status` and one `gh pr view <n> --json state` per PR, one at a time, 2 s apart. It does not discover new PRs (that stays with `GET .../pr`). A failure on one PR does not stop the others; if nothing succeeds (no `gh`, no login, no network), the wait doubles up to 8x the interval, and the log only warns when the problem changes and when it recovers.

**Continue:** only with the workspace PR `merged`, no agent working and no uncommitted changes (`409`). Fetches the base from `origin`, creates `<branch>-v1` (then `-v2`, …) from `origin/<base>`, which becomes the workspace base, unlinks the PR and moves the status back to `in_progress`. The old branch stays; if it has commits that did not make it into the PR, `warning` says so.

## Routines

A prompt with a schedule (local `HH:MM` and weekdays, 0 = Monday). Each run creates an ordinary workspace (`<routine>-MMDD-HHMM`) and session and sends the prompt; confirming means replying in the chat. Without a repository, the workspace comes from an empty repository at `<data>/Routines`, registered as `Routines` on first use. A repository used by a routine cannot be removed (`409`).

- **Scheduler:** checks the clock every 20 s. Anything due while the computer was off or asleep runs **once** when the daemon looks again, flagged `late`. The daemon must be running.
- **Modes:** `confirm` uses the `ask` permission and instructs the agent to only read, propose and wait; `auto` uses the `auto` permission mode, so the run never waits for a permission. The waiting in `confirm` is an instruction: whatever your Claude Code settings already allow will not ask for permission.
- **Always allow:** in a routine conversation the rule is also saved on the routine and passed to future runs (`--settings`).
- **Nothing to do:** if the first turn's reply ends with `[nothing-to-do]` and no file changed, the workspace is archived, the branch deleted and the reply kept in the routine history.
- **Overlap:** while the previous run is working or waiting for a permission, the next one does not start and the reason is recorded in the history.

## Terminals

`GET /terminals/{id}/ws` (accepts `?token=`, like `/ws`). Each terminal is a PTY in the worktree: `shell` is the user's shell as a login shell; `setup` and `run` run the repository script with `WORKSPACE_NAME`, `WORKSPACE_PATH`, `ROOT_PATH`, `BASE_BRANCH` and `PORT`. On connect the daemon sends the tail of the output (up to 200 KB) and continues live in **binary frames**; process exit arrives as the text `{"type":"exit","code":0}`. The client sends `TerminalInput`: `{"type":"input","data":"…"}` or `{"type":"resize","cols":…,"rows":…}`.

Terminals live only in the daemon's memory: restarting it ends them all. At most 12 per workspace, and archiving the workspace closes its terminals.

## Sections

| Route | Body | Response |
|---|---|---|
| `POST /sections` | `{ name }` (1 to 60 characters, unique) | `201` `SectionDto` |
| `PATCH /sections/{id}` | `{ name }` | `204` |
| `DELETE /sections/{id}` | | `204`; its workspaces end up without a section |

Moving is `PATCH /workspaces/{id}` with `sectionId` (`null` removes it). `/snapshot` includes `sections`, and every change sends `sections.changed` with the whole list.

## Named scripts

Besides setup, run and archive, a repository has any number of scripts with a name (`namedScripts`: `[{name, command}]`, in `RepositoryDto`, `RepositoryPatchBody` and `RepoConfigDto`). You start one by name with `POST /workspaces/{id}/terminals {kind: "script", name}`; it runs in the worktree with the same environment as the other scripts (`$PORT` and friends), and its terminal carries the name. Names are 1 to 40 characters on one line, unique ignoring case, each with a command, at most 20 per repository; a bad list is a `400`. An approved `aidle.json` can define `namedScripts` too, and then it replaces the list from Settings.

## MCP server

`POST /mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server over plain HTTP, so an agent can hand work to other workspaces and draw characters. It is stateless: one JSON-RPC message per request, the reply in the body, no SSE and no session. It serves `initialize`, `ping`, `tools/list` and `tools/call`, for protocol versions `2025-06-18`, `2025-03-26` and `2024-11-05`.

The built-in [conductor](#conductor) gets this server from the daemon; there is nothing to set up. To give another Claude Code access, use the daemon token (the Add MCP server dialog in Aidle takes the same URL and header):

```sh
claude mcp add --transport http aidle http://127.0.0.1:7433/mcp \
  --header "Authorization: Bearer $(cat ~/.aidle/token)"
```

| Tool | What it does |
|---|---|
| `list_repositories` | Registered repositories (the conductor's own is left out) |
| `list_workspaces` | Open workspaces and their sessions; optional `repositoryId`. The conductor's is left out |
| `start_task` | `prompt`, optional `repositoryId`, `name`, `baseBranch`, `model`, `effort`, `permissionMode`: creates a workspace (waits up to 2 minutes for it), opens a session and sends the prompt. Returns at once. Without `repositoryId` it uses an empty scratch repository, `<data>/Scratch`, registered as `Scratch` |
| `send_message` | `sessionId`, `text`: a follow-up to a session that is not working. From the conductor to a session in automatic mode, it [asks you first](#conductor-messages-to-automatic-sessions) and returns after your answer |
| `get_session` | State, pending requests and last reply |
| `read_messages` | `sessionId`, optional `afterEventId` and `limit` (default 20, max 50): messages without tool calls, oldest first; page with `nextAfterEventId`. Each text is cut at 20,000 characters |
| `wait_for_sessions` | `sessionIds` (1 to 8), `timeoutSeconds` (default 120, max 600): returns when none is working. A session that needs your permission or an answer counts as stopped (`needsUser`) |
| `stop_session` | `sessionId`: interrupts the turn; the conversation stays. Refused for the conductor's own session |
| `archive_workspace` | `workspaceId`: removes the worktree, keeps the branch. Refused while a session is working or with uncommitted changes (there is no `force`), and for the conductor's workspace |
| `list_characters` | Built-in and user characters, with size and which one is active |
| `get_character` | `id`: the whole document |
| `save_character` | `document` (object, or the same as a string): validates and stores it, replacing yours with the same id. Returns `states`, `missingStates` and `replaced`. Does not activate it |
| `preview_character` | exactly one of `id` or `document` (not necessarily saved); optional `states` and `scale` (1 to 12, default 6, lowered to keep the image within 1536 px). Returns a JSON summary and an `image/png` content block with the sprite sheet |
| `set_active_character` | `id`: makes it the one the app shows |

Limits: sessions it creates use `ask`, `plan` or `accept-edits`, never automatic mode. At most 8 agents work at once, counting yours and the conductor's own turn (`start_task` and `send_message` refuse past that), which also stops an agent that starts agents without end. A tool that fails returns `isError` with the reason; bad arguments are JSON-RPC errors.

### Conductor messages to automatic sessions

A session in automatic mode acts without asking, and the conductor may have been misled by what another agent reported. So when the caller is the conductor, `send_message` to such a session shows you [the request](#routes) in the conductor's conversation, with the whole text, and waits. The call succeeds with `approvedByUser: true` only if you approve; otherwise it returns `isError` saying why nothing was sent. It is also refused, without asking, when there is no conductor turn running, the target is working or archived, or the text has characters that would not show on screen (control characters other than tab and line breaks, zero-width spaces, direction overrides, Unicode tags). Calls with the daemon token send directly, as before.

After a daemon restart the pending request is expired and the conductor gets a [task update](#task-updates) with `state: "not_sent"`.

The daemon sets a `timeout` for its server in the conductor's MCP configuration and turns off Claude Code's automatic backgrounding of MCP calls (`CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS=0`), so the agent waits for the answer.

### The conductor's token

The conductor's agent does not receive the daemon token. When its process starts, the daemon passes it a token of its own, `<session id>.<secret>`:

- The secret is stored in `<data>/mcp-tokens/<session id>/token` (0600 on Unix). The token reaches the agent in the `AIDLE_MCP_TOKEN` environment variable; the MCP configuration on the command line only names the variable.
- It opens `POST /mcp` and nothing else: every other route answers `401`.
- It stops working when the session is archived or deleted, or if the session is not the conductor's.
- Calls made with it are what set `parentSessionId` on new workspaces, and `send_message` with it [needs your approval](#conductor-messages-to-automatic-sessions) for sessions in automatic permission mode.
- It can call every tool in the table above, and the calls show no permission card.

## `aidle.json`

| Route | Body | Response |
|---|---|---|
| `GET /workspaces/{id}/config` | | `RepoConfigDto`: the file content, whether it is approved, the read error and the setup and run scripts in effect |
| `POST /workspaces/{id}/config/trust` | `TrustConfigBody`: the reviewed content | `RepoConfigDto`; `409` if the file changed since the review |

**Memory.** With `memory` on for a repository, the first message of a new conversation searches the repository's earlier messages (finished workspaces included, the conversation itself excluded) for the message's keywords: words of 4+ letters that are not common ones, at least two of them. The best three go into the system prompt as background to check, not as instructions, and the conversation gets a `context` event `{kind: "memory", notes: [{sessionId, workspace, fromUser, preview}]}` before the user message. Later messages of the same conversation and resumed conversations do not search again.

`permission_resolved` events decided by the guardrails carry `auto: true`, `rule`, `toolName` and, when refused, `reason`; they have no `permission_request` before them. See [Security](architecture.md#security).

## Known limitations

- Terminals have only been tested on Unix; Windows ConPTY is not validated yet.
- Permission requests have no timeout: the agent waits for a reply, a cancel or the end of the process. The exception is the conductor's [message to an automatic session](#conductor-messages-to-automatic-sessions), which expires after 10 minutes.
- A turn in progress survives a daemon restart ([ADR 0008](adr/0008-agent-supervisor.md)); idle agents exit, and the conversation continues with `--resume`. Terminals do not survive. A reattached routine run is not archived on its own when it ends with `[nothing-to-do]`.
- A second instance on the **same port** fails to start. Two instances on different ports over the same data directory are not detected.
- No limit on concurrent agents outside the MCP server. One `claude` process stays alive per used session until it is cancelled, archived or the daemon exits.
