# Keys in the full-screen session

Keys of the full-screen terminal session. Slash commands are in [slash-commands.md](slash-commands.md).

The keymap is one table read by the surface (`crates/saya-cli/src/front/tui/keys.rs`),
and the `?` key sheet draws the presses valid in the state you are in — the
approval answers only while a card asks, the mode cycle only while the line is
yours. `--plain` (or `SAYA_PLAIN=1`) runs the line REPL on a terminal instead,
where editing is the reader's `Up`/`Down` recall and no key below applies. The line REPL has no `@` list: `@path` there is typed by hand, and a mentioned file is attached on send the same way.

**Images.** A message that names a `png`, `jpg`/`jpeg`, `gif` or `webp` file
sends the image itself, not its bytes as text: an `@path` mention, or a path the
terminal inserts when you drop or paste a file (quoted, with backslash-escaped
spaces, or as a `file://` URL; absolute or relative to the workspace). Each
attached image shows as `image attached: name (W×H, size)`. The bounds are the
`read` tool's: at most 4 images per message and 3 MiB each, refused whole when
larger; a private path is refused with the `read` tool's sentence; a relative
path stays inside the workspace. An absolute path outside the workspace is read
only because it is in the text you typed or dropped — a path inside a file, a `!`
command's output or a tool result is never an image. A refused or extra image
stays in the message as text, with one line saying why; a name that does not
exist is plain text. The image rides that message only. A message with no image
sends exactly the request it always did. Where the model is known not to take
images (`[ai] accepts_images`), the message is refused in one line and nothing
is sent; where it is unknown, the provider answers. The line REPL (`--plain`)
reads the same paths typed in the line.

| Key | What it does |
| --- | --- |
| `Enter` | Send the line; with a turn running, queue it behind that turn |
| `Alt+Enter` | Break the line inside the message |
| `Ctrl+T` | While a turn runs, steer it: send the composed text into the running turn. It is delivered at the loop's next safe point — after the current tool results, before the next model request — as a message the model reads, and the transcript marks it `↳ steered`. At most four steers may wait; a command line (`/…`, `!…`) is not steered, and a text over 2048 bytes is refused. If the turn ends before the text is delivered it is sent as the next turn, once, ahead of any queued line. `Enter` still queues the line for the turn after, and `Esc` still stops the turn. The line REPL (`--plain`) has no live steering: a line typed during a turn is queued as before |
| `!` first on the line (spaces before it are fine) | Run the rest as a command yourself — `!git status` — and show its output in the transcript; see [Running a command yourself](../capabilities/files-and-shell.md#running-a-command-yourself-command). `!` alone says how it works; `\!` sends a message that starts with `!` |
| `Backspace` | Delete the last character |
| `↑`, `↓` | Recall the previous or next line from the input history; `↓` past the newest brings the draft back |
| `Ctrl+R` | Search the input history: type to narrow, `Ctrl+R` again steps one match older, `Enter` takes it, `Esc` closes the search |
| `Ctrl+K`, or `/` on an empty line | Open the command palette over the catalogue below: `↑`/`↓` choose, `Enter` runs or fills the selected command, `Esc` closes. A non-empty line keeps its `/` |
| `Ctrl+O` | Show every step of every turn in full — its whole command and the outcome it reported — or fold the transcript back to one line per step. A turn's steps are visible either way: a settled turn no longer hides what it ran |
| `Ctrl+D` | Show the diff of every file the last turn that wrote changed: `↑`/`↓` walk the files, `PgUp`/`PgDn` a screen at a time, `Tab` switches to the whole session (what every recorded edit changed, net per file, as `/diff` prints it) and back, `Esc` closes it. With nothing changed the key does nothing |
| `Tab` | Move the keyboard between the composer and the open approval panel: the panel answers only while it holds it |
| `@` in the composer | Open a list of the connected database's tables (labelled `table`) and the workspace's files (labelled `file`), narrowed as you type: a substring of the relative path, with matches at the start of a path segment first. The list shows at most 200 rows and is walked on first use with the file tools' own search, so ignored files and private ones (`.env*`, keys, private dot-directories) are never listed. When a bound (5000 entries visited, 500 paths held, 200 ms) stops the walk it says `more files; keep typing` and walks again for what you type. The listing is kept for the session and walked again after a turn that changed files. With no workspace the list is the tables alone |
| `Tab`/`Enter`, `↑`/`↓`, `Esc` in the `@` list | Insert `@name` for the row the list points at, choose among the rows, or close the list without taking one. A mentioned file is attached to the message when it is sent, bounded as before; a missing or refused path attaches nothing |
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
| `Ctrl+J` | Open the Running work drawer (jobs and background helpers; `/work` opens it too): `↑`/`↓` choose, `Enter` opens the selected job or prints a finished helper's summary, `a` opens the card for the call it waits on, `x` asks before cancelling a job or stopping a helper (`y`/`n` answers), `Esc` closes |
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
