# ADR 0008: one supervisor per agent, talking through files

Status: accepted

## Context
`claude` was a child of the daemon, connected by pipes: restarting the daemon (updating the app, a crash) ended every turn in progress. The conversation came back with `--resume`, but the ongoing work and the pending permission requests were lost.

## Options
- **A single supervisor for all agents:** a second daemon, with its own protocol and the same problem when it needs updating.
- **One supervisor per agent, over a socket:** needs a port or socket per OS, authentication and a buffer for output produced while nobody is connected.
- **One supervisor per agent, over files:** the file already is the buffer, and it works the same on the three OSes.

## Decision
The daemon executable itself, called with `__agent-host`, runs in a separate process group and owns one `claude`. The conversation goes through files in `<data>/agents/<session>/` (owner-only directory), and a file lock tells whether the supervisor is alive. The daemon records how far it has stored; when it comes back it rereads the output from the start (which rebuilds the accumulated cost and the pending requests) and only stores what was missing.

On shutdown, agents in the middle of a turn keep running and idle ones exit. On startup the daemon reattaches to the former and ends supervisors left without a turn.

## Consequences
- (+) Updating or restarting the daemon does not interrupt work, and a crash does not either.
- (−) The daemon reads the files every 30 ms, which adds a little latency to streaming.
- (−) The directory format is a contract between versions: a new daemon must read what an old supervisor writes.
- (−) If the daemon never comes back, the agent finishes its turn (or waits for a permission) and the process stays until killed.
- (−) If the daemon dies between storing an event and recording the position, the event repeats.
- (−) On Windows, an executable in use by a supervisor cannot be replaced; updates will have to handle that (M4).
- Restarting the machine still interrupts the turn.
