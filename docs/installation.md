# Installation

Saya ships prebuilt binaries for macOS (Apple Silicon + Intel), Linux
(x86_64, arm64; glibc and static musl builds), and Windows (x86_64) on every
[release](https://github.com/databook-studio/saya-cli/releases), and is
published on crates.io. Building from source, `cargo install saya-cli`
included, needs Rust 1.92.0 or newer; the prebuilt binaries need no Rust.

## One-line install

macOS and Linux (x86_64, arm64):

```bash
curl -fsSL https://raw.githubusercontent.com/databook-studio/saya-cli/v0.5.12/scripts/install.sh | sh
```

Windows (x86_64), in PowerShell:

```powershell
irm https://raw.githubusercontent.com/databook-studio/saya-cli/v0.5.12/scripts/install.ps1 | iex
```

The scripts are fetched from the tagged ref, so they match the release you
install. Each one downloads the release archive and `SHA256SUMS`, checks the
archive's SHA-256 **before** unpacking, and stops with nothing written if the
checksum is missing or does not match. They install `saya` into
`$SAYA_INSTALL_DIR` (default `~/.local/bin`; `%LOCALAPPDATA%\Programs\saya` on
Windows), never use `sudo`, and never edit a shell profile. They print every
path they wrote and, when the directory is not on your `PATH`, the line to add.

To pin a release, download the script and pass the version:

```bash
curl -fsSLO https://raw.githubusercontent.com/databook-studio/saya-cli/v0.5.12/scripts/install.sh
sh install.sh --version 0.5.12 --dir "$HOME/bin"
```

```powershell
.\install.ps1 -Version 0.5.12 -InstallDir "$HOME\bin"
```

On Linux the script installs the glibc build, and the static musl build when the
machine has no glibc (Alpine) or one older than 2.39. Force a choice with
`SAYA_LIBC=musl` or `SAYA_LIBC=gnu`:

```bash
curl -fsSL https://raw.githubusercontent.com/databook-studio/saya-cli/v0.5.12/scripts/install.sh | SAYA_LIBC=musl sh
```

`saya update` keeps the build you run: a musl binary updates to the musl archive.

Without a version they install the latest release. Linux needs `curl` or
`wget`; Windows on ARM and other platforms are not covered by prebuilt
archives, so use Cargo there.

## Install a release build

```bash
# Homebrew (macOS / Linux)
brew install databook-studio/tap/saya

# Cargo, prebuilt binary, no compile (https://github.com/cargo-bins/cargo-binstall)
cargo binstall saya-cli

# Cargo, from source (allow a few minutes)
cargo install saya-cli
```

All of these install a single `saya` binary onto your `PATH`.

Windows package managers (once the maintainers have submitted the manifests):

```powershell
winget install DatabookStudio.Saya
scoop install saya   # from the bucket that carries saya.json
```

## Update

```bash
saya update           # replace this binary with the latest release
saya update --check   # only report whether a newer release exists
```

`saya update` reads the latest release's `SHA256SUMS`, downloads the archive
for your platform, checks its SHA-256 **before** unpacking, and only then
replaces the running binary in place (on Windows the old `saya.exe` is renamed
to `saya.exe.old` first, because a running executable cannot be overwritten).
A checksum mismatch, a missing manifest entry, or an archive whose `saya` entry
is a link or unsafe path stops with the installed binary untouched. A release
that is the same as or older than the one you run changes nothing.

A copy installed by Homebrew or cargo is never replaced: `saya update` prints
the package manager's own command (`brew upgrade saya`, or `cargo install
saya-cli --locked --force`) instead.

### The new-version line

When you open the full-screen session, Saya looks for a newer release at most
once every 24 hours, in the background, with a short timeout, and records the
answer in its state directory (`update-check.json`). The next start prints one
quiet line when a newer release exists, once per release. Nothing waits on the
network, scripted and headless runs (`saya -p`, piped input, `--plain` without
a terminal) never check, and the check adds nothing to any model request.

Turn it off with `[ui] update_check = false` (see
[configuration](reference/configuration.md)) or `SAYA_NO_UPDATE_CHECK=1`. The only
host contacted is the release host; `SAYA_RELEASE_BASE_URL` points both
`saya update` and the check at another release directory (https, or a loopback
address for testing).

## Git

Git is optional. Without it (none installed, one that fails to run, or a Mac
without the developer tools), chats, file edits, commands, rewind, memory,
skills, plan mode and read-only helpers work in any folder, including one with a
`.git`, which is then treated as a plain folder. Saya never opens the macOS
developer tools installer. What needs Git says that it is not installed:
`--checkout` jobs, `/review`, `/commit`, `/pr`, writing background workers and
installing packages from a repository.

Those features need Git 2.34 or newer. Ubuntu 22.04 LTS (Git 2.34.1) and Debian 12
(Git 2.39) are supported. Saya adapts to the installed version: `--no-lazy-fetch`
and `GIT_NO_LAZY_FETCH` are used from Git 2.45, and `git worktree list
--porcelain -z` from Git 2.36; older Git uses the newline-terminated listing.
Once Saya detects Git 2.45 or newer, it also sets `GIT_NO_LAZY_FETCH` on the
Git processes it spawns. A partial clone (a promisor remote or
`extensions.partialClone`) is refused on every supported version because Saya
cannot materialize missing objects; below 2.45 that refusal is also the only
available protection against lazy fetching. An ordinary repository proceeds.
`saya job doctor` reports the detected version and the compatibility paths in
use.

## Build from a checkout

```bash
git clone https://github.com/databook-studio/saya-cli.git
cd saya-cli
cargo build --release --locked -p saya-cli
./target/release/saya --version
```

Install the binary into Cargo's user bin directory when desired:

```bash
cargo install --locked --path crates/saya-cli
saya --version
```

You can also install the latest source straight from git:

```bash
cargo install --locked --git https://github.com/databook-studio/saya-cli.git saya-cli
```

Prebuilt archives are produced by the release workflow on each version tag and
attached to the GitHub release alongside a `SHA256SUMS` manifest.

Each release also carries a no-database engine archive per platform,
`saya-engine-<version>-<target>.tar.gz` (`.zip` on Windows), with the same layout
and checksums. It is `saya` built with `--no-default-features`: the everyday
agent without database support, which is the engine the SAYA desktop app bundles.
Use the plain `saya-<version>-<target>` archive for the database tools.

## First five minutes

The fastest first run needs no configuration at all: `saya demo` builds a
small synthetic SQLite database and opens it read-only in the interactive
session, where schema browsing and `/sql` work without any AI provider.

```bash
saya demo
```

To point saya at your own database, `saya setup` walks you through choosing
an AI provider and a database profile, probing the connection, and
confirming the exact file changes (secrets are requested only as
environment-variable names). All six engines are guided — SQLite,
PostgreSQL, MySQL, Snowflake (keypair, browser SSO, or password-env),
ClickHouse, and BigQuery. If you prefer to write the files yourself, the
manual path is unchanged:

```bash
saya config init
${EDITOR:-vi} ~/.config/saya/config.toml
${EDITOR:-vi} ~/.config/saya/connections.toml
export SAYA_ANALYTICS_PASSWORD='use-a-read-only-password'
saya config doctor
saya connection test analytics
saya --profile analytics --approval-mode read-only query --sql 'SELECT 1'
```

`config init` writes to your user config directory (`--project` writes the
repo's `.saya/` pair instead). It refuses to overwrite either file, uses restrictive Unix modes,
and makes a best-effort rollback after an ordinary second-file creation error;
it is not crash-atomic. The generated connection contains an environment
SecretRef, not a credential.

## Release packaging

```bash
scripts/package.sh
```

The script builds the release binary, creates a checksummed archive, extracts it
into a temporary directory, and smoke-tests `--version` and `config doctor`.
Signing is an external credential/release-plan gate and is never faked by the
script or workflow.
