# Editors

`saya acp` lets an editor use Saya as its agent. The editor starts the command, speaks the
[Agent Client Protocol](https://agentclientprotocol.com) (version 1) to it over standard input and
output, and shows what Saya says and does. It is the same agent as the terminal one: the same run,
the same tools, the same approvals and the same read-only database layer.

```bash
saya acp
```

Point the editor's agent setting at that command. The process reads one JSON-RPC message per line
on stdin and writes only protocol messages to stdout; diagnostics go to stderr, and it exits when
stdin closes. It never asks anything on the terminal: an ambiguous provider key, for instance,
is an error the editor shows, and `saya config doctor` says what is configured.

## What it does

- **Sessions.** `session/new` opens a session over an absolute folder, with the same workspace
  rules as the terminal (a home directory or filesystem root gets no workspace). Sessions are
  recorded like terminal sessions, so `session/load` takes one back, replaying its turns, and
  `saya --resume <id>` can open it too. A loaded session continues in a new run seeded with the
  recorded conversation. Up to four sessions are open per process.
- **Listing and closing.** `session/list` returns the sessions recorded for a folder (the one the
  editor names, otherwise the folder `saya acp` was started in), newest first, at most 50, each
  with its id, folder, a title (its first question) and the time of its last activity. They are the
  records `saya --resume` lists; one pending deletion is not offered, and loading one claims it
  through the same lock every surface uses. `session/close` cancels any turn in flight, releases
  the session's lock and drops its state; the id then answers as not found, and a closed session
  can be loaded again.
- **Model and mode as options.** A session offers two options, `mode` and `model`, which an editor
  can show as pickers and change with `session/set_config_option`. The mode has the three modes
  below and the same rules. The model is chosen from the catalogue for the session's provider (the
  list a bare `/model` prints); a name outside it is refused, and the next request uses the new
  model. Any other option is refused by name.
- **Plan and usage.** When the model writes its task list, the editor receives it as a plan. After
  each answering request the editor receives the tokens it reported against the model's context
  window, when that window is known.
- **Prompts.** Text, links to files in the folder, the editor's own unsaved buffers (embedded text
  resources) and images. A linked file is read like an `@path` mention: bounded, and a private
  path (an `.env`, a key) is refused. An embedded buffer is carried as text under the same bounds.
  Images are accepted when the model accepts images, at most four, 3 MiB each; one over the bound
  refuses the whole prompt. Audio is refused. A slash line that names one of your
  [own commands](../reference/slash-commands.md) expands to that command's prompt; the commands are
  also listed to the editor.
- **Streaming and tool calls.** The answer streams as it arrives. Each tool call is reported with a
  kind (read, search, edit, delete, execute, fetch or other), a one-line title, the file it names,
  and for an edit the diff. Output is redacted and bounded, and a denied or failed call is reported
  as failed.
- **Approvals.** A call that needs approval is put to the editor as a permission request with *Allow
  once*, *Reject* and, when the call has a session grant, *Allow for this session*. A saved
  project rule is never offered. Anything that is not a clear yes (a cancel, an error, a closed
  connection) is a no. Your `--deny` rules and the read-only SQL layer decide before any question
  is asked, so a denied command never reaches the editor.
- **Modes.** `ask`, `accept-edits` and `read-only`. `bypass` is never offered and cannot be
  selected over the protocol. A switch never widens a session that is already narrower.
- **Cancel.** `session/cancel` stops the turn in flight, ends any permission request it was
  waiting on, and the prompt answers `cancelled`.

## What it leaves to Saya

File reads and writes are not delegated to the editor: Saya writes through its guarded file tools,
which keep the read witness, the rewind record and the commit journal. The editor shows the diff
and reloads the file. Terminal delegation is not used either.

Servers an editor lists in `session/new` (`mcpServers`) are ignored: they are commands supplied by
another program. Saya's own `[mcp_servers]` configuration applies as usual.

## Limits

Lines up to 1 MiB, prompts up to 256 KiB, 256 queued outgoing messages, 50 listed sessions.

## Slash commands

A line that starts with `/` and names one of your [own commands](../reference/slash-commands.md)
expands to that command's prompt. Otherwise it is a built-in, and the ones that need no terminal
run in the editor, answering as a message and ending the prompt without a request to the model:

| Command | What it does |
| --- | --- |
| `/help` | The command list, and which run here |
| `/model [name]` | List the catalogue, or switch to a model in it |
| `/compact` | Summarise older turns now (`--new-session` is refused: the session id stays) |
| `/clear` | Forget the conversation |
| `/mode [mode]` | Show the mode, or switch among `ask`, `accept-edits`, `read-only` |
| `/usage` | The session's token and cost figures |
| `/tasks`, `/skills`, `/connections` | The task list, the loaded skills, the configured connections |
| `/init`, `/review` | Run as an ordinary turn (`/review` read-only) |

They are listed to the editor with your own commands. Every other built-in, a command that does
not exist, and any built-in while a prompt is running is refused with a message that says so; none
is sent to the model as text. Switching the model or the mode here is the same operation as the
option, so the same rules apply.
