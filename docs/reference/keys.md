# Keys in the full-screen session

Keys of the full-screen terminal session. Slash commands are in [slash-commands.md](slash-commands.md).

The keymap is one table read by the surface (`crates/saya-cli/src/front/tui/keys.rs`),
and the `?` key sheet draws the presses valid in the state you are in — the
approval answers only while a card asks, the mode cycle only while the line is
yours. `--plain` (or `SAYA_PLAIN=1`) runs the line REPL on a terminal instead,
where editing is the reader's `Up`/`Down` recall and no key below applies.

| Key | What it does |
| --- | --- |
| `Enter` | Send the line; with a turn running, queue it behind that turn |
| `Alt+Enter` | Break the line inside the message |
| `Backspace` | Delete the last character |
| `↑`, `↓` | Recall the previous or next line from the input history; `↓` past the newest brings the draft back |
| `Ctrl+R` | Search the input history: type to narrow, `Ctrl+R` again steps one match older, `Enter` takes it, `Esc` closes the search |
| `Ctrl+K`, or `/` on an empty line | Open the command palette over the catalogue below: `↑`/`↓` choose, `Enter` runs or fills the selected command, `Esc` closes. A non-empty line keeps its `/` |
| `Ctrl+O` | Show every step of every turn in full — its whole command and the outcome it reported — or fold the transcript back to one line per step. A turn's steps are visible either way: a settled turn no longer hides what it ran |
| `Ctrl+D` | Show the diff of every file the last turn that wrote changed: `↑`/`↓` walk the files, `PgUp`/`PgDn` a screen at a time, `Tab` switches to the whole session (what every recorded edit changed, net per file, as `/diff` prints it) and back, `Esc` closes it. With nothing changed the key does nothing |
| `Tab` | Move the keyboard between the composer and the open approval panel: the panel answers only while it holds it |
| `Tab`/`Enter`, `↑`/`↓`, `Esc` in the `@` list | Take the path the `@` list points at into the composer, choose among the listed paths, or close the list without taking one |
| `?` on an empty line | Open the key sheet; `Esc` closes it |
| `Shift+Tab` | Walk the mode cycle: `ask → accept-edits → plan → bypass`, skipping `bypass` when it is withheld. `read-only` and `never` are reachable only by naming them. Refused with a note while an approval card is open |
| `Esc` while a turn runs | Stop that turn: the run stays open, and a helper the turn launched is stopped with it |
| `Esc` twice on an empty line, with no turn running | Put the last message back in the composer, to edit and send again. Sending it replaces that turn: the previous turn's file changes are rewound first (a file another run changed since is skipped and named), and the confirmation line says what was undone |
| `Esc` on an approval card | Deny the call it asks about |
| `y` or `a` | Allow the call the card asks about once |
| `s` | Allow calls like it for this session (only when the card offers a session grant) |
| `n` or `d` | Deny the call |
| `v` | Show the card's whole body, or fold it back |
| `↑`, `↓` on a card, `PgUp`, `PgDn` | Scroll the body the card withholds, a line or a screen at a time |
| `Ctrl+G` | Drop the line held behind the running turn |
| `Ctrl+J` | Open the background jobs drawer: `↑`/`↓` choose, `Enter` opens the selected job, `a` opens the card for the call it waits on, `x` asks before cancelling (`y`/`n` answers), `Esc` closes |
| `Alt+↑`, `Alt+↓` | Move the block cursor to the older or newer transcript entry |
| `Enter` or `→` in cursor mode | Expand the block the cursor holds (`←` folds it) |
| `c` in cursor mode | Copy the focused block's source text |
| `i` in cursor mode | Show the focused block's provenance line, or take it away |
| `Esc` in cursor mode | Leave cursor mode |

`/mode` with no argument opens a picker over the same six values: `↑`/`↓`
choose, `Enter` states the mode, `Esc` cancels without stating anything.
`plan` is the read-only member of the cycle: it advertises the read-shaped
tools plus `submit_plan`, hides the write family, `shell` and the MCP servers,
and puts the plan to the session's own approval. Leaving `plan` closes that
again, so re-entering it asks afresh.
