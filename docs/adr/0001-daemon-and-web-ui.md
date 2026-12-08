# ADR 0001: Headless daemon + web UI

Status: accepted

## Context
The app must keep agents running with the window closed, run on macOS, Linux and Windows and, later, allow remote access.

## Decision
A headless daemon holds all the logic. The UI is a web application that talks to it over REST and WebSocket. The desktop app is a thin shell hosting that UI.

## Consequences
- (+) Agents survive closing the UI. Remote access comes almost for free.
- (+) The UI can be tested in a browser, without the shell.
- (−) The local API has to be protected (token, Origin, loopback).
- (−) The daemon lifecycle (install, update, restart) becomes our responsibility.
