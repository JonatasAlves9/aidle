# ADR 0006: GitHub through `gh`, behind an interface

Status: accepted (for the current single-user, local use). Revisit before shipping packaged releases.

## Context
Aidle needs to create PRs, read checks and reviewers, and link the PR to the workspace. The user should not have to configure anything before using it. Options:

| Option | Prior setup | Notes |
|---|---|---|
| `gh` CLI | Have `gh` installed and logged in | No app registration. The token lives in `gh`'s keychain. |
| Own GitHub App + device flow | The maintainer registers the app once; the user just clicks "Sign in" | Best experience for a public product. Fine-grained permissions, but the app must be installed on the account or organization, and an org may require approval. Forks need their own app. |
| Borrowing another tool's `client_id` (`gh`, VS Code) | None | Fragile and against GitHub's terms. Rejected. |

## Decision
1. **Use `gh`** for everything that talks to GitHub: `gh auth status`, `gh pr create`, `gh pr view --json`, `gh pr checks`, `gh pr merge`. No app to register and no token stored by Aidle.
2. **Login can happen in the interface.** The daemon runs `gh auth login --web`, reads the one-time code `gh` prints, shows it in Aidle and waits for authorization in the browser. **Unvalidated hypothesis:** `gh` may not print the code in a readable way without an interactive terminal. Validate with a spike before building. Plan B: the screen shows the `gh auth login` command to paste into a terminal and detects the login on its own.
3. **Behind a `GitHost` interface** in the daemon (authentication, create PR, read PR and checks, merge). Today the implementation is `gh`. A GitHub App implementation with device flow can be added without changing the rest.
4. **If `gh` is not installed**, the accounts screen explains how to install it and disables PR actions. The rest of Aidle works.
5. `git push` and `clone` still use the system `git`, with the credentials the user already has.

## Consequences
- No secret or `client_id` in the repository.
- Aidle depends on an external tool and its output format. Always use `--json` where it exists, and document the minimum `gh` version.
- Windows and Linux depend on `gh` being on the daemon's `PATH`. If the daemon runs as a service, its `PATH` may differ from the user's terminal.
