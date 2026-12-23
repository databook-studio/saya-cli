# Skills

A skill is a folder of instructions that Saya loads only when it is needed. Use one for a procedure you repeat — how to review a change, how to cut a release, how your team writes a migration — so the steps live in a file instead of in every message.

A session with no skills sends exactly the requests it always did. With skills, each request carries one short list of their names and descriptions, and a skill's own text is read only when the model asks for it.

## Writing a skill

A skill is a folder holding a `SKILL.md`:

```
review/
  SKILL.md
  checklist.md
```

```markdown
---
name: review
description: Review a diff for correctness and tests before it merges
---
Read the diff, then check each changed function against `checklist.md`.
Report only real problems, ranked by severity, with file and line.
```

The front matter needs both keys:

- `name` — lowercase letters, digits and `-`, at most 64 characters, and the same as the folder's name.
- `description` — one line, at most 1024 bytes. It is what the model reads to decide whether the skill applies, so say when to use it.

Other front matter keys are ignored. The body is Markdown, at most 64 KiB for the whole file. The folder may hold other files the body refers to.

## Where skills live

| Place | Trust |
| --- | --- |
| `skills/<name>/SKILL.md` in your config home (`~/.config/saya` by default) | yours |
| `.saya/skills/<name>/SKILL.md` in the workspace | untrusted: it comes from the repository |

Your own skill keeps a name both places define, as a user command does. At most 50 skills load, counting both places. A skill that is malformed, too large, or misnamed is skipped, and a single line at startup says how many were skipped; `/skills` names each one and says why. Folders whose names start with `.` are never read, and a project skill that is a symbolic link is refused.

## Running a skill yourself

Type `/<name>` followed by whatever you want it to work on, for example `/review src/lib.rs`. It runs an ordinary turn whose message is your line followed by the skill's instructions, exactly as the `skill` tool returns them: the same source label, the same limits, and private files left out. Nothing in the skill's text attaches a file. It works on the full-screen terminal (where the palette lists your skills), `--plain`, `-p` and in editors.

A built-in command keeps its name, then your own `commands/*.md` file, then the skill; a shadowed skill is still loadable by the model. `saya ask` loads no skills.

## What a skill can and cannot do

A skill is text for the model. Loading one reads files and nothing else: it grants no permission, changes no approval mode, adds no tool and runs nothing. Whatever a skill asks for goes through the same approvals as anything you type. A project skill is shown to the model marked as untrusted repository text, so a repository cannot use one to widen what the session may do.

## How the model uses a skill

When at least one skill exists, the session offers one extra tool, `skill`, after its other tools, and the request carries each skill's name and a shortened description. The model calls `skill` with a `name` and receives the skill's instructions, labelled with where they came from, plus the names of the other files in the skill's folder. To read one of those, it calls `skill` again with `file` set to the listed path. Files are read only from inside the skill's folder, up to 64 KiB each, and files that look private (keys, credentials, dot-files) are neither listed nor served.

The `[tools] allow` list can remove `skill` like any other tool.

## `/skills`

`/skills` lists the loaded skills — name, `user` or `project`, and a shortened description — and anything the loader skipped. It reads only; there is nothing to enable. Skills are read when the session starts, so add or edit one and start a new session to pick it up.

Skills are offered wherever a job's root run is composed: the interactive session and every job — `saya -p`, `saya start`, `saya run` (which starts a job), a job started from the TUI and a resumed job. They are read the same way (your config home, then the workspace's `.saya/skills/`), with the same limits, and a project skill is untrusted in a job as it is in a session. A job with no workspace reads only your own skills. A helper a job starts for itself and a background run do not load them. `saya ask` does not either: it answers the question it was given and nothing else, so the same question always sends the same request.

On `saya -p`, a single line on stderr says how many skill files were skipped; stdout is untouched. Use `/skills` in a session to see why.
