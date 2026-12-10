# Icon packs

A pack is a folder with data only. Which one is used is said in the configuration: `[icons] pack = "material"`.

- `pack.toml`: `name`, `version`, `license`, `source`, `sections` (which of `files`, `extensions` and `folders` are taken from `names.toml` and `families.toml`; all when absent), and in `[default]` the drawings of a `file`, a `folder` and a `script` (a file that starts with `#!`; that of a `file` when absent) that have none of their own.
- `names.toml`: which names have each drawing, in lower case, as `drawing = ["name", …]`, in the sections `[files]` (whole names), `[extensions]` (without the first dot, `d.ts` too) and `[folders]`. The same under `[light.…]` for those that have another drawing on a light background. The whole name wins, then the longest extension. A folder is also looked for without the `.`, `_` or `-` around its name. The drawing of an open folder has `-open` at the end.
- `families.toml`: the same, written by hand; it wins over `names.toml`.
- `drawings.bin`: the drawings. Numbers are little endian.
- `LICENSE`: that of the drawings.

`drawings.bin` starts with `MVI1` and the number of drawings (u32). Each one is the length of its name (u8), the name, the length of what follows (u32), the number of layers (u8) and its layers, from back to front. A layer is red, green, blue and alpha (u8), red, green and blue on a light background (u8), 1 for the even-odd rule or 0 for the non-zero one (u8), the number of segments (u16) and the segments. A segment is its kind (u8) and its points: 0 moves (1 point), 1 line (1), 2 quadratic curve (2), 3 cubic curve (3), 4 closes (0). A point is x and y (i16), where 16384 is the whole side of the square.

`material-quiet` is `material` with only its extensions: every folder looks the same. It has only its `pack.toml`; the rest is taken from `material`.

`material` is made by `dev/icon-packs/import-material/run`, from a pinned version of Material Icon Theme.
