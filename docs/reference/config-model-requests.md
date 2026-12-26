# Configuration: model requests

Request size, timeouts, retries, reasoning effort, compaction, context windows and prices.

## Request settings

`context_byte_budget` is the ceiling on the approximate byte size of the whole
conversation sent to the provider (system prompt, user question, history, and
the tool results the loop appends). When unset and the model's context window
is known — declared in `context_window_tokens` or found in the built-in table —
the budget is derived from it as four bytes per token times 90%, clamped to a
256 KiB floor and a 4 MiB ceiling. An unknown window, or a window whose
derivation lands on the floor, keeps the historical 256 KiB default. An
explicitly set value always wins and is not clamped at the top. When the assembled
conversation grows past it, the loop **trims rather than aborts**: it drops the
oldest complete tool-result group first (the assistant turn that issued the
calls plus its tool messages), keeping the newest context; if only the newest
group remains and it alone is over budget, the largest tool result is truncated
in place with a visible `…[truncated]` marker so the model knows it saw a cut
result. The run never fails for reaching the budget. Raise it on a model with a
large context window to keep more history; a value below 1024 bytes is rejected
as too small to hold a single turn. It has no environment variable or CLI flag
of its own — set it in the `[ai]` table — and follows the usual file-then-defaults
precedence.

```toml
[ai]
context_byte_budget = 524288   # 512 KiB; default is 256 KiB
```

`request_timeout_seconds` is the total deadline for one model request, default
600 s. A stream still flowing at the deadline is cut and the partial reply is
kept; the next request starts a fresh deadline, and consecutive cuts are
counted separately from completed replies. The 600 s default is long enough
for a deep reasoning call while still bounding a stalled stream; raise it for
longer thinking calls.

`stall_timeout_seconds` is the longest a response stream may go without
producing content (text, reasoning or a tool call) before the request is cut as
stalled and the turn retried; keep-alive frames do not count. The default is
120 s and the accepted range is 30 to 600 s — a value outside it is a
configuration error. Raise it for a model that thinks silently for minutes
before it answers. It applies on the next request after `/reload`, and
`saya config doctor` reports the value in effect.

`retry_delays_ms` is the provider retry schedule, in milliseconds and in
order. The default is eight delays — 500, 1000, 2000, 4000, 8000, 16000,
30000, 30000 — so a request that keeps failing is retried eight times with
exponential backoff. Every scheduled wait is jittered uniformly between half
the delay and the delay, so concurrent clients do not retry in lockstep. A
request is retried only on HTTP 429, any 5xx (which includes Anthropic's 529
overloaded response), and a connection reset, abort, broken pipe, or
unexpected EOF. Every other 4xx is the request's own fault — a wrong model,
key, or body — and is returned at once. A request whose stream already
delivered content is never retried: the partial answer stands and the cut is
reported. A `Retry-After` header in integer seconds replaces the scheduled
wait and is clamped to 60 s; a configured delay above 30 s is a configuration
error rather than a longer sleep. The whole
retry budget for one logical request is bounded by its
`request_timeout_seconds` deadline and by the job's remaining wall clock,
whichever is smaller, and stops with the typed deadline failure when either
expires. The list takes at most eight entries, each at most 30,000 ms; an
empty list disables retries. The idle timeout is a separate bound and never
triggers a retry.

```toml
[ai]
retry_delays_ms = [500, 1000, 2000, 4000, 8000, 16000, 30000, 30000]
```

`max_output_tokens` sets the reply budget: the provider is asked to cap its
completion at it, and it doubles as the output reservation subtracted from a
known context window during request preflight. It is unset by default: no limit
is sent unless you configure one, and each provider falls back to its own
default (Anthropic, whose API requires `max_tokens`, uses 32,000). A value of
`0` is rejected as a typed configuration error rather than treated as unset.

`reasoning_effort` asks the model to think harder — or less hard — before it
answers. It is **adaptive by default**: unset (or an explicit `"adaptive"`)
means the loop chooses per request. The first request of a run asks for
`high`, and so does a request whose immediately preceding tool results contain
a failure — a shell `exit_code` other than `0`, a `timed_out` result, a tool
error or refusal, or non-empty post-edit diagnostics. Every other request asks
for `low`, so routine turns stay cheap while the two moments that need
judgement think hard.

Set `low`, `medium`, or `high` to pin every request to that effort instead.
Each provider spells the effort its own way:

| provider | wire |
| --- | --- |
| `openai`, `openai_compatible` | `reasoning_effort: "low" \| "medium" \| "high"` |
| `openrouter.ai` | `reasoning: {effort: "low" \| "medium" \| "high"}` |
| `anthropic` | `high` is adaptive thinking (`thinking: {type: adaptive}` plus `output_config.effort` and the `effort-2025-11-24` beta header); `low`/`medium` are thinking token budgets |
| `gemini` | a `thinkingBudget` of 1,024 / 4,096 / 8,192 tokens |
| `ollama` | its `think` boolean (`low` off, `medium` and `high` on) |

An endpoint that supports no effort field receives none, whatever the policy
chooses. `minimal` and `default` are **not** accepted. `minimal` is the one
spelling outside `{adaptive, low, medium, high}` that the OpenAI wire has, and
some gateways reject it with HTTP 400 — a setting whose value can fail every
request is not a setting worth offering; `default` would be a second name for
adaptive. An unaccepted value is a typed configuration error that names the
accepted ones.

The setting reaches the agent loop's own requests. A call that states an effort
for itself — the post-turn extraction call asks for `minimal` — is never
overridden by it. Whether the model *complied* is only visible in the reported
reasoning tokens (`/usage`), never assumed: saya reports what it asked for.

```toml
[ai]
reasoning_effort = "adaptive"   # adaptive | low | medium | high
```

`compaction` chooses how context compaction behaves once the window fills:
`auto` (the default; summarise on crossing the compact threshold), `manual`
(only an explicit `/compact`), or `off` (no automatic trigger and no context
warning). `SAYA_COMPACTION` overrides it in the environment.

`compaction_trigger_percent` is the share of the known context window, in
percent, at which the agent loop compacts the conversation (default `50`). The
token estimate is compared against that fraction of the window, so a large
window compacts long before the byte budget fills. The window comes from
`context_window_tokens` when it is declared, or from the built-in table when the
model is known; with no known window the byte budget's own trigger still
applies. `context_byte_budget` remains the hard ceiling in every case — this
setting can lower the compaction point but never raise the bytes sent. Values
outside `1..=100` are rejected.

```toml
[ai]
compaction_trigger_percent = 50   # 1..=100; default is 50
```

`app_attribution` controls OpenRouter's app-attribution headers. Every model
request carries `User-Agent: saya-cli/<version>`; when the base URL's host is
`openrouter.ai`, Saya also sends `HTTP-Referer:
https://github.com/databook-studio/saya-cli` and `X-Title: Saya CLI`, so
OpenRouter's Top Apps lists Saya by name. It is on by default; set
`app_attribution = false` (or `SAYA_APP_ATTRIBUTION=false`) to omit the two
OpenRouter headers. They are never sent to any other host.

`api` picks the OpenAI request protocol for `openai` and `openai_compatible`
routes: `chat` (the default) or `responses`. See
[the OpenAI Responses API](../providers.md#the-openai-responses-api).

`context_window_tokens` declares the model's context window in tokens. saya
keeps a small built-in table of published models — GLM, GPT, Claude, Gemini,
and the common Ollama families — and looks a model up by exact name, so
`glm-5.2` and `qwen2.5-coder:14b` resolve to their documented windows without
any configuration. A model the table does not know stays **unknown**: most
saya users run through a gateway serving models the table will never list, and
guessing a window for one would either refuse work that would have succeeded or
promise headroom that does not exist. A known window is enforced at request
preflight: each provider request is measured against the window minus the
output reservation (`max_output_tokens` above) minus 1,024 tokens of slack,
and an oversized request first sheds the oldest history and trims remaining
content before the turn is refused with a typed context-window budget error.
An unknown window keeps the request capped by `context_byte_budget` alone.

For a gateway model the table will never hear of, declare the window yourself —
a declared value wins over the table, because it says something about *your*
endpoint that a published fact for the model name cannot:

```toml
[ai]
model = "my-gateway-model"
context_window_tokens = 1048576
```

A declared value of `0` is rejected as a typo. There is no upper bound.

`accepts_images` states whether the model takes images in a message. The
built-in table records it only for rows whose vendor page says so (`gpt-4o`,
`claude-sonnet-5`, `glm-5`, `llama3.1`, ...); every other model is **unknown**,
and a message that names an image is sent and the provider answers. Set
`accepts_images = true` for a gateway or local model that takes images, or
`false` to refuse them for one that does not; a declared value wins over the
table. A model known not to take images refuses the message in one line, before
anything is sent.

```toml
[ai]
model = "my-local-vlm"
accepts_images = true
```

**The model catalogue.** The built-in table is one catalogue of facts per model
id, matched exactly (never by prefix or case): context window, max output
tokens, image input, tool calls, reasoning-effort control, and the vendor's list
price per million input, output and cached-input tokens, with the date the price
was read from the vendor's own pricing page. A fact the vendor's page does not
state is unknown, never guessed and never zero; today the list prices cover the
GLM, GPT and Claude rows the vendors publish a flat price for. The catalogue is
compiled into the binary: Saya never fetches it, and the default model for each
provider comes from it too.

`/usage` shows a **provider-reported** cost as it is. When the provider reports
none, it shows an **estimate** from the catalogue: `Cost: ~$0.0125 — estimated
(list price, 2026-12-05)`. "Estimated" means token counts times the list price
on that date; it ignores discounts, batch pricing and cache-write charges, so it
is a guide, not a bill. A model with no known price shows no estimate. To price
a gateway model, or to state what you are actually charged, set your own prices
in US dollars per million tokens; each one wins over the list price:

```toml
[ai]
model = "my-gateway-model"
price_input_per_mtok = 1.40
price_output_per_mtok = 4.40
price_cached_input_per_mtok = 0.26   # optional
```

These hold for the model stated beside them. For any other model, use
`[ai.prices."<model>"]` in `spending.toml`; see [Spending limits](config-limits.md#spending-limits),
which count with the same prices. A project file cannot state a price.

An estimate needs both the input and output price; cached tokens need the cached
price. A negative or non-numeric price is rejected; `0` is allowed for a free
local gateway. The label then reads `estimated (configured price)`.

A turn's database work, and the one-shot `ask` surface, resolve four budget
ceilings from `[limits.database]`: `requests` (24), `tool_calls` (64),
`elapsed_seconds` (300), and `known_tokens` (250,000). `[limits.ask]` may state
its own value for any of the four; every key it leaves unset falls back to
`[limits.database]`. These are conservative starting policy values, not
production percentile measurements. The elapsed ceiling is an active-time
wallet rather than a wall-clock total: it starts before connector setup, stops
before post-turn learning, and only active answering segments debit it, so
ancillary work neither consumes the wallet nor is cancelled by it. One wallet
serves every answering invocation for the question — candidates and
clarification replies included. Each accepts a positive integer or the exact
string `"unlimited"`; zero, negative values, other strings, and non-integer TOML
values are errors. Integer literals beyond TOML's signed 64-bit range are
invalid TOML and fail while parsing. `[limits.database]` and `[limits.ask]` are
protected: a repository project config cannot change these trusted budgets
unless `--trust-project-config` is supplied. No environment aliases are defined
for them. Enforcement is live: each answering invocation admits against these
limits, and a crossed ceiling stops the run with a typed budget stop reason
naming the dimension — requests, tool calls, reported tokens, or elapsed time.

The retired `[limits.session]` table still resolves for one release and maps
onto `[limits.database]` — its keys are read, never dropped, because ignoring a
stated ceiling would silently widen a bound — with a diagnostic naming the
rename. `[limits.ask]` keeps its own row above: it always bounded the one-shot
surface.

```toml
[limits.database]
requests = 24
tool_calls = 64
elapsed_seconds = 300
known_tokens = 250000

[limits.ask]
tool_calls = 32   # every unset key falls back to [limits.database]
```

## A cheaper model for side work

`small_model` names a cheaper model on the same provider and endpoint as
`model`. It is used for the requests that summarise or extract rather than
answer: the summary a compaction writes, and the post-turn knowledge extraction.
It is also what a helper type means by `model = "small"` (see
[Helpers and jobs](../capabilities/helpers-and-jobs.md)). The main conversation
turn and SQL generation always use `model`.

```toml
[ai]
model = "my-large-model"
small_model = "my-small-model"
```

Unset, nothing changes: every request goes to `model`, byte for byte as before.
The value is a model name like `model`, bounded the same way and never empty. A
session that switches provider or endpoint stops using it and falls back to the
main model, since the name belongs to the endpoint it was configured for.
`saya config doctor` prints an `ai small_model` line when one is set. The choice
changes only which model answers: never a permission, tool, or limit.
