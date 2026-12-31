# Domain model

## Entities

```
Project 1─* Repository 1─* Workspace 1─* Session 1─* SessionEvent
                              │
                              ├─* Terminal
                              ├─* DiffComment
                              └─* PullRequestLink
Section 1─* Workspace
```

- **Project** (optional, V2): groups several repositories.
- **Repository**: local path, remote, default branch, scripts and files to copy.
- **Workspace**: a worktree with its own branch. It has a `status` (board column: `backlog`, `in_progress`, `review`, `done`), chosen by the user, and a `state` (worktree lifecycle: `creating`, `ready`, `failed`, `archived`), controlled by the daemon. Archived is a `state`, not a `status`. The sidebar section is a separate, optional grouping.
- **Session**: an agent running in a workspace. State: `idle`, `running`, `waiting_for_user`, `failed`, `archived`.
- **SessionEvent**: normalized append-only log (types below).
- **Terminal**: a PTY attached to a workspace (kind: `shell`, `setup`, `run`).
- **DiffComment**: a comment on a file/line that can be sent to the agent.
- **PullRequestLink**: workspace ↔ PR (url, number, state).
- **Section**: a user-defined visual grouping in the sidebar.
- **Artifact**: files the agent produces, kept in the workspace's `.context/`.

## The conductor workspace

An install has at most one. It is an ordinary worktree with one session, told apart by `kind`, and created on the first `POST /conductor`:

- Its repository is an empty one the daemon creates in `<data>/Conductor`. It is left out of the repository list, no other workspace can be created in it, and the UI keeps the workspace out of the sidebar, the Overview and Finished.
- It cannot be archived, takes no second session and its permission mode stays `ask`.
- Tasks that belong to no repository go to another empty one, `<data>/Scratch`, which is a normal, visible repository named `Scratch`. Its workspaces are ordinary ones.

## SQLite schema

The source of truth is `crates/aidle-store/migrations/`; the block below is the original draft. **Differences in what is implemented:**

- `pull_request_links` arrived in migration `0004`; the current PR is the one linked last. `terminals` and `diff_comments` do not exist yet (terminals live only in the daemon's memory, and diff comments only in the UI until sent). `sections` and `workspaces.section_id` arrived in `0010`, without `position`: they are ordered by creation.
- `workspaces`: `UNIQUE (repository_id, name)` (the UI uses the name as a route); `CHECK` on `status` and `state`; new columns `setup_step` (creation steps already done, to resume where it failed) and `failed_step` (name of the failed step).
- `sessions`: `CHECK` on `permission_mode` and `state`.
- `routines` and `routine_runs` arrived in migration `0006` (see [api.md](api.md#routines)).
- `workspaces.kind` (`work` by default, or `conductor`) and `workspaces.parent_session_id` arrived in `0015`. The second is the conductor session that started the workspace; it has no foreign key, so deleting that conversation does not depend on them. The partial unique index `idx_one_conductor` allows at most one non-archived conductor workspace.
- `message_search` (full-text search, `0012`) skips `user_message` events that carry a `source` (`task_update` and `auto_compact`: written by the daemon, not by you) since `0016` and `0017`, which also remove the ones already indexed. Searches and history only return workspaces of kind `work`.
- `session_events`: triggers reject `UPDATE` and `DELETE` (the log is append-only). `type` has no `CHECK`, so new types need no migration.
- Migrations are versioned in `PRAGMA user_version`, forward only. A database newer than the known version is refused.

Original draft:

```sql
CREATE TABLE repositories (
  id            TEXT PRIMARY KEY,           -- uuid
  name          TEXT NOT NULL,
  path          TEXT NOT NULL UNIQUE,
  remote_url    TEXT,
  default_branch TEXT NOT NULL DEFAULT 'main',
  setup_script  TEXT,
  run_script    TEXT,
  archive_script TEXT,
  copy_files    TEXT NOT NULL DEFAULT '[]', -- json array
  created_at    INTEGER NOT NULL
);

CREATE TABLE sections (
  id        TEXT PRIMARY KEY,
  name      TEXT NOT NULL,
  position  INTEGER NOT NULL
);

CREATE TABLE workspaces (
  id            TEXT PRIMARY KEY,
  repository_id TEXT NOT NULL REFERENCES repositories(id),
  section_id    TEXT REFERENCES sections(id),
  name          TEXT NOT NULL,
  branch        TEXT NOT NULL,
  base_branch   TEXT NOT NULL,
  path          TEXT NOT NULL UNIQUE,
  status        TEXT NOT NULL DEFAULT 'in_progress',
  port_base     INTEGER,
  state         TEXT NOT NULL DEFAULT 'creating', -- creating|ready|failed|archived
  failure_reason TEXT,
  created_at    INTEGER NOT NULL,
  archived_at   INTEGER
);

CREATE TABLE sessions (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  agent         TEXT NOT NULL,              -- 'claude-code'
  model         TEXT,
  effort        TEXT,                       -- low|medium|high|xhigh|max; NULL = default
  permission_mode TEXT NOT NULL DEFAULT 'ask',
  agent_session_id TEXT,                    -- agent's own id, to resume
  title         TEXT,
  state         TEXT NOT NULL DEFAULT 'idle',
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
);

CREATE TABLE session_events (
  id          INTEGER PRIMARY KEY AUTOINCREMENT, -- global order, used as lastEventId
  session_id  TEXT NOT NULL REFERENCES sessions(id),
  type        TEXT NOT NULL,   -- message|tool_use|tool_result|permission_request|usage|status|context|error
  payload     TEXT NOT NULL,   -- json
  created_at  INTEGER NOT NULL
);
CREATE INDEX idx_events_session ON session_events(session_id, id);

CREATE TABLE terminals (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  kind          TEXT NOT NULL,
  command       TEXT,
  state         TEXT NOT NULL,     -- running|exited
  exit_code     INTEGER,
  created_at    INTEGER NOT NULL
);

CREATE TABLE diff_comments (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  file_path     TEXT NOT NULL,
  line          INTEGER,
  side          TEXT,              -- old|new
  body          TEXT NOT NULL,
  sent_to_session_id TEXT REFERENCES sessions(id),
  resolved      INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL
);

CREATE TABLE pull_request_links (
  id            TEXT PRIMARY KEY,
  workspace_id  TEXT NOT NULL REFERENCES workspaces(id),
  url           TEXT NOT NULL,
  number        INTEGER,
  state         TEXT,              -- open|merged|closed
  UNIQUE (workspace_id, url)
);
```

## Session events

`session_events.type` and its `payload` (JSON, camelCase):

| type | payload |
|---|---|
| `user_message` | `text`; on messages the daemon writes to the conductor, also `source: "task_update"` and `tasks` ([api.md](api.md#task-updates)) |
| `assistant_message` | `text`, `messageId` (`null` for the partial text of an interrupted turn) |
| `tool_use` | `toolUseId`, `name`, `input` |
| `tool_result` | `toolUseId`, `isError`, `content` |
| `permission_request` | `requestId`, `toolName`, `input`, `description`, `suggestions` |
| `permission_resolved` | `requestId`, `decision` (`allow`, `deny`, `always`, `expired`), `answers` (only when answering a question), `reason` (only when the daemon expires [its own request](api.md#conductor-messages-to-automatic-sessions)) |
| `usage` | `ok`, `turnCostUsd`, `inputTokens`, `outputTokens`, `cacheReadTokens`, `cacheCreationTokens`, `contextTokens`, `contextWindow`, `limits` (`fiveHour`, `sevenDay`: 0 to 1), `apiKeySource` (`none` on a subscription), `mcpServers` (`name`, `status`, `tools`). The last five may be `null` |
| `context` | `kind` (`compacted` or `cleared`); on compaction, `automatic`, `preTokens` and `postTokens` (the agent's estimate). Comes from `/compact` and `/clear`, which are ordinary messages |
| `status` | `state` (`cancelled`, `interrupted`) |
| `error` | `message` |

- `expired` marks a request left unanswered because the agent process died (cancel, crash or machine restart): the agent resumed with `--resume` no longer sees it.
- A permission decision is an event of its own, so the UI can rebuild "allowed/denied" after reloading.
- Streaming text deltas are **not stored** one by one: they go over the WebSocket (`session.delta`), and the full message follows as `assistant_message`. If the turn is interrupted first (Stop or agent crash), the daemon stores what had arrived. A daemon restart loses the partial text.
- History (`GET /history`) sums the `usage` events per session (`session_metrics` view). Deleting a session erases the conversation and keeps the numbers in `deleted_session_metrics`. Continuing in a workspace marks the old PR as `unlinked` without deleting it.
- A session's cost is the sum of `turnCostUsd` over its `usage` events. Claude Code's `total_cost_usd` accumulates per process; the adapter stores the difference (see the [M1 spike](spikes/m1-claude-stream.md)).
- `session_events.id` is global and increasing: it serves as `lastEventId`. Workspace events (`workspace.updated`) are not persisted; on reconnect the client fetches the snapshot over REST.

## State machines

**Workspace.state:** `creating → ready → archived`, plus `creating → failed` and `failed → creating` (retry). Creation runs in steps (worktree, copy, setup): `setup_step` counts the finished ones, and `failed_step` and `failure_reason` say where and why it stopped. Archiving a workspace archives its sessions.

**Session.state:** `idle ⇄ running`, `running → waiting_for_user` (permission or question), `running → failed`, any `→ archived`. When the daemon starts, a `running` or `waiting_for_user` session is reattached to its agent's supervisor; without one it goes back to `idle` (the conversation continues with `--resume`).

**Names in the UI:** the UI shows `waiting_for_user` as "Waiting for you", and the `accept-edits` permission mode maps to `acceptEdits` in the Claude Code CLI (`auto` is the same in both). The mapping happens at the edges (API and adapter).

## Conventions

- IDs: UUID v7 (time-ordered).
- Times: epoch milliseconds, UTC.
- Session events are never edited, only appended. The one exception is deleting a whole session, which takes the conversation with it.
