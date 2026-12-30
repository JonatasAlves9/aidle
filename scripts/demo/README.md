# Demo data for screenshots

Opens the installed Aidle app against a throwaway daemon (port 7533, data in `/tmp/aidle-demo`) with a small demo repository, four workspaces and a scripted agent (`agent.py`). Your real `~/.aidle` is not touched. The UI settings (glass sidebars, accent) are the app's own, so they carry over.

```sh
scripts/demo/demo.sh start   # opens the app with the demo data
scripts/demo/demo.sh stop    # stops that daemon and app
```

What you get: `dark-mode` (finished, with a diff), `cart-tests` (waiting on a permission card), `rounding` (waiting on a question) and `faster-search` (in Review). The screenshots in `docs/images/` are `workspace.png` (open `dark-mode`), `overview.png` and `permission.png` (open `cart-tests`).
