# Characters

A character is the pixel-art mascot: a small set of animations drawn as text grids. It appears in Settings → Character, on the [floating mascot](ui.md#floating-mascot) and in the cards of the conductor's drawing tools. The format is `aidle.character/1`, a JSON file. The validator in `crates/aidle-daemon/src/characters/format.rs` is the source of truth.

## Format

| Field | Type | Rules |
|---|---|---|
| `format` | string | exactly `aidle.character/1` |
| `id` | string | 1 to 40 characters: `a-z`, `0-9` and `-`. Reserved: `active`, `con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9` |
| `name` | string | 1 to 40 characters on one line, not blank, no control characters |
| `size` | `[width, height]` | two integers, each from 16 to 32 |
| `palette` | object | 1 to 24 entries. The key is one printable ASCII character, not `.` and not a space; the value is a `#rrggbb` color |
| `states` | object | animations by state name (see [States](#states)); `idle` is required |

Each entry of `states` is an animation:

| Field | Type | Rules |
|---|---|---|
| `fps` | integer | 1 to 12, frames per second |
| `loop` | boolean | optional, default `true`. With `false` the animation stops on its last frame |
| `frames` | list | 1 to 12 frames |

A frame is a list of exactly `height` strings, each exactly `width` characters long. Every character is a palette key, or `.` for transparent. The first string is the top row.

The whole file is at most 64 KB (65,536 bytes). Unknown fields are refused, at the top level and inside an animation, so a future version of the format can add them.

The limits combine: eight states of twelve 32×32 frames do not fit in 64 KB.

## States

| State | When the app shows it |
|---|---|
| `waiting` | a session is waiting for your permission or answer |
| `error` | a session reported an error in the last 8 seconds |
| `done` | a turn finished successfully in the last 4 seconds |
| `thinking` | the conductor is working |
| `working` | another agent is working |
| `idle` | nothing else applies |
| `sleeping` | nothing has happened for 10 minutes |
| `talking` | reserved: the app never picks it on its own |

When several apply, the first one in this table wins. A state the character does not draw falls back to `idle`. `talking` can only be seen in the preview of Settings → Character.

With reduced motion (the app setting or the system one), only the first frame of the current animation is shown.

## Minimal example

A 16×16 square with a face, with only the required state:

```json
{
  "format": "aidle.character/1",
  "id": "block",
  "name": "Block",
  "size": [16, 16],
  "palette": { "b": "#4cb8d4", "k": "#101418" },
  "states": {
    "idle": {
      "fps": 1,
      "frames": [
        [
          "................",
          "................",
          "...bbbbbbbbbb...",
          "...bbbbbbbbbb...",
          "...bbbbbbbbbb...",
          "...bbkbbbbkbb...",
          "...bbkbbbbkbb...",
          "...bbbbbbbbbb...",
          "...bbbbbbbbbb...",
          "...bbbkkkkbbb...",
          "...bbbbbbbbbb...",
          "...bbbbbbbbbb...",
          "...bbbbbbbbbb...",
          "................",
          "................",
          "................"
        ]
      ]
    }
  }
}
```

## Errors

The validator stops at the first problem and says where it is, counting frames, rows and columns from 1, so a person or a model can fix it directly:

```
state "done", frame 2, row 5, column 7: 'x' is not in the palette (use a palette key or ".")
state "idle", frame 1, row 3: has 15 characters, expected 16 (the width)
state "idle", frame 1: has 15 rows, expected 16 (the height)
```

Other messages name the field (`"palette": color of "a" must be "#rrggbb"`) or the state (`state "idle": unknown field "speed" (allowed: fps, loop, frames)`). The API returns them as `400 invalid`, and the MCP tools as a tool error.

## Built-in and user characters

`goatee` (the default) and `curly` ship with the daemon, in `crates/aidle-daemon/assets/characters/`. Both are 24×24 and draw every state except `talking`. They are read-only: their ids cannot be saved over or deleted.

Your characters are one file each, `<data>/characters/<id>.json` (`<data>` is `~/.aidle` by default). The id of the active one is in `<data>/characters/active`. A file that does not pass the validator, or whose `id` differs from its name, is ignored and logged by the daemon. If the active character no longer exists, `goatee` is used.

## Export and import

- **Export:** the download button in Settings → Character, or "Export" on a character card, writes `<id>.character.json` to your Downloads folder. It never overwrites (`<id>.character (1).json`).
- **Import:** Settings → Character → Import takes a `.json` file up to 64 KB. The `id` inside the file names it. If you already have one with that id, the app asks before replacing it; a built-in id is refused. Importing does not make it the active one.

The routes behind these are in [api.md](api.md#characters).

## Drawing one with the conductor

Ask the [conductor](ui.md#the-conductor) for a character, for example "draw a robot based on goatee". Its instructions are to start from an existing character rather than a blank grid: copy it with `get_character`, give it a new id and name, and change the palette and some pixels. Then it loops:

1. `preview_character` with the unsaved document. The daemon answers with a PNG sprite sheet: one labeled row per state, one column per frame, transparency shown as a gray checkerboard.
2. It looks at the image, fixes what looks wrong and previews again. Validation errors come back in the form above.
3. `save_character` once it looks right. The answer lists the states still missing (`talking` not counted).
4. It asks whether to use it, and calls `set_active_character` only if you say so. The card also has a "Use this" button.

The card of a preview shows the document before it is saved. The tools are described in [api.md](api.md#mcp-server); any MCP client can use them the same way.

The end-to-end test of this loop against the real `claude` is ignored by default and is not part of CI.
