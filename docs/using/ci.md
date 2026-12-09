# Run Saya in CI

`saya -p` is a one-shot headless job, so it fits a CI step: it reads the
checkout, answers, writes one JSON result, and exits with a code you can act on.
The defaults are the safe ones: read-only consent, no write scope, nothing
posted anywhere. Flags are in [headless and scripted use](../reference/cli-headless.md).

## GitHub Actions

The repository ships a composite action. It installs the released binary with
`scripts/install.sh` (which checks the archive against the release's
`SHA256SUMS` before unpacking), runs `saya -p`, and sets two outputs: `result`
(path to the JSON result file) and `exit-code`.

```yaml
name: Saya review
on:
  pull_request:

permissions:
  contents: read

jobs:
  review:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - id: saya
        uses: databook-studio/saya-cli@v0.5.7
        env:
          SAYA_API_KEY: ${{ secrets.SAYA_API_KEY }}
        with:
          prompt: >-
            Review the changes between origin/${{ github.base_ref }} and HEAD.
            List correctness risks, most serious first. Do not modify files.
      - run: jq -r .result "${{ steps.saya.outputs.result }}"
```

Inputs:

| input | default | meaning |
| --- | --- | --- |
| `prompt` | required | the task |
| `version` | the action's own `vX.Y.Z` tag, else the latest release | release to install |
| `json-schema` | none | `--json-schema` file or inline JSON |
| `permission-mode` | `read-only` | `--mode`; see [approvals and modes](approvals-and-modes.md) |
| `args` | none | extra flags, split on whitespace |
| `api-key-env` | `SAYA_API_KEY` | name of the variable that holds the key |
| `binary-path` | none | use this binary instead of installing a release |

The provider and model come from the repository's Saya configuration; its
`api_key` is a secret reference such as `{ env = "SAYA_API_KEY" }`
([providers](../providers.md)). The action never receives the key as an input:
set it with `env:` on the step, and it is read by Saya alone. The action does
not print it. Pin the action to a tag, and for the strictest setups to a commit.

### Optional: post the answer as a comment

Posting is a separate step with its own, narrowly scoped token. Keep the Saya
step on a read-only token and give only the posting job `pull-requests: write`:

```yaml
  comment:
    needs: review
    runs-on: ubuntu-latest
    permissions:
      pull-requests: write
    steps:
      - env:
          GH_TOKEN: ${{ github.token }}
        run: gh pr comment "${{ github.event.pull_request.number }}" --repo "${{ github.repository }}" --body-file review.md
```

Hand the text over as an artifact or a job output; the job that holds the model
key should not also hold write access.

### Safety defaults

- Use `pull_request`, with `permissions: contents: read`. A pull request from a
  fork gets no secrets there, so the key is simply absent and the job fails
  rather than leaking.
- Do not use `pull_request_target` to run Saya on fork code with secrets: it
  runs in the base repository's context, and the checked-out files, including
  repository configuration and `AGENTS.md`, are then untrusted input to an
  agent holding your key.
- Keep `permission-mode` at `read-only`. `accept-edits` and `bypass` need a
  reason and a throwaway checkout.
- Bound the job with `args: --max-turns 20 --max-budget-usd 1` and the
  workflow's `timeout-minutes`.

## Other CI systems

```sh
curl -fsSL https://raw.githubusercontent.com/databook-studio/saya-cli/v0.5.7/scripts/install.sh \
  | sh -s -- --version 0.5.7 --dir "$HOME/.local/bin"
export PATH="$HOME/.local/bin:$PATH"

# SAYA_API_KEY comes from the CI system's secret store.
saya -p "Review the diff against origin/main. Do not modify files." \
  --mode read-only --format json > saya-result.json
code=$?
```

Pin the install script to the same tag as the version it installs. A SHA-256
mismatch stops the install with nothing written.

## Exit codes to act on

| code | meaning | usual action |
| --- | --- | --- |
| `0` | the job completed | read `result` |
| `2` | usage or configuration error (bad flag, refused mode, config failed to load) | fix the workflow |
| `5` | the job did not complete (failed, cancelled, turn or budget limit) | fail the step; the result has the subtype |
| `7` | `--json-schema` mismatch after the one repair turn | fail, or retry once; the errors are in the result |

With `--json-schema`, a successful result carries the value in `structured`:

```sh
jq -e '.structured.blocking == false' saya-result.json
```
