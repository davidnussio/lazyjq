# lazyjq

[![ci](https://github.com/davidnussio/lazyjq/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/davidnussio/lazyjq/actions/workflows/ci.yml)

> [!NOTE]
> **lazyjq is a fork of [jnv](https://github.com/ynqa/jnv) by
> [ynqa](https://github.com/ynqa).** It keeps jnv's idea, an interactive JSON
> viewer driven by `jq` filters, and rebuilds the interface around panels like
> lazygit. Thanks to ynqa for the original project.

*lazyjq* is a terminal UI to explore JSON with `jq`, laid out like
[lazygit](https://github.com/jesseduffield/lazygit): a query editor, side
panels with suggestions and history, and the result in the main panel, all on
screen at once and driven from the keyboard. Filters are evaluated with
[jaq](https://github.com/01mf02/jaq), so `jq` doesn't need to be installed.

![lazyjq showing the result of a query](assets/screenshots/result.png)

## Why lazyjq

I also maintain [jq Playground](https://github.com/davidnussio/vscode-jq-playground)
([VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=davidnussio.vscode-jq-playground)),
a VS Code extension to write jq filters with live results and autocomplete.
I was looking for a TUI to use jq the same interactive way from the terminal,
without opening an editor: lazyjq is that tool. The jq functions it suggests,
with their documentation, come from the extension's autocomplete.

## A quick tour

The examples below explore a Kubernetes Pod manifest,
[assets/tapes/demo.json](assets/tapes/demo.json). Try them yourself with:

```bash
lazyjq assets/tapes/demo.json
```

### Paths of the input

While you type a path, the Suggestions panel lists the paths of the input that
start with it. <kbd>Tab</kbd> completes, and the Result panel keeps the last
valid result while the query is incomplete.

![Path suggestions for .spec.containers[0].livenessProbe.](assets/screenshots/paths.png)

### Values

After a comparison or a string function, the suggestions are the values
found at that position: here the names of the volumes for
`.spec.volumes[] | select(.name == "`.

![Value suggestions inside select()](assets/screenshots/values.png)

### jq functions and their documentation

When no path matches, the Suggestions panel lists the jq functions that start
with what you are typing, and panel 3 shows the documentation of the selected
one (from the jq manual) in place of the History.

![Function suggestions for "ma" with the documentation of map](assets/screenshots/functions.png)

While you type the arguments of a function, its documentation stays visible:
in `map(select(startswith("--data` it follows the innermost call,
`startswith`, while the Suggestions panel offers the matching values.

![Documentation of startswith while typing its argument](assets/screenshots/function-arguments.png)

The whole flow, from `| ma` to the result:

![Typing a query with the documentation of map, select and startswith](assets/screenshots/functions.gif)

## Features

- **Panels like lazygit**: Query, Suggestions, History and Result, with a
  focused panel, numbered shortcuts (`1`–`4`), a keybinding bar for the focused
  panel and a help popup (`?`).
- **Live suggestions**: the Suggestions panel follows what you type.
  - Paths of the input (`.users[0].name`) matching the query.
  - Values after a comparison or a string function, e.g.
    `.users[] | select(.name == "Al` or `select(.email | endswith("`.
  - jq functions when no path matches, e.g. `.users[] | sel` or after `| `:
    meanwhile panel 3 shows the documentation of the selected function
    (from the jq manual) in place of the History. While typing the arguments
    of a function (`select(.age > `), its documentation stays visible.
  - <kbd>Tab</kbd> completes: a single candidate is inserted directly, otherwise
    the candidates are previewed one by one (<kbd>Esc</kbd> restores the query).
- **Stable result**: while the query is incomplete or invalid, the Result panel
  keeps the last valid result and the error is shown on the Query panel border
  (e.g. `syntax error: missing closing quote`).
- **Result navigation**: fold/unfold nodes, fold/unfold everything,
  drill down into the selected node (the query becomes `… | .path.to.node`)
  and back up again, copy the path or the value of the selected node.
- **History** of the queries you ran, kept across sessions.
- Mouse support: click to focus/select, wheel to scroll.
- Fast on large inputs: the input is converted for jq once, evaluations run on
  a dedicated thread and are cancelled when superseded.
- Input from a file or stdin, one or more JSON values (e.g. [JSON Lines](https://jsonlines.org/)).
- Open another file without leaving the UI (<kbd>Ctrl + O</kbd>): the query is
  applied to it, handy to run the same filter on several files.
- Save the result to a file without leaving the UI (<kbd>Ctrl + S</kbd>).
- Configurable layout, colors and keybindings (TOML).

## Installation

### Homebrew (macOS and Linux)

```bash
brew install davidnussio/tap/lazyjq
```

The formula is published to [davidnussio/homebrew-tap](https://github.com/davidnussio/homebrew-tap)
with every release; update with `brew upgrade lazyjq`.

### Shell installer (macOS and Linux)

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/davidnussio/lazyjq/releases/latest/download/lazyjq-installer.sh | sh
```

The script downloads the prebuilt binary of the latest release for your
platform, checks its SHA-256 and installs it to `~/.cargo/bin` (Rust is not
needed), adding that directory to your `PATH` if it isn't there yet: set
`LAZYJQ_NO_MODIFY_PATH=1` to leave your shell profile untouched. Run the same
command again to update.

On Windows, download the `.zip` from the
[latest release](https://github.com/davidnussio/lazyjq/releases/latest).

### Cargo

```bash
cargo install --git https://github.com/davidnussio/lazyjq
```

### From source

```bash
git clone https://github.com/davidnussio/lazyjq.git
cd lazyjq
cargo build --release
./target/release/lazyjq data.json
```

### Docker

```bash
docker build -t lazyjq .
docker run -it --rm -v $(pwd)/data.json:/data.json lazyjq /data.json
```

## Usage

```bash
cat data.json | lazyjq

# or
lazyjq data.json

# or choose the file in the UI
lazyjq

# start with a filter
lazyjq --default-filter '.users[0]' data.json

# write the current result to stdout on exit (UNIX only)
cat data.json | lazyjq --write-to-stdout | some-command
cat data.json | lazyjq --write-to-stdout > result.json
```

```text
Usage: lazyjq [OPTIONS] [INPUT]

Arguments:
  [INPUT]  Optional path to a JSON file. If "-" is specified, or if not provided and standard input is piped, reads from standard input. Otherwise asks for the file to open

Options:
  -c, --config <CONFIG_FILE>             Path to the configuration file.
      --default-filter <DEFAULT_FILTER>  Default jq filter to apply to the input data
      --write-to-stdout                  Write the current JSON result to stdout when exiting
  -h, --help                             Print help (see more with '--help')
  -V, --version                          Print version
```

## Visual debugger

Press **F5** to trace the current editor text once with
[jqtrace](https://github.com/davidnussio/jqtrace). The view opens at the first
stage that empties the stream, or at the final result. The pipeline shows input
and output counts. The lineage panel follows the selected value through earlier
stages, even when two results are equal.

Try it from the checkout:

```sh
cargo run --locked -- --default-filter '.users[] | select(.active == "true") | .name' examples/users.json
```

Press F5 to see the boolean/string mismatch. Press **f** to apply the suggested
edit to the query and trace again. Move right to Max. The second result comes
from the third user. Press **d** to jump to Lin, who was dropped by the filter.
Press ↑ to see Lin in the previous stage. At wider terminal sizes the list below
the pipeline marks values that disappear at the next stage with ×. Press **u**
to restore the original comparison while the debugger is open.

| Key | Action in the debugger |
| --- | --- |
| Enter | Enter the selected stage marked ↘ |
| Backspace | Return to the parent pipeline and restore its selection |
| ↑ / ↓ or k / j | Follow the parent or the first child of the selected value |
| ← / → or h / l | Browse outputs of this stage |
| f | Apply the displayed suggestion to the editor and trace again |
| u | Undo the most recent fix in this debug session and trace again |
| d | Cycle through dropped inputs in the current pipeline |
| Esc, q or F5 | Close the debugger and keep the current query |

Configure the shortcut under `keybinds.global.debug` and the controls under
`keybinds.debug`. A trace uses one JSON document. For JSON Lines, first wrap
the documents in an array and adapt the filter. Intermediate values are sampled and
previews are shortened.

### Nested pipelines

```sh
cargo run --locked -- --default-filter '.orders | map(select(.status == "paid") | .items[] | select(.qty > 0) | {sku,total:(.price * .qty)})' examples/orders.json
```

Press **F5**, then **Enter** on ↘ map. Press **d** to inspect the cancelled
order B202. Press **→** to select C303, then **↓** three times to follow Pen
to its total of 48. **Backspace** restores the outer array. Applying a fix
or undoing it reopens the edited inner stage.

The debugger expands standalone `map(f)`, `[f]` and `(a | b)` stages up to
eight levels deep. Filters inside arbitrary expressions and unsupported
control flow stay opaque. Inner emissions combine all calls in execution
order. The header tracks the original entry and shows its parent input when
multiple parent inputs contribute. A × count beside a stage shows how many
inputs produced no output there, even when another input emitted several values.
Entering and leaving a stage replays the same trace. All levels share
the trace event and sampling limits.

The live preview still uses jaq 2. The debugger runs jaq 3, so some filters
and numbers may behave differently. The debugger never replaces the normal
result or the output of `--write-to-stdout`. Use trusted, terminating filters.
Closing a running trace dismisses its result. Another trace can start when
the worker finishes. A filter that never emits or finishes requires restarting
lazyjq to debug again.

## Keybindings

Press <kbd>?</kbd> (or <kbd>F1</kbd> while typing) to see all the keybindings.
Single-character bindings such as <kbd>q</kbd> or <kbd>?</kbd> don't apply while
typing in the query editor.

### Global

| Key | Action |
| :- | :- |
| <kbd>q</kbd>, <kbd>Ctrl + C</kbd> | Quit (<kbd>q</kbd> outside the query editor) |
| <kbd>?</kbd>, <kbd>F1</kbd> | Help |
| <kbd>F5</kbd> | Trace the current query |
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> <kbd>4</kbd> | Focus Query / Suggestions / History / Result |
| <kbd>/</kbd>, <kbd>i</kbd> | Focus the query editor |
| <kbd>←</kbd>, <kbd>→</kbd> | Previous / next panel |
| <kbd>Ctrl + Q</kbd> | Copy the query |
| <kbd>Ctrl + Y</kbd> | Copy the result |
| <kbd>Ctrl + S</kbd> | Save the result to a file |
| <kbd>Ctrl + O</kbd> | Open another file, keeping the query |

Opening a file asks for its name, starting in the directory of the current
one. The file replaces the input (stdin included): the query you typed is run
again on it, while the history is kept. Completing the name offers only JSON
files (`.json`, `.jsonl`, `.ndjson`, `.geojson`, see `open.extensions`) and
directories: <kbd>Ctrl + T</kbd> switches to all files and back.

Saving asks for the file name. The first time it proposes
`<input>.result.json` next to the input file (`result.json` when reading stdin),
then the last file used. An existing file is only overwritten after a second
<kbd>Enter</kbd>, and the result is written as with `--write-to-stdout`.

In both prompts <kbd>Tab</kbd> completes the file name: pressed again it goes
through the matches (<kbd>Shift + Tab</kbd> back), <kbd>Enter</kbd> keeps one
and <kbd>Esc</kbd> undoes it.

### [1] Query

| Key | Action |
| :- | :- |
| <kbd>Enter</kbd> | Run now, save to history and focus the result |
| <kbd>Esc</kbd> | Focus the result |
| <kbd>Tab</kbd> | Complete from Suggestions |
| <kbd>↑</kbd>, <kbd>↓</kbd> | Browse the history |
| <kbd>Ctrl + A</kbd>, <kbd>Ctrl + E</kbd> | Beginning / end of the line |
| <kbd>Alt + B</kbd>, <kbd>Alt + F</kbd> | Previous / next word |
| <kbd>Ctrl + W</kbd>, <kbd>Alt + D</kbd> | Delete the previous / next word |
| <kbd>Ctrl + U</kbd> | Clear the query |
| <kbd>Ctrl + K</kbd> | Delete to the end of the line |

### [2] Suggestions and [3] History

| Key | Action |
| :- | :- |
| <kbd>j</kbd>, <kbd>k</kbd>, <kbd>↓</kbd>, <kbd>↑</kbd>, <kbd>Tab</kbd> | Move |
| <kbd>g</kbd>, <kbd>G</kbd> | First / last item |
| <kbd>Enter</kbd> | Put the item in the query (History: and run it) |
| <kbd>Esc</kbd> | Back to the query (Suggestions: undo the completion) |
| <kbd>d</kbd> | Delete the history entry |

While panel 3 shows the documentation of a function, the move keys scroll it.

### [4] Result

| Key | Action |
| :- | :- |
| <kbd>j</kbd>, <kbd>k</kbd>, <kbd>↓</kbd>, <kbd>↑</kbd> | Move |
| <kbd>Ctrl + D</kbd>, <kbd>Ctrl + U</kbd> | Half page down / up |
| <kbd>g</kbd>, <kbd>G</kbd> | Top / bottom |
| <kbd>Enter</kbd>, <kbd>Space</kbd> | Fold / unfold |
| <kbd>l</kbd>, <kbd>h</kbd> | Unfold (or enter) / fold (or go to parent) |
| <kbd>e</kbd>, <kbd>c</kbd> | Unfold / fold everything |
| <kbd>f</kbd> | Narrow the query down to the selected node |
| <kbd>Backspace</kbd>, <kbd>u</kbd> | Back to the result before the last <kbd>f</kbd>, with cursor and folds as you left them |
| <kbd>y</kbd> | Copy menu: path or value of the selected node, result, query; or save the result to a file |
| <kbd>Esc</kbd> | Back to the query |

## Configuration

The configuration file is looked up in this order:

1. The path given with `-c` / `--config`
2. The default location, following the `dirs` crate:
   - **Linux**: `~/.config/lazyjq/config.toml`
   - **macOS**: `~/Library/Application Support/lazyjq/config.toml`
   - **Windows**: `C:\Users\{Username}\AppData\Roaming\lazyjq\config.toml`

If the file does not exist it is created with the defaults on the first run.
Your file is merged on top of the built-in defaults, so it only needs the
settings you want to change, for example:

```toml
[ui]
side_panel_width = 40
border = "Plain"

[theme]
selected_line = "bg=#44475A,attr=bold"

[keybinds.global]
quit = ["q", "Ctrl+D"]
```

See [default.toml](./default.toml) for every setting (layout, colors, JSON
styles, suggestions, history and keybindings) with its documentation. Styles
use the [termcfg notation](https://github.com/ynqa/termcfg/blob/main/Notations.md),
e.g. `"fg=blue,attr=bold"`.

A key you bind yourself wins over the default bindings of other actions. A
configuration file created by lazyjq 0.3.0 or earlier binds
<kbd>Ctrl + O</kbd> to `copy_result`, so <kbd>Ctrl + O</kbd> keeps copying the
result and opening a file has no key: change that line to
`copy_result = ["Ctrl+Y"]` (or delete it) to open files with
<kbd>Ctrl + O</kbd>.

The query history is stored in the data directory
(`~/.local/share/lazyjq/history` on Linux,
`~/Library/Application Support/lazyjq/history` on macOS);
set `history.persist = false` to keep it in memory only.

> [!NOTE]
> lazyjq doesn't read jnv's configuration: the layout and the settings are different.

## Credits

- [jnv](https://github.com/ynqa/jnv) by ynqa, which lazyjq is forked from
- [jq Playground](https://github.com/davidnussio/vscode-jq-playground) for the
  list and the documentation of the jq functions
- [lazygit](https://github.com/jesseduffield/lazygit) for the interface
- [jaq](https://github.com/01mf02/jaq) for the `jq` implementation
- [ratatui](https://ratatui.rs) for the terminal UI
