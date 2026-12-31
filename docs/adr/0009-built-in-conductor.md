# ADR 0009: a built-in conductor that only delegates

Status: accepted

## Context
The daemon already had an MCP server with which an agent could start and follow others, but using it meant running `claude mcp add` with the daemon's token and keeping a session blocked in `wait_for_sessions`. We wanted one conversation, always there, where the user asks for things and other agents do them.

## Options
- **Where it lives:** a nullable `sessions.workspace_id` for a session with no workspace, or an ordinary workspace marked by a new `workspaces.kind`. Nearly everything (worktree, permissions, events, supervisor) assumes a workspace; the first would touch all of it.
- **How it gets the tools:** the user's own `claude mcp add`, or a configuration the daemon injects. The first puts the daemon token, which runs commands, in the user's Claude Code settings.
- **How it learns a task ended:** blocking in `wait_for_sessions`, or being woken by the daemon. Blocking keeps the conversation busy, so the user cannot talk to it meanwhile.

## Decision
1. **One hidden workspace of kind `conductor`**, with a single session, in an empty repository of its own. A partial unique index enforces one. `workspaces.parent_session_id` records what it started.
2. **The daemon injects the MCP configuration** (`--mcp-config`, `--strict-mcp-config`) with a token per conductor session that opens only `POST /mcp`, passed through an environment variable.
3. **It only delegates.** Writing, executing, sub-agent and scheduling tools are denied on the command line, and its guardrails refuse any tool that is not an Aidle one or a read and search one, so a new tool is refused by default.
4. **A message to a session in automatic mode needs your yes.** Such a session acts without asking, so the daemon holds the `send_message` call and shows you the target and the whole text on a card in the conductor's conversation; only that exact text is sent. It was refused outright before. The daemon makes the card itself, so no guardrail or `aidle.json` rule can approve it, and there is no "always". We chose to hold the call, and not to return at once and send later, so that stopping the turn voids the request and the conductor learns the outcome as the tool's result.
5. **The daemon wakes it** with a `[task update]` user message, marked `source: task_update`, coalesced, delivered only while it is idle and rate limited ([api.md](../api.md#task-updates)).

## Consequences
- (+) Workspaces, sessions, events and supervisors work unchanged, and there is nothing to set up.
- (+) The token the agent holds cannot reach the rest of the API.
- (−) Every list, search and history has to remember to leave this kind out.
- (−) Prompt injection: the update quotes what other agents replied, and those may have read anything. The persona calls them reports, not instructions, but that is only an instruction.
- (−) The Aidle tools run without a card. A misled conductor can start tasks (including in `accept-edits` mode), message sessions that are not in automatic mode (those in automatic mode need your approval), stop them, archive clean workspaces and change the mascot. "Ask before anything destructive" is in the persona, not enforced. The tasks still ask you for what their mode does not allow.
- (−) While a card is waiting, the conductor's turn is stopped on it: what you write to it is queued and task updates wait. It gives up after 10 minutes.
- (−) The card only protects what you read. A long message can hide an instruction in plain sight; characters that do not show are refused, but look-alike letters are not.
- (−) At most 8 agents work at once through the MCP server, and the conductor's own turn is one of them.
- (−) Queued notices live in memory: a daemon restart or stopping the conductor's turn loses them. It can recover with `list_workspaces` and `get_session`.
- (−) Deleting the conductor's session orphans its tasks: they no longer report to the new one.
- (−) A resumed conversation may keep the persona it started with, so changes to it are only guaranteed in a new one.
- That the real `claude` waits for the answer past its 60 s request timeout and its 2 minute backgrounding has a test run by hand.
- The wake-up flow is tested with the fake agent only. Delegation and the denied tools have a test against the real `claude` that is run by hand.
