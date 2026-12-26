# Releasing SAYA CLI

SAYA CLI is distributed through several channels, all fed by one tag-triggered
pipeline:

- **GitHub Releases** — prebuilt archives for Linux x86_64, Linux arm64
  (glibc), Linux x86_64 and arm64 (static musl), macOS arm64, macOS
  x86_64, and Windows x86_64, each with a SHA-256 sidecar plus a `SHA256SUMS`
  manifest.
  Every platform also gets a no-database `saya-engine-<version>-<target>` archive
  (`--no-default-features`), checksummed the same way.
- **crates.io** — `cargo install saya-cli` (from source) and
  `cargo binstall saya-cli` (prebuilt binary).
- **Homebrew** — `brew install databook-studio/tap/saya` (tap:
  [databook-studio/homebrew-tap](https://github.com/databook-studio/homebrew-tap)).

## Versioning

- [Semantic Versioning](https://semver.org). While `0.x`, minor bumps may
  contain breaking CLI/config changes; patch bumps are fixes only.
- All workspace crates share one version and are published together. The release
  workflow reads the version from `crates/saya-cli/Cargo.toml`.

## What a tag triggers

Pushing a `vX.Y.Z` tag runs `.github/workflows/release-candidate.yml`, whose jobs
run in order:

1. **build** — a matrix over Linux x86_64 / Linux arm64 / Linux musl x86_64 / Linux musl arm64 / macOS-arm64 / macOS-x86_64 / Windows builds
   `saya` in release mode (Linux arm64 builds natively on `ubuntu-24.04-arm`;
   macOS x86_64 is cross-compiled on the Apple Silicon
   runner — GitHub's Intel runners are scarce; the musl builds use the
   `musl-tools` C toolchain on the matching Linux runner and are run inside an
   Alpine container by `scripts/smoke-musl-alpine.sh`), smoke-tests the native binaries,
   and packages an archive + `.sha256`. Tests and Clippy are **not** re-run here;
   the branch ruleset already gates `main` on the full suite.
2. **checksums** — verifies every sidecar and aggregates one `SHA256SUMS`.
3. **guard-tag** — refuses a pushed tag that disagrees with the manifest
   version, naming both, and runs on every trigger so no side-effecting job can
   skip it.
4. **publish** — creates the GitHub Release and attaches the archives.
5. **publish-crates** — publishes the workspace to crates.io in dependency order
   via `scripts/publish-crates.sh` (idempotent: skips already-published versions).
6. **bump-homebrew** — regenerates the tap formula from the published
   `SHA256SUMS` via `scripts/update-homebrew-formula.sh` and pushes it to the tap.
7. **verify-tap** — after the bump, checks that the public tap's formula serves
   the tagged version via `scripts/check-homebrew-tap.sh`. The check needs no
   token — the tap is public, and a check gated on `HOMEBREW_TAP_TOKEN` could
   never detect that token being broken, which is the failure it guards against.
   A stale tap fails the release with a message naming both versions; a network
   failure during the check also fails, but reports "could not run" rather than
   staleness.

Before an archive is checksummed, the build scans the executable and the
generated archive. The archive allowlist is exactly one top-level release
directory containing one executable (`saya` or `saya.exe`), `README.md`,
`LICENSE`, and `SECURITY.md`. Before each crates.io publish, including
`DRY_RUN=1`, the publisher runs `cargo package --locked` with local workspace
patches, then scans that generated `.crate` payload. Crates may contain only
Cargo package metadata at the root (`Cargo.toml`, its original form, lock/VCS
metadata, and `build.rs`), `README.md`, license/copyright files, and regular
payloads below Cargo's `src`, `tests`, `examples`, `benches`, or
`proptest-regressions` directories. A crate must have a regular `Cargo.toml`,
license metadata, and at least one regular source file below `src/`.

Both scanners require canonical relative paths and reject traversal, links,
special archive entries, encrypted ZIP members, colon/NTFS alternate-stream
names, and entries outside their allowlists. They reject session/config and
credential-like filename classes (including `.env*`, credentials/secrets/auth
JSON, TOML, YAML, and common key/certificate files) while allowing ordinary
public Rust modules such as `session.rs` and `secret.rs`. The synthetic
`SAYA_ARTIFACT_FORBIDDEN_SENTINEL` marker is rejected wherever it appears.
Executable bytes are also checked for known local home/workspace path forms.
These checks do not identify arbitrary credentials or secrets embedded in
otherwise legitimate public source or data. This is content checking; checksums
identify bytes, while signing and build provenance remain separate. The
Windows native C++ build has no documented source-path remapping equivalent in
the locked `cc` toolchain, so its artifact scan remains a CI check rather than
a locally proven remapping guarantee.

The scanner bounds work as well as accepted content: each archive input is at
most 1 GiB; ZIP central-directory metadata is at most 16 MiB and its declared
entry count is checked before `ZipInfo` objects are built; there are at most
20,000 archive entries, each at most 256 MiB, with at most 512 MiB of declared
and observed file payload. TAR parsing accepts at most 20,000 physical headers,
limits each GNU/PAX metadata body to 1 MiB and all such bodies to 16 MiB, and
limits decompressed TAR reads to 512 MiB + 16 MiB + 20,000 KiB + 1 KiB. The
binary scanner reads in 64 KiB chunks and rejects binaries over 256 MiB.

The artifact scanners require maintained CPython 3.12 or newer, including the
private `tarfile.TarInfo` hooks `_fromtarfile`, `_proc_pax`, `_proc_gnulong`,
`_proc_sparse`, `_proc_gnusparse_00`, `_proc_gnusparse_01`, and
`_proc_gnusparse_10`. Older patch releases that lack any required hook are
unsupported; the scanner rejects them before TAR parsing. The release workflow uses
moving GitHub-hosted runner labels rather than pinning Python; current runner
image documentation lists Python 3.12 on Ubuntu and Windows and Python 3.14 on
macOS. TAR streaming uses CPython `tarfile`'s private `TarInfo` hooks
confirmed in maintained CPython 3.12 source and locally with Python 3.14.6.
Recheck those hooks when upgrading runner images or the supported Python floor.

Jobs 5 and 6 no-op unless their secrets are configured, so a release never fails
because a channel is not set up. Job 7 honors that contract: with
`HOMEBREW_TAP_TOKEN` unset it downgrades a stale tap to a `::warning`; with the
token configured, a stale tap — including a bump that failed on a rejected token
— fails the release, because `brew install` would otherwise silently serve the
previous version.

## Required secrets

| Secret | Used by | What it is |
|---|---|---|
| `CARGO_REGISTRY_TOKEN` | publish-crates | A crates.io API token with publish scope. |
| `HOMEBREW_TAP_TOKEN` | bump-homebrew | A fine-grained PAT with *Contents: read and write* scoped to `databook-studio/homebrew-tap` only. |

Add both under **Settings → Secrets and variables → Actions**. `GITHUB_TOKEN`
cannot push to the separate tap repo, which is why bump-homebrew needs its own
PAT.

## Cutting a release

1. Ensure `main` is green. The branch ruleset requires it: `fmt`, Clippy
   `-D warnings`, and tests on Linux/macOS/Windows, plus the `Rust MSRV` check.
2. Date the `CHANGELOG.md` section heading: change `## X.Y.Z — unreleased` to
   `## X.Y.Z — YYYY-MM-DD`. The unreleased section is keyed by its version;
   there is no separate `## Unreleased` heading.
3. Bump the version to `X.Y.Z` in every crate's `Cargo.toml` **and** in the
   internal path-dependency version requirements (the libraries are published
   crates: `saya-store = { path = "...", version = "X.Y.Z" }`). Run
   `cargo check --workspace` to refresh `Cargo.lock`.
4. Open a PR with the version bump + changelog and merge it once green.
   **Squash-merge** anything whose branch history carries internal-only paths —
   CI's `No internal-only paths` job checks the net diff on a PR, which is what
   a squash contributes, not what the intermediate commits held. See
   [Internal-only paths](#internal-only-paths-must-not-reach-a-public-ref).
5. Tag the merged commit and push:
   ```bash
   git tag vX.Y.Z origin/main
   git push origin vX.Y.Z
   ```
   The pipeline then builds, publishes the GitHub Release, publishes to crates.io,
   and bumps the Homebrew formula.

### Validate without publishing

Run **Actions → Release → Run workflow** with `publish: false` to build and
smoke-test the archives on all platforms without creating a release or touching
any channel. (crates.io / Homebrew jobs only run on real `v*` tags.)

### Publish scripts (also runnable locally)

- `scripts/publish-crates.sh` — bottom-up crates.io publish; skips
  already-published versions. Needs `cargo login` locally, or
  `CARGO_REGISTRY_TOKEN` in CI. `DRY_RUN=1` to verify only.
- `scripts/update-homebrew-formula.sh X.Y.Z` — regenerate and push the tap
  formula from the release's `SHA256SUMS`. `DRY_RUN=1` to preview the diff.
- `scripts/generate-package-manifests.sh X.Y.Z [OUT_DIR]` — write the winget and
  scoop manifests from the release's `SHA256SUMS` (`SAYA_SUMS_FILE=<f>` for a
  local copy). Nothing is submitted; see "Windows package managers" below.
- `SAYA_TARGET=<triple> scripts/package.sh` — package another target (for
  example `x86_64-unknown-linux-musl`) once its rustup target and C toolchain
  are installed.
- `scripts/check-homebrew-tap.sh X.Y.Z` — verify the public tap serves `X.Y.Z`;
  needs no token. `SAYA_TAP_FORMULA_FILE=<f>` to check a local formula.

### Windows package managers (manual step)

After the GitHub Release is published, generate the manifests and submit them
yourself — the release pipeline never opens a pull request elsewhere:

```bash
scripts/generate-package-manifests.sh X.Y.Z
```

- **winget** — copy `dist/package-manifests/winget/manifests/d/DatabookStudio/Saya/X.Y.Z/`
  into a fork of `microsoft/winget-pkgs` under the same path, validate with
  `winget validate --manifest <dir>`, and open a pull request.
- **scoop** — commit `dist/package-manifests/scoop/saya.json` as
  `bucket/saya.json` in the scoop bucket (the manifest carries `checkver` and
  `autoupdate`, so a bucket's automatic updater can follow later releases).

The glibc archives are built on the oldest Ubuntu runner images, because a binary
built on a new image can need that image's glibc.
`scripts/check_glibc_floor.py` fails the build when a glibc archive needs more
than 2.35. The floor in `scripts/install.sh` (`GLIBC_MIN`) is set higher: below
it the script picks the static musl build. When GitHub retires the image, move to
the next oldest and let the check decide.

### Recovering a partial publish

If publish-crates stops mid-way (for example, a crates.io new-crate rate limit),
use **Re-run failed jobs** on the Actions run — the script is idempotent and
resumes from the first unpublished crate. No re-tag is needed.

## Internal-only paths must not reach a public ref

Workspace guidance, editor configuration, agent skills (`.agents/`), and
internal standards are kept out of the distribution. These paths are
gitignored, but that only helps for files that were never committed.

**Deleting a committed file does not unpublish it.** Once a commit that added
it is reachable from a public ref, `git show <commit>:<path>` returns the
content on an ordinary clone — no special access, no matter that the file is
absent from every current tree and invisible in the GitHub file browser.

`scripts/check-internal-paths.sh` enforces this and CI runs it on every PR and
every push to `main`:

```bash
scripts/check-internal-paths.sh --diff origin/main   # what a squash merge adds
scripts/check-internal-paths.sh origin/main          # what the branch history holds
```

A branch that adds these files and removes them later fails the history form
and passes the diff form. That is not a contradiction — it means **squash-merge
it**. The squashed commit carries the resulting tree, not the intermediate
commits, so nothing enters. This is already the norm here: release branches are
squashed into `main`, which is why only the two files below ever reached it.

### Known exposure, accepted

Two files are reachable from `main` and cannot be recalled without rewriting
published release history:

| Path | Added | Removed |
| --- | --- | --- |
| `.claude/skills/saya-run/SKILL.md` | `4065008` (v0.1.0 initial public release) | `426821b` (0.3.0) |
| `.claude/skills/saya-smoke/SKILL.md` | `4065008` (v0.1.0 initial public release) | `426821b` (0.3.0) |

They shipped in the first public release, so they have been retrievable since
v0.1.0. Both describe how to launch the CLI locally and how to smoke-test the
REPL — no credentials, no infrastructure, nothing not otherwise inferable from
the published docs. Removing them now would mean rewriting `main` and the
release branches, invalidating every clone, fork, and release SHA, and it would
still not reach forks or caches that already hold them. The exposure is
accepted and recorded here rather than repaired.

Fourteen other internal files were also published, on the `feat/memory-data-contracts`
and `release/v0.3.0` branches. Those branches were deleted once their work was
in `main`, which removed the last ref reaching those commits — no history
rewrite was needed, and the tags were unaffected because none of them pointed
into that lineage. A clean clone can no longer retrieve any of the fourteen.

If either grandfathered path is legitimately removed from history later, drop
it from `GRANDFATHERED` in the script so the allowance does not outlive the
reason for it.

## Delete a branch once it is merged

**Automatically delete head branches** is enabled on the repository, so a
merged pull request removes its head branch. Leave it on, and delete by hand
any branch merged outside a PR.

This is not tidiness. A merged branch that stays behind keeps its own commits
reachable, and those commits are not what landed on `main` — a squash merge
puts the *result* on `main` and leaves every intermediate commit alive on the
branch. That is exactly how the fourteen files above stayed public: the work
reached `main` as one squashed commit that contained none of them, while the
branch went on serving all of them to anyone who cloned.

So the two controls cover different halves of the same problem, and neither
substitutes for the other:

| Control | Catches |
| --- | --- |
| `scripts/check-internal-paths.sh` in CI | internal paths entering `main` |
| deleting merged branches | internal paths persisting on a ref that never touched `main` |

The CI check would not have caught the fourteen — they never went near `main`.

### Confirming a branch really is merged

There is no single command for this, and the obvious ones mislead. Work down
this list and stop at the first that answers:

**1. Is it an ancestor of `main`?** Conclusive when true — the branch was merged
with a merge commit and every one of its commits is in `main`.

```bash
git merge-base --is-ancestor origin/<branch> origin/main
```

**2. Does its tip content match `main`?** For a squash merge the commits are not
ancestors, but the content is identical.

```bash
git diff --name-only origin/main origin/<branch>   # empty => tip matches main
```

**3. Did its work flow through another merged branch?** A feature branch is
often an ancestor of the release branch that carried it.

```bash
git merge-base --is-ancestor origin/<branch> origin/<release-branch>
```

**4. Otherwise, read `git log --oneline origin/main..origin/<branch>` and judge.**

Two traps, both of which produce a confident wrong answer:

- **A plain two-dot `git diff main <branch>` also reports `main`'s own advance.**
  A branch that is merely *behind* looks like it has hundreds of unique files.
  `release/v0.2.0` is a proven ancestor of `main` and still shows ~300 differing
  files.
- **Three-dot `git diff main...<branch>` fixes that for a merge commit but not
  for a squash.** It diffs from the merge base, which for a squashed branch sits
  *before* the squash, so all the branch's work reappears as if unmerged.

`release/v0.2.0` gives 306 two-dot and 0 three-dot; `feat/memory-data-contracts`
gave 201 two-dot and 307 three-dot, and was merged. Step 1 or step 3 settles
both; a diff alone settles neither.

GitHub will warn that a squash-merged branch is not merged. That warning is
expected and is not the check — the list above is.

Record the tip SHA before deleting. GitHub keeps unreachable objects for a
while, so `git push origin <sha>:refs/heads/<branch>` restores it within that
window.

## Security

- Never commit secrets. `.env*`, `.saya/config.toml`, `.saya/connections.toml`,
  and session files are gitignored; API keys and DB passwords are supplied via
  `SecretRef` references (`{ env = ... }` / `{ file = ... }`).
- Internal-only paths are a separate concern from secrets; see the section
  above. Both share the property that a later deletion does not undo the
  publication.
- crates.io publishes are permanent (versions can be yanked but not deleted or
  overwritten); double-check the version before tagging.
- Report vulnerabilities per [`SECURITY.md`](SECURITY.md).
