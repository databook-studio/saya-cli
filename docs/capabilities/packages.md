# Packages

A package is a bundle of slash commands and skills that you install from a Git repository. Use one to share prompts across a team or between your own machines. A package holds text for the model and nothing else: nothing in it runs, and it grants no permission.

A session with no package installed sends exactly the requests it always did.

## What a package contains

A package is a Git tree with this layout and no other:

```
package.toml            name, version, description, and an optional saya_min
commands/<name>.md      a slash command, as in your own commands folder
skills/<name>/SKILL.md  a skill, plus the text files it refers to
README.md, LICENSE      kept on disk for readers, never loaded
```

`package.toml` is strict: `name`, `version` and `description` are required, `saya_min` is optional, and any other key refuses the package. Names use lowercase letters, digits and `-`.

A package is refused whole, with the file named, if it holds any of these: a symbolic link, a submodule, a file with an executable bit, a file whose extension is not one of `md`, `txt`, `json`, `toml`, `yaml`, `yml`, `csv`, a name outside lowercase ASCII (so no look-alike or case-folded names), a path that starts with `.`, or a path outside `package.toml`, `commands/` and `skills/`. The limits are 256 files, 2 MiB in all, 64 KiB per file (8 KiB for a command), six levels of folders, 32 commands and 20 skills.

## Installing

```
saya package add https://github.com/team/prompts@v1.2
saya package add git@github.com:team/prompts.git@main --project
```

The source is `https://…` or an ssh address (`git@host:path` or `ssh://…`), with an optional `@<tag, branch or commit>` after the path. Other forms (`http`, `file`, `git`, a URL with a password) are refused before anything starts.

Saya fetches the ref with your system `git`, shows the repository, the full commit it resolved to, the file count, and every command and skill with the first line of its description, and asks once. `--yes` skips the question but still prints the summary. Without a terminal and without `--yes`, nothing is changed.

The package is **pinned to that commit** and to a digest of its files. Every load re-reads the installed files and checks the digest; a package that no longer matches is skipped with a one-line notice, not loaded.

| Scope | Recorded in | Trust |
| --- | --- | --- |
| yours (default) | `packages.toml` in your config home | installing it was your decision |
| `--project` | `.saya/packages.toml` in the repository | a repository's lock names a package; it loads only after you trust that package in that project |

Trust is recorded in Saya's state directory, outside the repository, and its key is the commit, the digest, the package's name, the repository URL and the project (a hash of the project folder's canonical path). A package you trusted in one project is asked about again in another, and a lock that renames a package or moves it to another commit asks again. Trusting also fetches: unless you installed that exact pin yourself with `saya package add`, Saya fetches the pinned commit and checks it against the lock's digest rather than relying on files already in the store.

The files themselves are kept in Saya's state directory under their digest, never inside the repository.

When a session starts in a workspace whose lock names a package you have not trusted, the terminal interface asks once: trusting it fetches the pinned commit, checks it against the lock's digest, and adds its commands and skills from the next session. Runs with nobody to ask (`saya -p`, jobs, the editor server) skip an untrusted package and print one line on stderr.

## Using a package

A package's commands appear in `/help` and its skills in `/skills`, labelled `package <name>@<short commit>`. Packages load after your own files and the project's, so they never displace one of yours: when two define the same name, the earlier source wins and the notice names both. The global limits (50 skills, 64 commands) and the skill listing size stay shared. A skill from a project-scope package is shown as untrusted repository text, exactly like a project skill.

## Managing packages

```
saya package list      installed packages, scope, commit, and whether each still matches
saya package show NAME one package: url, pinned commit, digest, trust, and the commands and skills it provides
saya package verify    re-check every package; exits 1 if any changed or is missing
saya package remove NAME [--project]
```

`show` is offline. It reads the lock and re-hashes the stored files as every load does; if that check fails it says so and lists nothing from the files, and exits 1. It prints the one-line descriptions a package declares and whether a README and a LICENSE are present, never any file's contents. A project package you have not trusted is shown from the lock only, with its files left unread. An unknown name lists the installed names.

```
saya package update [NAME] [--project] [--yes]
```

`update` re-fetches the ref a package was added from. If it now points at another commit, Saya shows the old and new commit, the files added, removed and changed, and the commands and skills the package would then hold, and re-pins only after your yes. It is never automatic. A package that no longer passes the rules, or that changed its name, is refused and keeps its old pin. For a project package the new pin is trusted by that same yes, and the old one is forgotten.

A lock holds at most 32 packages. `add` at that limit is refused before anything is fetched, and `update` still works. `remove` unpins the package and forgets its trust, and keeps its files: the store is shared by every project, and another project may pin the same files in a lock that this one cannot see. The store never shrinks on its own; each package is at most 2 MiB, so it grows by at most that for every distinct version you install.

## How the fetch is kept safe

Saya runs `git` in a scrubbed environment with no user or system configuration, no credential helper, no prompts, and only `https` and `ssh` allowed. The fetch is a depth-1 read of one ref into a bare scratch repository; Saya reads the tree and blobs straight from Git's object store and writes the files itself, so attributes, filters, smudge and hooks never run. The listing is checked against the limits before any file is read. The fetch stops after 60 seconds or when the incoming pack passes 16 MiB; a pack that lands entirely between two checks is measured when the process ends, so the clock is the bound on the wire. The scratch folder is removed on every path.
Private repositories work over ssh with your agent; https is for public repositories.
