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

Lines up to 1 MiB, prompts up to 256 KiB, 256 queued outgoing messages. The built-in slash commands
(`/clear`, `/compact` and the rest) are not run over the protocol; only your own command files
expand.
