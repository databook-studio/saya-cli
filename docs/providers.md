# Providers

Saya talks to a model through one of six wire protocols — `ollama`, `openai_compatible`, `openai`, `anthropic`, `gemini` and `bedrock` ([Amazon Bedrock](reference/config-providers.md#cloud-routes-amazon-bedrock)) — or through a **hosted provider name** that fills in the protocol, base URL, key variable and default model for you (for example `openrouter`, `deepseek`, `groq`, `mistral`, `xai`, `together`, `fireworks`, `cerebras`, `zai`, `moonshot` and `huggingface`), or through a cloud route: `azure` ([Azure OpenAI](reference/config-providers.md#cloud-routes-azure-openai)) or `vertex` ([Google Vertex AI](reference/config-providers.md#cloud-routes-google-vertex-ai)). The full table of presets is in [providers and endpoints](reference/config-providers.md#the-ai-table-choosing-a-provider).

Pick one with `saya setup` (`saya setup azure`, `bedrock` or `vertex` goes straight to that cloud route's questions), with `provider = "<name>"` under `[ai]`, with `--provider`, or with `SAYA_PROVIDER`; `/provider` and `/model` change them inside a session. With no provider stated and exactly one known API key in the environment, Saya uses that key's provider.

- **Local models.** `saya setup` can look for Ollama, LM Studio, llama.cpp and vLLM on your machine, only when you ask. See [Local models](reference/config-providers.md#local-models).
- **API keys.** Keep a key in an environment variable, a file reference or the OS keyring, never as a literal value in TOML. See [Keys in the OS keyring](reference/config-providers.md#keys-in-the-os-keyring).
- **Model settings.** Timeouts, retries, reasoning effort, compaction and context windows are in [model requests](reference/config-model-requests.md).

## The four basic interfaces

| Provider | Runtime | Configuration |
| --- | --- | --- |
| Ollama | local HTTP service | `provider = "ollama"`, `model`, optional `base_url` |
| OpenAI-compatible | cloud or self-hosted HTTP chat-completions | `provider = "openai_compatible"`, `model`, `base_url`, `api_key` SecretRef |
| Anthropic | cloud HTTP API | `provider = "anthropic"`, `model`, `api_key` SecretRef, optional `base_url` |
| Gemini | cloud HTTP API (`x-goog-api-key`) | `provider = "gemini"`, `model`, `api_key` SecretRef, optional `base_url` |

The legacy `openai` provider name is also accepted for the OpenAI-compatible
path. API keys belong in an environment or file SecretRef, never as a literal
TOML value:

```toml
[ai]
provider = "openai_compatible"
model = "your-model"
base_url = "https://api.example.test/v1"
api_key = { env = "SAYA_API_KEY" }
```

```bash
SAYA_API_KEY=replace-me saya --non-interactive ask "summarize the schema"
```

Ollama is treated as local for this alpha. OpenAI-compatible, Anthropic, and
Gemini requests are treated as cloud; with data sharing disabled, schema metadata
may be available but SQL tools and rows are blocked. Provider failures return exit
code 5.

**Images in a message.** A message that names an image file sends the image on
all four interfaces, in each provider's own shape for a user turn: Anthropic
`image` content blocks with a base64 source, OpenAI-compatible `image_url` parts
holding a data URL, Gemini `inline_data` parts, and Ollama's `images` field. An
interface that could not carry one refuses the turn before any request, in one
line naming the provider. Whether a *model* takes images is the model
catalogue's `accepts_images` (stated only where the vendor's page says so) or
your `[ai] accepts_images`; see [model requests](reference/config-model-requests.md). A tool result's
image (from `read`) still rides the result where the interface allows it.

Each agent tool carries typed capability flags (`ToolEffect { database_data,
external_side_effect, requires_approval }`). Data sharing being disabled for a
cloud provider filters out every tool with `database_data` (the bounded-SQL
tools), while `requires_approval` tools (the bounded-SQL family) are
gated by the approval policy before they run.

A turn that read database rows or was given saved database knowledge is kept
as data-derived, and its answer is not sent to an endpoint that may not receive
query data: not on a later turn, a resume, a compaction summary or a title.
Fallback, escalation, review, side and helper endpoints follow the same rule
while the turn is still running; see
[data sharing](reference/config-providers.md#local-models).

## The OpenAI Responses API

OpenAI-family routes (`openai`, `openai_compatible` and the presets built on
them) speak the chat-completions API by default. Set `api = "responses"` under
`[ai]` (or on a `[[ai.endpoints]]` entry) to use the Responses API
(`POST /v1/responses`) instead:

```toml
[ai]
provider = "openai"
model = "your-model"
api = "responses"
```

- **Chat stays the default.** Unset, every route keeps chat completions, with
  one exception: a model that has no chat-completions endpoint (the `codex-`,
  `gpt-5-codex`, `o1-pro` and `o3-pro` families) on the native OpenAI route goes
  over Responses without being told to. Gateways and OpenRouter never switch on
  their own, because many do not implement the endpoint; state `api` there.
- **Stateless.** Each request carries its whole input with `store: false` and no
  `previous_response_id`, so nothing about your database context is kept
  server-side. Reasoning models return their reasoning encrypted; Saya sends it
  back on the next request when it fits the replay bound (32 KiB with the
  reasoning summary). An item over the bound is left out rather than the bound
  raised: the request stays valid and costs only some quality and cache hits.
- **Same limits.** Streamed bytes, event counts, the request deadline and the
  stall window apply as for every other provider.
- **Azure OpenAI.** `provider = "azure"` with `api = "responses"` uses the same
  Responses provider and the route's URL style and credential: the `api-key`
  header or an Entra bearer token, to
  `{base_url}/openai/v1/responses` (or the deployments form with an
  `api_version`). `saya config doctor` shows `ai api:` for an Azure route
  whichever API it uses.
- **Other protocols.** `api` on `anthropic`, `gemini` or `ollama` is a
  configuration error. `saya config doctor` names the Responses API when it is
  in use.

## AWS credentials for Bedrock

After the environment keys and the shared credentials file, a Bedrock request
can take credentials from the container endpoint
(`AWS_CONTAINER_CREDENTIALS_RELATIVE_URI` or `_FULL_URI`, with
`AWS_CONTAINER_AUTHORIZATION_TOKEN[_FILE]`) and then from EC2 instance metadata
(IMDSv2 only, never IMDSv1; `AWS_EC2_METADATA_DISABLED=true` turns it off).
These run only when Bedrock is the chosen provider, are bounded (about one
second for instance metadata, no retry, 64 KiB response cap), and are cached
until five minutes before expiry. Details are in
[Amazon Bedrock](reference/config-providers.md#cloud-routes-amazon-bedrock).

## Explicitly unavailable

- Fully offline agent use is not available: the CLI still requires a configured
  provider endpoint for agent responses, even when the database is local.
- API-key storage, provider-specific tool protocols, and model downloads are
  outside this CLI; configure those through the provider runtime.

Provider output is streamed as stable text, JSON, or NDJSON events. A partially
consumed HTTP response is not retried because replaying it cannot be proved
action-free. A response that never arrived is: a connection reset or lost
before any response, an establishment deadline, or a gateway 429/5xx that
outlived the provider's own schedule is retried on the configured backoff,
because nothing was delivered and the attempt reports no usage.

A reply cut at the output cap is typed, not silent: every provider maps its own
limit signal (`max_tokens`, `length`, `MAX_TOKENS`) to
`ProviderError::OutputTruncated` carrying the partial output. The turn ends
there rather than retrying, and any usage the provider reported ahead of the
cut is still charged. Each truncation is counted and surfaces in the
`--verbose` metrics section.

A stream that ends before its terminator is split by what it delivered. A
stream that delivered **nothing** is a `ProviderError::StreamEnded`: the client
cannot tell what the provider did, so the attempt is retried on the configured
backoff, exactly as before. A stream that had already delivered content bytes —
text, reasoning, or admitted tool-call arguments — is a **stream cut**
(`ProviderError::StreamCut`): a gateway response time limit cuts the identical
request at the same point, so the byte-identical request is never re-sent.
Within the continuation allowance the run instead spends one bounded
continuation whose closed user-role note names the window the provider allowed;
the incomplete output is discarded, so reasoning never re-enters request
history and a partial tool call never executes. The note does not order one
tool call or smaller steps. A cut reports no usage (those rows show
`usage: null`). `estimated_tokens` is `ceil(visible_bytes / 3.5)` from text
and admitted tool-call arguments only — reasoning is discarded, so it is not
a measured output window even though it proves the stream flowed. Elapsed
seconds come from the stream's own clock. If the allowance is spent the cut
settles the run as `ProviderStreamEnded`, the same class and operator
guidance a terminator-less stream with no content gets.

A time-cut does not change the output ceiling. The configured
`ai.max_output_tokens` is what later requests ask for. A ~300 s gateway cut
is a clock, including one that leaked a scrap of visible text; that scrap is
not an output window, and the loop does not fit a later request to 85% of it
or to a 1,024 floor. The first request is still fitted to 16,384 when the
operator configured more than that. Output-token truncation
(`ProviderError::OutputTruncated`) is a different failure and does not take
this path.

The cut is never silent. Each admitted continuation emits a
`stream_cut_recovered` event (and a matching `--verbose`/NDJSON line, and the
child's own progress channel) carrying three closed fields: `elapsed_secs`,
`estimated_tokens`, and `ceiling_after`. `ceiling_after` is the configured
ceiling the run continues under. `estimated_tokens` tells the operator what
visible text arrived; it does not size the next request.
