# ADR 0010: characters as text grids, and the mascot in a window of its own

Status: accepted

## Context
The app shows a pixel-art mascot that the user can replace, import from a file or ask an agent to draw, and that the desktop app can keep on top of other windows.

## Options
- **Format:** SVG or HTML, image files (PNG sprite sheets), or text grids with a palette. The first two can carry scripts or external references; images are hard for a model to write and to correct.
- **Where the floating mascot lives:** an overlay inside the main window, which disappears with it, or a second window.

## Decision
1. **`aidle.character/1`** ([characters.md](../characters.md)): JSON with a palette and frames as rows of text, small and strictly limited. The daemon validates it, with errors that point to the state, frame, row and column, and refuses unknown fields so a `/2` can extend it.
2. **Only pixels:** the UI draws the grids on a canvas. Nothing from a character is ever interpreted as SVG, HTML or CSS.
3. **The daemon renders the preview** as a PNG, so the agent that draws can look at the result.
4. **A second window (`pet`)**, created and destroyed on demand, with its own minimal capability: no dialogs, links or notifications. Every app command is a permission.
5. **Opt-in:** the mascot is off by default.

## Consequences
- (+) A character file from someone else is data: it cannot run anything.
- (+) A model can write and fix a character, and the same file exports and imports.
- (−) Small canvases, few colors and few frames are all the format offers.
- (−) The window runs the same UI bundle and holds the daemon token, so the capability limits what it asks of the shell, not of the daemon.
- (−) With the mascot hidden while the main window is hidden too, the app would have no window and no icon, so hiding the mascot shows the main window again.
- (−) Behavior over full-screen apps, on all Spaces, with several monitors and with the shortcut being pressed was not verified natively; Windows and Linux (X11 and Wayland) were not tried.
