# Hooks

Hooks run your own commands at points in an agent's life, and can take a call away.

`[hooks]` runs your own commands at six points in an agent's life. Each event
is an array of tables:

```toml
[[hooks.pre_tool_use]]
matcher = "shell"          # a tool name, or "*" for every tool; omit for every tool
command = "./scripts/check-shell.sh"
timeout_ms = 5000          # default 10000

[[hooks.post_tool_use]]
command = ["/usr/local/bin/audit", "--call"]   # argv form: one word per element

[[hooks.permission_request]]
matcher = "shell"
command = "./scripts/check-ask.sh"

[[hooks.session_start]]
command = "cat .saya/session-context.md"

[[hooks.session_end]]
command = "notify-send 'saya session ended'"

[[hooks.stop]]
command = "notify-send 'saya finished'"
```

- **`pre_tool_use`** runs before a tool call. Exit `2` **blocks** the call, and
  the hook's stderr (bounded, redacted) is returned to the model as the refusal
  reason. Exit `0` allows it. Every other exit — any other code, a signal, a
  timeout, a command that could not start — allows the call and prints one
  warning line naming the hook.
- **`post_tool_use`** runs after a call. It observes; it decides nothing.
- **`permission_request`** runs when a call would **ask** you for approval,
  before the prompt is shown. Exit `2` denies the call, and the hook's stderr
  (bounded, redacted) is the reason the model reads. Exit `0` is **not** an
  approval: the normal prompt is still shown and still decides. A call the
  mode would not ask about runs no `permission_request` hook at all, so the
  hook can only narrow an ask, never pre-empt an automatic decision.
- **`session_start`** runs once when an interactive session or a job root
  starts. Its stdout, bounded and redacted like every other hook's, is offered
  to the model as additional context on every turn of that session or job. A
  non-zero exit is a diagnostic and offers no context.
- **`session_end`** runs best-effort when the session or job root ends, on a
  normal end and after a cancel alike. It observes; it decides nothing, and
  each hook is still bounded by its own timeout, so shutdown waits no longer
  than that.
- **`stop`** runs when the agent finishes a turn. It observes.

The hook reads one JSON object on stdin: `hook_event_name`, `tool_name`,
`tool_input` (the call's arguments as a redacted, bounded **string**), and
`tool_succeeded` for `post_tool_use`, plus the caller's ids — `job_id` for a
job's root, `job_id` and `agent_id` for one of that job's helpers,
`run_id` for a `saya run`, or `session_id` for an interactive session.
`session_start` and `session_end` carry `hook_event_name` and the caller's
ids only.

**A hook can only take a call away.** It cannot grant a tool, widen a scope,
change the approval mode, or answer an approval prompt on your behalf: a hook
that exits `0` for a tool the `[tools] allow` list removed, or for a tool the
mode hides, changes nothing — the surface still refuses that call, and
`permission_request` exit `0` changes nothing about the prompt that follows.
`read-only` and `never` keep no host lane, so they run no hook at all.

`pre_tool_use` and `post_tool_use` run on every surface that runs tools: the
interactive session, `saya ask`, a job — its root **and** every helper it
delegates to — and every step of a `saya run`. `permission_request` runs where
a surface can put a call to you: the interactive session and `saya ask`. A
headless job or run asks nobody, so it has no ask to pre-empt.
`session_start` and `session_end` run for an interactive session and a job
root. `stop` runs when any of those loops ends: the interactive session,
`saya ask`, a job's root and each of its helpers, and each step of a `saya run`
(a retried step fires it per attempt, because each attempt is its own loop).

A hook is your own command, so it runs on the host with the same environment
scrubbing a host `shell` call gets, through the same bounded capture and
process-group kill. Bounds: 8 hooks per event, an 8 KiB command, a 10 s default
timeout (60 s ceiling), an 8 KiB stdin payload, a 1 KiB reason returned to the
model, and 1 KiB of `session_start` context offered to the model. A hook that
hangs is killed at its timeout and never wedges the run.

`[hooks]` is protected: an untrusted project config cannot set it, and a
reverted attempt is reported as `hooks`.
