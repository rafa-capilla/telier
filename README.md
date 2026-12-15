# Telier

Telier is a window for whatever you want to work with. Put it side by side: a terminal, a PDF, anything, and if there's no panel for it, you can make one. It doesn't try to replace the tools you already use: tmux, Zellij, Rex or your editor run in it as they are, next to everything else.

Each panel runs as its own process, and telier lays them out and passes things between them. Panels can be written in any language, and any program can open panes and send them content, with the `telier` command or over [OPCP](https://github.com/open-program-communication-protocol/opcp), an open protocol for sending content and actions between programs.

It's native, written in Rust, with no browser underneath: the web engine only loads when you open a web page. Where someone has already built the best piece for a job, telier offers it instead of building its own, and keeps it swappable.

We follow MIMS: make it modular, stupid. Nothing is written into the host: each panel says what it is and what it accepts, and telier reads it. We'd love more software to come in pieces like this, so everyone can take the ones that are worth it to them.

![A project in telier: files, a terminal, the git history and a README](assets/screenshot.png)

## Built-in panels

| Kind | Shows |
|---|---|
| `terminal` | A shell, or a program with `-e` |
| `text` | Text files, Markdown formatted |
| `files` | A folder tree |
| `diff` | Diffs and patches |
| `git` | Branches, commits and the graph |
| `web` | HTML, PDF and SVG (its engine, CEF, is downloaded the first time, if you agree) |
| `draw` | A board to draw on with the mouse, with zoom and scrolling |

Each kind is a file in `panels/`, which can also declare operations that other programs call on its panes; you can add your own in `~/.config/telier/config.toml`. The panel protocol is not stable yet; the built-in panels in `crates/programs` are the examples.

## Using it

Open telier and what you had open last time is back, including the programs that know how to restart (through the [Program Resume Protocol](https://www.superlogical.com/rex/docs/build/program-resume)), each in its folder.

Drag panes wherever you want them. Workspaces are tabs: you can save them, start them from templates and group them in projects, one per folder.

## Where it's going

Out of the box it will stay simple, for anyone who just wants two or three things side by side; the rest will come as presets you can pick, whoever you are.

- A text editor, with LSP.
- MCP, so agents can arrange panes and use them.
- OPCP actions between panes and programs: a `file:line` in the terminal opens at that line in the editor.
- A better diff: side by side, word by word, with syntax highlighting.
- Keyboard schemes, like vim's, that don't get in the way of the terminal.
- Tabs in more panels, as the terminal and text panels already have.
- A stable, documented panel protocol, for panels made outside telier.

## Building

Telier is young and builds from source only. It is used every day on Linux; on Windows it has been tried in a virtual machine, still without OPCP; on macOS it compiles but has not been run yet, and has no `web` panel.

With [Podman](https://podman.io), on Linux:

```sh
dev/cargo build --release
target/release/telier
```

`dev/cargo` runs cargo in a container. The first time, it downloads and builds the terminal engine, [libghostty-vt](https://github.com/ghostty-org/ghostty), at the release pinned in `dev/libghostty-vt`, with the Zig that release needs. `dev/cargo windows` builds for Windows, and `dev/cargo macos` checks that it compiles for macOS.

Without the container, you need Rust 1.88 or later and libghostty-vt built from that release; `dev/libghostty-vt` builds it and prints its folder:

```sh
GHOSTTY_DIR=$(dev/libghostty-vt) cargo build --release
```

The panels are programs next to `telier` in `target/release`, where it looks for them.

## For developers

```sh
telier                          # what was open last time
telier -n                       # a new window with a terminal
telier open text notes.md --at right
telier open web report.pdf --at float
telier list                     # the panes you have open
telier close results
telier project new ~/code/app   # make a project of a folder
telier --help                   # everything else
```

- Inside a pane, the `telier` command talks to its window on its own; panes are named `project:workspace:pane`.
- Over [OPCP](https://github.com/open-program-communication-protocol/opcp), telier is `io.github.rafa-capilla.telier`: each named pane can receive content, and programs can call `open`, `list_panes`, `read_pane` and `insert_text`, and the operations of the kinds of pane: on a `draw` pane, `draw_strokes`, `draw_undo`, `draw_redo` and `draw_clear`.
- Each panel is a program of its own: it draws into a shared buffer and talks to the window in JSON-RPC over a local socket. A panel can be written in any language, and one that crashes leaves the rest alone.

## License

[Apache 2.0](LICENSE).
