# ACP transcripts

Recorded conversations between a host and `saya acp`, for a host's own CI to
replay against a pinned `saya` binary. Each file is one scenario; the Rust tests
in `crates/saya-cli/src/front/acp/` (`core_transcript_tests.rs`,
`transcript_tests.rs`, `db/transcript_tests.rs`) run the scenario again and
require these exact frames, so a file cannot drift from the engine.
`SAYA_RECORD_ACP=1 cargo test` rewrites them after a reviewed protocol change.

## Files

| File | Scenario |
| --- | --- |
| `c1_initialize_and_new` | `initialize` (agent capabilities), `session/new`, the available-commands update |
| `c2_prompt_streaming` | a prompt answered in three streamed text chunks, a `usage_update`, `end_turn` |
| `c3_tool_call_permission_allow` | a file write put to the host as `session/request_permission`, allowed once, completed |
| `c4_tool_call_permission_reject` | the same write, rejected: the call ends `failed` |
| `c5_cancel` | a turn in flight cancelled with `session/cancel`: `stopReason` `cancelled` |
| `c6_config_options` | `session/set_config_option` for `mode` and `model`, and a refused unknown option |
| `c7_list_load_close` | `session/list`, `session/close`, then `session/load` of the closed id replays it |
| `c8_plan` | the model writes its task list: a `plan` update |
| `e1` to `e4` | the Saya extensions (`_meta.saya`): host connections, context attach, SQL events, insert text |
| `d1_ask_user`, `d1_plan_approval`, `d1_effort`, `d1_fork`, `d1_rewind`, `d1_memory` | the round-3 extensions: ask the user, plan mode and its approval, the effort option, fork, rewind (dry run and real), memory items and forget |
| `d1_reminder` | the reminder tool: list, set, a refusal and cancel, with the app answering |
| `d2_grants`, `d2_mcp`, `d2_jobs`, `d2_child` | the engine-state extensions: permission rules listed and removed, MCP server status and the per-session switch, a background job listed, read and stopped, a helper announced as a child session and loaded read-only |
| `e5_session_details` | the session title update, `turnUsage` on the prompt result, `_saya/sessionDetails` |

The `d1_*` files keep the round-3 capabilities and message ids (`_meta.saya.messageId`); the others
leave them out. Session ids a transcript names besides the first (`<fork>`) and preference ids
(`<pref-1>`) are placeholders too.
| `r5_setup`, `r5_setup_probe`, `r5_hooks` | the round-5 extensions: first-run setup (status, providers, plan, apply, a refused plan, and a consented probe) and the hooks in `sessionDetails`. They pin the `setup` and `hooks` capabilities; every other transcript leaves them out. `<root>` stands for the throwaway directory holding the config home, and the providers' models and default models are `<elided>` (they follow the catalogue) |

## Format

A JSON array in the order the frames crossed the wire. Each entry is
`{"dir": "client" | "agent", "frame": <the JSON-RPC message>}`: `client` is what
the host sent, `agent` what `saya acp` wrote. Frames are the protocol's own
JSON (ACP version 1, one message per line on the wire); object keys are sorted,
so compare parsed JSON, never text.

## Placeholders

| Placeholder | Stands for |
| --- | --- |
| `<session>` | the `sessionId` `session/new` returned: it is random per run |
| `<folder>` | the absolute folder the host passed as `cwd` |
| `<version>` | the `saya` version (`agentInfo.version`) |
| `<time>` | a timestamp (`updatedAt` in `session/list`) |
| `<child>` | the id of a child session (`d2_child`): a helper's session, random per run |
| `<elided>` | a value the transcript does not pin (below) |

To replay: send your own absolute folder wherever `<folder>` stands in a client frame. Where a client
frame holds `<session>`, send the id from the agent's `session/new` answer. When
matching agent frames, take `<session>`, `<folder>` and `<version>` as the
value you used or were given, accept any value for `<time>` and `<elided>`, and
require every other value to be equal. Call ids (`call-1`) and server request
ids (`srv-1`) are deterministic, but a host should treat them as opaque and
echo them.

## What is elided or normalised

- `configOptions` in answers and `config_option_update`: wholesale `<elided>`
  in `c1` to `c5`, `c7` and `c8`. In `c6` the `mode` option is kept in full and
  the `model` option is kept except its list of `options`, which follows the
  provider's model catalogue; its `currentValue` is the change under test. A
  scripted provider names the starting model `surface-model`.
- `availableCommands` in `available_commands_update`: `<elided>` (the built-in
  commands and the user's own commands vary by build and machine). The update
  itself always follows the `session/new` answer, once.
- `usage_update` is dropped from every transcript but `c2`, where the scripted
  provider reports fixed figures (`used` 10 of a `size` of 128000).
- `agentCapabilities._meta.saya`: `hostConnections` and `sqlEvents`, which only
  a build with the `databases` feature offers, are removed from `c1` to `c8`,
  `e2` and `e4`, so the same file holds for a build without it. `e1` and `e3`
  are recorded by that build only.
- In `d2_mcp`, a failed server's `error` is `<elided>` (the operating system's own words). In
  `d2_jobs`, a job's `startedAt` is `<time>`; the output is pinned in full.
- A tool call's `toolCallId` is the scripted provider's (`call-1`); the file the
  write touches is `out.txt` under `<folder>`.

## Replaying a transcript

1. Start `saya acp` (the pinned binary) with a throwaway folder and a provider
   that gives the answers the scenario assumes (a recorded run used a scripted
   provider: the same text, tool call, task list or held turn). The agent's
   words and tool calls come from the model, so a transcript tests a host's
   handling of the frames, not the model.
2. Walk the entries in order. For a `client` entry, write the frame (with the
   placeholders replaced) as one line on stdin. For an `agent` entry, read the
   next line from stdout and match it as above.
3. Notifications and server requests (`session/update`, `session/request_permission`)
   have no `id` of the host's; a response has the id of the request it answers.
   A request the agent makes (`srv-1`) is answered by the next `client` entry,
   as `c3` and `c4` show: answer it when you reach it, before the agent goes on.
4. In `c5`, send `session/cancel` while the prompt is held, then expect the
   prompt's answer, `stopReason` `cancelled`. In `c7`, the replayed turns of
   `session/load` arrive as `user_message_chunk` and `agent_message_chunk`
   updates before its answer.
5. The agent's frames after the last entry are not recorded; close stdin to end
   the process.

The `d2_*` files also pin the round-3 engine-state capabilities (`childSessions`, `jobs`, `grants`,
`mcp`) and `sessionDetails.mcpServers`; every other transcript leaves them out.

The title update, `turnUsage` and the `sessionDetails` capability are left out of every
transcript except `c1` (the capability) and `e5` (all three), so the others stay about their own
scenario. A host's replay should expect them in a real session.
| `r6_setup_models`, `r6_setup_local`, `r6_setup_check` | the round-6 setup methods against a fake loopback endpoint: the live model list and its catalogue fallback, the local runtimes (only the fake's own entry is kept), and the candidate check with each outcome. Ports and moments are `<port>` and `<time>`; a catalogue list is `<elided>` |
| `r8_team_background`, `r8_team_profile`, `r8_team_writer_refused` | the round-8 team surface: a background worker announced, ending between turns and carried into the next prompt; a worker on a second profile with a skill; a writing worker refused outside Git. They pin the `team` capability |
| `r8_team_messages`, `r8_team_control`, `r8_team_list`, `r8_team_review_apply` | the round-8 team over the protocol (`team` version 2): the lead, two workers and the person messaging each other, a send to a finished worker refused; pause, resume and cancel; the list while workers run and after; a writer's changes reviewed, an apply declined, then allowed. They keep the live `session_info_update` team facts; a worker's elapsed time and a message's moment are fixed to `0` and `<at>` |
