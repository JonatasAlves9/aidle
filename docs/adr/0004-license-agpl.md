# ADR 0004: AGPL-3.0-or-later

Status: accepted

## Context
Nobody should be able to take the project and build a closed product on top of it.

## Options
- MIT/Apache-2.0: permissive, they allow closed products. Rejected.
- GPL-3.0: requires distributed derivatives to stay open, but does not cover use as a network service.
- **AGPL-3.0:** since the project is a daemon with a UI reachable over a network, the network clause (section 13) requires anyone offering a modified version as a service to publish the source.
- BSL/SSPL: not open source according to the OSI. Rejected.

## Decision
AGPL-3.0-or-later, with an `SPDX-License-Identifier: AGPL-3.0-or-later` header in each source file (generated files and already published SQL migrations excepted).

## Consequences
- (+) Derivatives, SaaS included, have to stay open.
- (−) Some companies avoid AGPL, which may reduce corporate adoption.
- Dependencies must be AGPL-compatible (MIT, Apache-2.0, BSD and MPL-2.0 are fine).
- Running Claude Code as an external process does not make this project a derivative of it, but the CLI's terms of use should be checked before distributing releases.
