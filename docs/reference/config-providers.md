# Configuration: providers and endpoints

The `[ai]` table's provider selection, local models, named endpoints, and where API keys live. See also [providers](../providers.md).

## Keys in the OS keyring

`api_key = { keyring = "NAME" }` reads the key from the operating system's
credential store instead of an environment variable or a file. The service name
is fixed (`saya`); the account is `NAME`.

| Platform | Store |
| --- | --- |
| macOS | Keychain |
| Windows | Credential Manager |
| Linux | kernel keyutils (works on a headless host, no desktop service needed) |

The Linux kernel keyring lives in memory, so an entry does not survive a
reboot; store it again with `saya config key set`. Where no store is available
the reference fails with an error that suggests `{ env = "NAME" }` or
`{ file = "PATH" }`; Saya never falls back to either on its own.

Store or remove a key only when you ask to:

```bash
saya config key set openai      # reads the key from stdin, hidden on a terminal
saya config key delete openai
printf '%s' "$KEY" | saya config key set openai   # scripted
```

`saya setup` offers the same choice at the API key question: answer `keyring`
and it reads the key without echo, stores it after you confirm the write, and
saves only `api_key = { keyring = "NAME" }` in `config.toml`. The key is never
written to a file, printed, or logged. `saya config doctor --task ai` reports a
keyring reference as found, missing, or store unavailable, without showing the
value.

## The `[ai]` table: choosing a provider

The `[ai]` table tunes the provider request the agent loop assembles.

### Naming a provider

`[ai] provider` (and `provider` in an `[[ai.endpoints]]` entry, `--provider`,
and `SAYA_PROVIDER`) takes either a wire protocol — `ollama`,
`openai_compatible`, `openai`, `anthropic`, `gemini` — or the name of a hosted
provider. A provider name picks the protocol, base URL, API-key variable, and
default model for you:

```toml
[ai]
provider = "groq"   # reads GROQ_API_KEY, sends to Groq's OpenAI-compatible endpoint
```

| `provider` | name | protocol | base URL | key variable | default model |
| --- | --- | --- | --- | --- | --- |
| `openai` | OpenAI | `openai` | `https://api.openai.com/v1` | `OPENAI_API_KEY` | `gpt-4o-mini` |
| `anthropic` | Anthropic | `anthropic` | `https://api.anthropic.com/v1` | `ANTHROPIC_API_KEY` | `claude-sonnet-4-5` |
| `gemini` | Gemini | `gemini` | `https://generativelanguage.googleapis.com/v1beta` | `GEMINI_API_KEY` | `gemini-2.5-flash` |
| `openrouter` | OpenRouter | `openai_compatible` | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` | `openai/gpt-4o-mini` |
| `deepseek` | DeepSeek | `openai_compatible` | `https://api.deepseek.com/v1` | `DEEPSEEK_API_KEY` | `deepseek-chat` |
| `groq` | Groq | `openai_compatible` | `https://api.groq.com/openai/v1` | `GROQ_API_KEY` | `llama-3.3-70b-versatile` |
| `mistral` | Mistral | `openai_compatible` | `https://api.mistral.ai/v1` | `MISTRAL_API_KEY` | `mistral-large-latest` |
| `xai` | xAI | `openai_compatible` | `https://api.x.ai/v1` | `XAI_API_KEY` | `grok-4` |
| `together` | Together | `openai_compatible` | `https://api.together.xyz/v1` | `TOGETHER_API_KEY` | `meta-llama/Llama-3.3-70B-Instruct-Turbo` |
| `fireworks` | Fireworks | `openai_compatible` | `https://api.fireworks.ai/inference/v1` | `FIREWORKS_API_KEY` | `accounts/fireworks/models/llama-v3p3-70b-instruct` |
| `cerebras` | Cerebras | `openai_compatible` | `https://api.cerebras.ai/v1` | `CEREBRAS_API_KEY` | `llama-3.3-70b` |
| `zai` | Z.ai | `openai_compatible` | `https://api.z.ai/api/paas/v4` | `ZAI_API_KEY` | `glm-4.6` |
| `moonshot` | Moonshot | `openai_compatible` | `https://api.moonshot.ai/v1` | `MOONSHOT_API_KEY` | `kimi-k2-0905-preview` |
| `huggingface` | Hugging Face | `openai_compatible` | `https://router.huggingface.co/v1` | `HF_TOKEN` | `meta-llama/Llama-3.3-70B-Instruct` |
| `azure` | Azure OpenAI | `openai_compatible` | your resource root (see [Azure OpenAI](#cloud-routes-azure-openai)) | `AZURE_OPENAI_API_KEY` | `gpt-4o-mini` (your deployment name) |

A value you state wins: `base_url`, `model`, and `api_key` override the
provider's. Only the unset ones are filled in, and the key is the environment
reference `{ env = "<key variable>" }` — never a value. An endpoint that names
a provider takes that provider's values, not `[ai]`'s. `openai`, `anthropic`,
and `gemini` are protocol names first: they resolve exactly as they always did,
with no key or model filled in. An unknown name is refused with this list of
accepted names. `saya config doctor` shows both the provider name and its
protocol, and `saya setup` offers every provider in its provider question.
A `SAYA_API_KEY` in the environment outranks the provider's key variable;
`saya config doctor` warns when both are set, and `unset SAYA_API_KEY` lets the
provider's variable apply.

### Local models

Saya can look for model runtimes already running on your machine, but only
when you ask. It never looks at start-up or in a headless (`-p`) run. Two
commands ask:

- `saya setup` ends its provider menu with "use a local model" (after `skip`, so
  every other number is unchanged). Choosing it looks, then lists what it
  found; picking one writes the same `[ai]` block you would get by typing the
  provider, model and base URL.
- `saya config doctor --task ai --discover-local` (also `--task coding`) adds
  the runtimes found and their models to the report.

The search is loopback only (`127.0.0.1`) and ignores any proxy setting in
the environment, so a probe never leaves the machine. It sends one probe per runtime on its default
port, and each runtime is recognised by an answer only it gives, so another
service on the same port is not mistaken for it:

| Runtime | Port | Recognised by | Config it writes |
| --- | --- | --- | --- |
| Ollama | 11434 | its tag list | `provider = "ollama"`, `base_url = "http://127.0.0.1:11434"` |
| LM Studio | 1234 | its `/api/v0/models` | `provider = "openai_compatible"`, `base_url = "http://127.0.0.1:1234/v1"` |
| llama.cpp server | 8080 | its `/props` | `provider = "openai_compatible"`, `base_url = "http://127.0.0.1:8080/v1"` |
| vLLM | 8000 | the `vllm` owner on `/v1/models` | `provider = "openai_compatible"`, `base_url = "http://127.0.0.1:8000/v1"` |

The search is bounded: 300 ms to connect and 1.5 s per request, four probes at
once, a 2 MiB cap on each answer, and at most 200 models per runtime. A runtime
on another port or host is configured by hand with `base_url`.

Ollama reports whether each model can call tools. A model that cannot gets a
one-line warning, because the agent needs tool calls; where a runtime does not
say, Saya shows "tool calls not confirmed" and claims nothing.

Database values reach a provider only when `allow_data_sharing = true` or the
endpoint is Ollama on loopback. A loopback port can also be a gateway or a
tunnel to a hosted service, so the other three runtimes do not count as local:
setup and the doctor say plainly that values are not sent to them unless you
set `allow_data_sharing = true`, and that is your call. The `/model` and
`/provider` pickers do not search for local runtimes.

The same rule covers every endpoint a session can reach, and everything that
came from the database: rows a turn read, saved database knowledge it was
given, and earlier answers and summaries built on either. With data sharing off
and a local main model, a `fallback`, `escalate`, `review`, `side` or helper
endpoint that is not local is left unused from the moment the conversation holds
such data, and the turn says so, for example `the fallback model X was not used:
data sharing is off and it is not local`. It then behaves as if that endpoint
were not configured: side and helper requests go to the main model. A
conversation with no database data uses the endpoint as usual. The local model
keeps its own earlier turns. Cloud main models are offered no SQL rows and are
not replayed turns that read data.

### Cloud routes: Azure OpenAI

A model hosted in your own Azure OpenAI resource is addressed by *deployment*,
not by model, and signs requests with an `api-key` header instead of a bearer
token. `provider = "azure"` selects that route; the resource root and the
deployment are yours to state, so the preset leaves `base_url` empty and
`saya config doctor` names what is still missing.

```toml
[ai]
provider = "azure"
base_url = "https://my-resource.openai.azure.com"   # the resource root
model = "my-deployment"                             # the deployment name
api_key = { env = "AZURE_OPENAI_API_KEY" }          # the default; a reference, never a value

[ai.cloud]
api_version = "2024-10-21"                          # optional
```

With `api_version` the request goes to
`{base_url}/openai/deployments/{model}/chat/completions?api-version={api_version}`;
without it, to the versionless `{base_url}/openai/v1/chat/completions`, where
`model` is still the deployment name. Saya sends the key in `api-key` and no
`Authorization` header. A rejected key (HTTP 401) is reported once and not
resent.

The Responses API is available here too: add `api = "responses"` under `[ai]`.
The same URL style and the same credential (`api-key` or an Entra bearer token)
apply, with `responses` in place of `chat/completions`: the versionless
`{base_url}/openai/v1/responses`, or with `api_version`
`{base_url}/openai/deployments/{model}/responses?api-version={api_version}`.
`saya config doctor` names the API in use (`ai api: ...`).

`[ai.cloud]` holds the settings a cloud route needs beyond a URL and a key. It
is the user's file only: like `base_url` and `api_key`, a project
`.saya/config.toml` cannot state or change it without `--trust-project-config`.
Every value is bounded (2,048 characters), a plain value is a letter, digit or
one of `. _ : -`, and every credential in it is a reference
(`{ env = ... }`, `{ file = ... }` or `{ keyring = ... }`), never a literal.

| key | meaning |
| --- | --- |
| `api_version` | the Azure `api-version` query value; unset selects the versionless surface |
| `auth` | on Azure `key` (the default) or `entra`; on [Bedrock](#cloud-routes-amazon-bedrock) `aws` (the default) or `key`; on Vertex AI `adc` (the default). A mode another cloud owns is refused by name |
| `credentials` | with `entra`: a reference to a ready access token |
| `tenant_id`, `client_id`, `client_secret` | with `entra`: the client-credentials sign-in; the secret is a reference |
| `authority_host` | the token authority; `https`, or `http` only to a loopback address; the public Entra authority when unset (on Vertex AI: the host of the `/token` endpoint, `https://oauth2.googleapis.com` when unset) |
| `scope` | the token scope; `https://cognitiveservices.azure.com/.default` when unset, stated for clouds whose host differs |
| `project`, `location` | Vertex AI: the Google Cloud project and the location (`us-central1`, `europe-west4`, `global`, ...) |
| `region`, `profile` | Bedrock: the AWS region and the shared-credentials profile |

#### Signing in with Microsoft Entra ID

`auth = "entra"` sends `Authorization: Bearer <token>` instead of an API key,
and needs no `api_key`. Give it one of two sources, in this order:

- a ready access token, as a reference in `credentials`: for example the output
  of `az account get-access-token --resource https://cognitiveservices.azure.com`
  written to a file or an environment variable. Saya sends it as it is; it
  cannot renew a token it did not request, so when the token expires the next
  request fails with HTTP 401 and you supply a fresh one.
- a client-credentials sign-in: `tenant_id`, `client_id` and `client_secret`
  (a reference). Saya requests a token from
  `{authority_host}/{tenant_id}/oauth2/v2.0/token`, keeps it in memory until a
  minute before it expires, and requests a new one when it does. A request the
  API rejects with HTTP 401 refreshes the token once and is sent once more; a
  second rejection is reported.

```toml
[ai]
provider = "azure"
base_url = "https://my-resource.openai.azure.com"
model = "my-deployment"

[ai.cloud]
auth = "entra"
tenant_id = "00000000-0000-0000-0000-000000000000"
client_id = "11111111-1111-1111-1111-111111111111"
client_secret = { env = "AZURE_CLIENT_SECRET" }
```

The token request has a 15-second deadline, refuses redirects (the secret is
never replayed to another host), reads at most 64 KiB of reply, and accepts a
token lifetime of at most 24 hours. A failed sign-in names what to check
(`tenant_id`, `client_id`, the client secret) and never the value. Managed
identity is not supported.

`saya config doctor` shows where each credential comes from, by reference
label (`env:NAME`, `keyring:NAME`; a file path is never printed), and which
setting is missing. It reads no credential file and makes no network call.
`saya setup azure` (or choosing `azure` in the `/provider` picker of the
terminal interface) asks for the deployment, the endpoint or resource name, the
API version, and key or Entra ID sign-in, then writes the `[ai]` and
`[ai.cloud]` tables above. A credential is asked for as an environment-variable
name (a key may instead go to the OS keyring), never as a value.

### Cloud routes: Amazon Bedrock

`provider = "bedrock"` talks to Amazon Bedrock through its Converse API. It is
a wire protocol of its own, not a preset, so there is no base URL to state: the
request goes to the regional runtime host,
`https://bedrock-runtime.<region>.amazonaws.com`, and `model` is the Bedrock
model id or an inference-profile id (or ARN).

```toml
[ai]
provider = "bedrock"
model = "amazon.nova-lite-v1:0"      # the default; Claude ids work too

[ai.cloud]
region = "us-east-1"                 # or AWS_REGION / AWS_DEFAULT_REGION
profile = "work"                     # optional: a profile in ~/.aws/credentials
```

**Region.** `[ai.cloud] region`, else `AWS_REGION`, else `AWS_DEFAULT_REGION`.
Saya never guesses one: a request to the wrong region is a different bill and a
different data residency. A region is lowercase letters, digits and hyphens.

**Credentials.** Read only when Bedrock is the chosen provider, in this order:

1. a Bedrock API key, as a reference in `[ai] api_key` (for example
   `api_key = { env = "AWS_BEARER_TOKEN_BEDROCK" }`); the key is sent as a
   bearer token and nothing is signed. `AWS_BEARER_TOKEN_BEDROCK` is also read
   from the environment when no reference is stated;
2. `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY` (and `AWS_SESSION_TOKEN` for
   temporary keys) from the environment;
3. the static keys of a profile in the shared credentials file
   (`~/.aws/credentials`, or `AWS_SHARED_CREDENTIALS_FILE`): `[ai.cloud] profile`,
   else `AWS_PROFILE`, else `default`. Only that profile's three key entries are
   read, the file is read at most 64 KiB, and it is read by Saya itself, never by
   a tool the model can call;
4. the container credentials endpoint, when `AWS_CONTAINER_CREDENTIALS_RELATIVE_URI`
   (read from `http://169.254.170.2`) or `AWS_CONTAINER_CREDENTIALS_FULL_URI` is
   set. A full URI must be `https`, or `http` to loopback or a container host
   (`169.254.170.2`, `169.254.170.23`, `fd00:ec2::23`); anything else is refused
   by name. `AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE` (read again on every
   fetch) or `AWS_CONTAINER_AUTHORIZATION_TOKEN` is sent as the `Authorization`
   header;
5. EC2 instance metadata, IMDSv2 only: a session token is requested first and
   every read carries it. A refused token request is an error; Saya never
   falls back to IMDSv1. `AWS_EC2_METADATA_DISABLED=true` skips this step and
   `AWS_EC2_METADATA_SERVICE_ENDPOINT` replaces the address.

Steps 4 and 5 run only when Bedrock is chosen and only when the first request
needs a credential. Each call has short timeouts (instance metadata about one
second), no retry, no redirect, no proxy and a 64 KiB response cap. The
credentials are cached in memory until five minutes before their `Expiration`
and fetched again after. `saya config doctor` names the source (`container
endpoint` or `instance metadata`, "not contacted") and never a value. Without
any of these, set `AWS_EC2_METADATA_DISABLED=true` to get the plain "no AWS
credentials" error.

With keys, each request is signed with AWS Signature Version 4 when it is sent,
so a retry carries a fresh signature. Single sign-on, assume-role,
`credential_process` and web identity are not read; export
short-lived keys instead, for example with
`aws configure export-credentials --format env`. `[ai.cloud] auth` accepts `aws`
(the default: a stated `api_key` reference first, then the chain) or `key` (the
`api_key` reference is required); the other values belong to other clouds and
are refused by name.

**Models.** Anthropic Claude and Amazon Nova are the verified families. Other
Bedrock models that take the Converse API are best effort: a model that does not
support something Saya sends (tools, images, a tool result with an image) is
refused by Bedrock, and Saya reports that as a request failure without echoing
the response. For Claude ids (including regional and global inference profiles
such as `us.anthropic.…`), a stated reasoning effort becomes an extended-thinking
token budget, and the system prompt and the tool list carry cache points so a
long session is not billed twice for the same prefix.

**Limits.** A response frame is at most 1 MiB with at most 32 headers; one
response reads at most 16 MiB from the wire and keeps at most 2 MiB of content;
every frame carries two CRC32 checks, and a mismatch ends the stream. A throttled
(HTTP 429) or unavailable (5xx) request is retried on the same backoff schedule
as every other provider (`retry_delays_ms`); a request still throttled after the
schedule is reported as a transient failure the agent loop retries once more on
its own schedule.

`saya config doctor` names the region and where it came from, the credential
source (`env:NAME` for a reference, the variables or the profile and file for
the chain), and what is missing. It never prints a key, a secret or a token.
`saya setup bedrock` (or choosing `bedrock` in the `/provider` picker) asks for
the model id, the region, and the AWS credential chain (with an optional
profile) or a Bedrock API key variable, then writes `[ai]` and `[ai.cloud]`.
When a credential is missing, the line Saya shows names what to set (for
example `AWS_PROFILE`, the key pair, or `AWS_BEARER_TOKEN_BEDROCK`), never a
value. `[ai.cloud]` is the user's file only, like `base_url`.

### Cloud routes: Google Vertex AI

`provider = "vertex"` reaches Gemini models through Vertex AI in your own Google
Cloud project. The request is addressed by project, location and model, and is
authenticated with an OAuth2 access token (`Authorization: Bearer`), not an API
key. The preset has no base URL: the host follows from the location
(`{location}-aiplatform.googleapis.com`, or `aiplatform.googleapis.com` for
`global`). A stated `base_url` replaces only that host.

```toml
[ai]
provider = "vertex"
model = "gemini-2.5-flash"

[ai.cloud]
project = "my-project"
location = "us-central1"      # required; "global" is allowed
```

The request goes to
`https://{location}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}/publishers/google/models/{model}:generateContent`
with the same body the Gemini API route sends. Model availability differs by
location, so state both the model and a location that serves it.

#### Claude on Vertex AI

A model id that starts with `claude-` selects Anthropic's models on the same
route, with the same `[ai.cloud]` settings and the same credentials:

```toml
[ai]
provider = "vertex"
model = "claude-sonnet-4@20250514"

[ai.cloud]
project = "my-project"
location = "us-east5"
```

The request goes to
`.../publishers/anthropic/models/{model}:streamRawPredict` and carries
`"anthropic_version": "vertex-2023-10-16"` in the body instead of a `model`
field; the reply is the same event stream Anthropic's API sends. Claude models
are available in fewer locations than Gemini, and a feature Anthropic ships
first may reach Vertex AI later: if a request is refused, check the model id
and the location against the Vertex AI model garden.

The access token comes from the first of these that is set:

1. A ready token: a reference in `[ai.cloud] credentials`, or the conventional
   `GOOGLE_OAUTH_ACCESS_TOKEN` variable (for example the output of
   `gcloud auth print-access-token`). Saya sends it as it is and cannot renew a
   token it did not request: when it expires the next request fails with HTTP
   401 and you supply a fresh one. A stale value in the variable is used before
   the credentials file, so unset it when you want the file.
2. Application Default Credentials: the file
   `GOOGLE_APPLICATION_CREDENTIALS` names, else `application_default_credentials.json`
   in the gcloud configuration directory (`CLOUDSDK_CONFIG`, or
   `~/.config/gcloud`, or `%APPDATA%\gcloud` on Windows). Run
   `gcloud auth application-default login` to write it. Saya reads the file
   only when `vertex` is the chosen provider, at most 64 KiB of it, and
   exchanges its refresh token for an access token at
   `https://oauth2.googleapis.com/token`. The token is kept in memory until a
   minute before it expires, and a request the API rejects with HTTP 401
   refreshes it once and is sent once more; a second rejection is reported. The
   file's own `token_uri` is not followed for a refresh token.

   A service-account key file (`"type": "service_account"`, named by
   `GOOGLE_APPLICATION_CREDENTIALS`) is also accepted. Saya signs an RS256
   assertion with the key's PKCS#8 private key (scope
   `https://www.googleapis.com/auth/cloud-platform`, valid for an hour) and
   exchanges it at the key's `token_uri`, which must be `https` (or `http` to a
   loopback address, for a local test server). The token is kept until five
   minutes before it expires and renewed one request at a time. The key's
   `quota_project_id` is sent as `x-goog-user-project`, as for the user file.

The token request has a 15-second deadline, refuses redirects (a refresh token
or signed assertion is never replayed to another host), reads at most 64 KiB of
reply, and accepts a token lifetime of at most 24 hours. A refused exchange
names the fix and never a value: no key, assertion or token is printed or put
in an error.

`saya config doctor` names the missing settings, shows where a ready token
comes from by reference label, and names the credentials file path it would
read; it opens no file and makes no network call. `saya setup vertex` (or
choosing `vertex` in the `/provider` picker) asks for the model, project,
location, and Application Default Credentials or the variable holding a ready
token, then writes `[ai]` and `[ai.cloud]`.

### Choosing a provider from the environment

With no provider stated in any layer — no `[ai] provider`, no `--provider`, no
`SAYA_PROVIDER` — and exactly one known provider key in the environment, Saya
uses the provider that key belongs to and its default model:

| key | provider | default model | endpoint |
| --- | --- | --- | --- |
| `OPENAI_API_KEY` | `openai` | `gpt-4o-mini` | OpenAI's default |
| `ANTHROPIC_API_KEY` | `anthropic` | `claude-sonnet-4-5` | Anthropic's default |
| `GEMINI_API_KEY` | `gemini` | `gemini-2.5-flash` | Gemini's default |
| `OPENROUTER_API_KEY` | `openai_compatible` | `openai/gpt-4o-mini` | `https://openrouter.ai/api/v1` |
| `DEEPSEEK_API_KEY` | `openai_compatible` | `deepseek-chat` | `https://api.deepseek.com/v1` |

Saya prints one line naming the provider, the model, and how to change them.
The key becomes the `ai.api_key` environment reference and is never written to
a file or printed. Data sharing stays at its default, off. A model, base URL,
or key a layer already stated is kept; only unset fields are filled from the
key's row. Two or more known keys are never guessed between: an interactive
terminal is asked to choose, and a non-interactive run refuses with a message
naming every key and the `--provider`/`SAYA_PROVIDER` ways to choose. Any
provider a layer states always wins over the environment.

## Named endpoints: `[[ai.endpoints]]`

The `[[ai.endpoints]]` array declares named endpoints. Per-step role binding
(`saya run --allow endpoint:<role>=<endpoint>`) is refused: a job calls the one
configured endpoint. Each entry is a delta
over the plain `[ai]` block: a field the entry declares wins, an unset field
inherits `[ai]`'s resolved value, and `name` never inherits. The resolved pool
is keyed by name and always contains `orchestrator` — the plain `[ai]` block
when no entry carries that name — so a config without the section changes
nothing.

```toml
[ai]
model = "qwen2.5-coder:14b"
api_key = { env = "SAYA_API_KEY" }

[[ai.endpoints]]
name = "planner"
base_url = "https://gateway.internal/v1"
api_key = { env = "SAYA_PLANNER_KEY" }
```

`name` is required and must have the run-scoped name shape: non-empty, at most
128 characters, no whitespace or control characters. Two entries with the same
name in one file are a typed error, not last-wins; more than sixteen entries are
rejected; an unknown key inside an entry is a parse error naming the key.
Across layers, an entry whose name a trusted layer already declared overlays
that endpoint field-wise — an absent field leaves the lower layer's value.
Declaring an entry named `orchestrator` replaces the fallback. Endpoints have
no environment variable or CLI flag of their own.

`api_key` is a secret and must be a reference — `{ env = "SAYA_VAR" }` or
`{ file = "..." }` — never an inline value. An inline string fails to parse
with a diagnostic that names the endpoint (`ai.endpoints["planner"].api_key`),
not just the section.

The project layer's `.saya/config.toml` is a security boundary here, and so is
a file supplied with `--config`, which occupies the same untrusted slot.
Without `--trust-project-config` (or `SAYA_TRUST_PROJECT_CONFIG`) the project
layer cannot add an endpoint name the trusted layers never declared — the
*name set* is protected, because an endpoint they never declared is still an
attacker-chosen destination — and it cannot change an existing endpoint's
`base_url` or `api_key`, the two fields that decide where a request goes and
which credential authenticates it. Reverted attempts are reported naming the
endpoint (`ai.endpoints["planner"].base_url`); every command prints a one-line
warning and `config doctor` lists which settings were ignored. An endpoint's
`provider` and `model` are ordinary settings, like `[ai] model`: they name
which model answers, not where the request goes.

### `description`

An entry may carry `description`, one line of plain text (at most 200
characters, no line breaks or control characters) saying what the profile is
for. It is shown beside the name in an editor's model-profile list and in
`saya config doctor`; it changes nothing about a request. Never put a secret in
it.

## Models per phase: `[ai.roles]`

`[ai.roles]` names which declared endpoint (a *model profile*) serves each
phase of a session. Each value is the `name` of a `[[ai.endpoints]]` entry, or
`orchestrator` for the plain `[ai]` block. All three keys are optional.

```toml
[ai.roles]
plan  = "planner"   # while the session is in plan mode
build = "builder"   # outside plan mode (the session's main model)
side  = "fast"      # summaries, compaction and other side requests
```

- A session opens on `build` (else `[ai]`). Entering plan mode moves it to
  `plan`; approving the plan, or leaving plan mode, moves it back to `build`.
  The switch is said in the transcript (and to an editor as a
  `session_info_update`). A role with no key keeps today's behaviour for its
  phase.
- If a role's endpoint cannot serve (its key is missing, say), the session stays
  on the model it has and says why in one line; nothing is sent to it.
- `side` serves side requests on its own endpoint, over any provider with its
  own key, and wins over `[ai] small_model`. Unset, side requests use
  `small_model`, else the main model. The memory-learning pass after a turn
  runs on it too. A helper type that says `model = "small"` follows it when its
  endpoint rides the job's own provider, address and key (a helper runs on the
  job's route); a side endpoint on another route leaves `small` on
  `small_model`.
- `/reload` re-applies the roles: a phase that was following its role moves to
  the role the edited file names and the reload report says so; a phase you moved
  by hand stays where you put it.
- Roles may cross providers, unlike a helper's `[agents.*] model`.
- A model or provider you choose in a phase (`/model`, `/provider`, or an
  editor's phase choice) is that phase's choice for the session only, kept
  until the session ends and never written to a file.
- An unknown role key, or a role naming a profile no layer declared, is a
  configuration error naming it. `saya config doctor` prints an `ai role <phase>`
  line for each role, with the reason when its endpoint cannot serve.

A project's `.saya/config.toml` may set a role, but only to a name the trusted
layers declared: it cannot add an endpoint, so it can say "plan with
`planner`" and never add a destination or a key. Selecting a profile only
chooses among destinations you already approved.

### Review, fallback and escalation

```toml
[ai.roles]
review   = "reviewer"          # serves /review (else the build model)
fallback = ["backup", "local"] # tried in order, at most 4
escalate = "strong"            # takes over a stuck task
[ai.review]
auto = "off"                   # "off" | "after_changes"
[ai.escalation]
when = "ask"                   # "off" | "ask" | "auto"; "ask" when escalate is set
```

- `/review` runs read-only on `review` (a model-less slash command; no tool is added). With `auto = "after_changes"` one review follows a build turn
  that changed files; its text lands in the chat and the build model does not act on it unless you ask.
- `fallback` is used only after a request's own retries are spent on a rate limit, overloaded or failing
  server, or lost connection. A key, model or request error is shown, never routed around. The switch
  lasts for the rest of that turn and is said; the next turn starts on the phase's own model.
- `escalate` moves a stuck turn (no progress, or the same step failing three times) to that profile:
  with `ask` you are asked first, with `auto` it moves. Once per turn. Over the editor protocol `_saya/session/escalate` moves now.
- With data sharing off, an endpoint that is not local is not used once the conversation holds database
  data; see [data sharing](#local-models).
- A project config may name only profiles the trusted layers declared; `auto` and `when` choose when,
  never where. `saya config doctor` lists each role and skips an endpoint that cannot serve.
