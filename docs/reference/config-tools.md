# Configuration: tools, permissions and helpers

What the model may call, what asks first, and the helper lane. MCP servers are in [mcp.md](../capabilities/mcp.md) and hooks in [hooks.md](../capabilities/hooks.md).

## Model tool allow list

`[tools] allow` is one list that governs every agent surface — the interactive
session, `saya ask`, and jobs (`saya start`, `saya run`) with their helpers:

```toml
[tools]
allow = ["read", "grep", "shell"]
```

The global `--tools name,name,...` flag overrides it. Only the surfaces with a
tool list read it — `saya`, `saya ask`, `saya run`, and `saya start` — and
every other subcommand refuses it by name rather than dropping it. Inside a
session, `/start --tools …` may only narrow the list the session itself
advertises: naming a tool the session does not have is an error, and omitting the
flag hands the job the session's list unchanged.

The list narrows what a surface composes, and it can re-advertise a tool the
lean default withholds; it never grants a tool whose own condition fails.
`shell` stays hidden under `--approval-mode never` however the list is spelled,
and a call to a tool that is not advertised is refused as an unknown tool.
With no setting at all, each surface advertises its own default. A job's
default is `read`, `write`, `edit`, `glob`, `grep`, `shell` and `checklist`,
plus `notebook_edit` where the checkout holds a notebook, `submit_plan` in plan
mode, the background shell readers after a background run, and configured MCP
tools. `list` and `delete` are composed but withheld by default, and
`web_fetch`, `web_search`, `helpers` and `create_document` appear only when the
request or configuration gives evidence for them. Naming a withheld tool in the list
advertises it again, so `allow = ["list", "delete"]` opts back in. Duplicates
are de-duplicated and `bash` names `shell`; an empty
list, a word that names no tool, or a database tool name is a typed error that
lists the valid names. So is `helpers` on its own: a helper runs the list minus
`helpers`, so a list of `helpers` alone would hand every helper nothing.

Two spellings from before the tool catalogue was unified are still accepted, for
one release: `run_command` names `shell`, and `http_fetch` / `http_download`
both name `web_fetch` — the core has no download tool, so the fetch a download
granted is what survives. A list that uses one narrows the surface exactly as
its successor's name does, and `config doctor` reports the note with the word to
write instead. A grant token spelled the old way keeps working the same way: a
`command:<program>` grant still pre-answers the `shell` of that program.

Database tools are **not** governed: `schema_discovery`, the bounded SQL family,
the query fan-out, and the contract tools follow the selected connection and the
data-sharing setting, not this list. `schema_discovery` needs only a selected
connection or profile; the other eight also need data sharing on
(`--allow-data-sharing`, `[ai] allow_data_sharing`, or `/privacy`), and the two
contract tools need a state store as well — so they stay hidden with a connection
selected when sharing is off. Naming one is refused with that reason rather than
silently ignored.

A session advertises the database family — the tools and their section of the
system prompt — only from the turn whose request shows database work, latched for
the rest of the session; before that it advertises one tiny `use_database` tool,
and a request that never touches a database never pays the family's bytes. A list
that does name one — the refusal above is unchanged, so this is a config the
resolve accepted — turns the family on from the first turn instead of waiting for
the request to ask (see `docs/querying-databases.md`).

A job persists the set it started with, so a resume runs exactly what the
operator approved at start, and a narrowed set is shown in the start proposal.
A helper runs the job's set minus `helpers`: only the root delegates.

Tools from configured MCP servers *are* governed, in two spellings:
`mcp__<server>` keeps every tool of that server — including tools it had not
advertised when the list was written — and `mcp__<server>__<tool>` keeps exactly
that one. A `mcp__` word that is not one of those two shapes is refused at
launch by shape. See [MCP servers](../capabilities/mcp.md#loading-mcp-servers-mcp_servers) below.

`[tools]` is protected like `[job]`: an untrusted project config cannot set
it, and a reverted attempt is reported as `tools`.

`[tools] mcp_search_threshold` is the one other key in `[tools]`: how many MCP
tools a job or session advertises in full before it offers a single `mcp_search`
tool instead. The default is 10, `0` always searches, and the ceiling is 512. It
is a trusted-layer setting like `allow`. See
[MCP](../capabilities/mcp.md#tools-from-mcp-servers).

## Permissions

`[permissions]` holds the session's consent gates:

```toml
[permissions]
allow_bypass = true               # default: false
allow = ["cargo test", "git diff"]
deny = ["rm"]
read_only_commands = false        # default: true
```

`allow_bypass` decides whether a session may *enter* the `bypass` permission
mode — it does not enter it. With the key unset (the default), `/mode bypass`,
the Shift+Tab cycle and `--permission-mode bypass` all refuse, and a resumed
session whose record says `bypass` degrades to `ask`. With it true, all three
can reach the mode; entering it is still an explicit act, and the activation
line prints when it happens. See
[commands.md](../using/approvals-and-modes.md#switching-the-sessions-consent-mode-mode-shifttab---mode).

`allow_bypass_in_editors` (default `false`) is the separate gate for editors over the Agent Client
Protocol: only with it true does an editor session list and accept `bypass`. It is read from your
user config alone: a project file, the environment and `--trust-project-config` cannot set it.
Deny rules, privacy rules and the read-only SQL layer still apply under it. See
[Editors](../capabilities/editors.md#bypass-permissions).

The key governs the session's mode switch only. A launch that states the
posture itself — `--approval-mode bypass` — is this process's own consent and
is unaffected. A `saya run` never takes bypass whatever this key says.

`allow` and `deny` are command *prefixes*, matched word by word: `cargo test`
covers `cargo test -p saya-config` and never `cargo testx`. At most 64 rules
per list, each at most 256 bytes and free of control characters; a refused
entry is a configuration diagnostic, not a startup failure.

- **`deny`** refuses the command in every mode, `bypass` included, and wins
  over any allow rule. The refusal names the rule. Deny is a prefix rule, not
  a sandbox, and it resolves the program a command really runs: it reads
  through a `command`/`builtin`/`exec` prefix, an `env` with any of its
  options, a subshell's own parentheses, and a path by its basename
  (`/bin/rm`, `./rm`); through the launchers that run a later program —
  `timeout`, `nice`, `nohup`, `stdbuf`, `time`, `xargs` (with their options
  and the values those carry), and `find`'s `-exec`/`-execdir`/`-ok` — and into
  a script: a shell's `-c` (`sh`, `bash`, `zsh`, `dash`) and `eval`'s joined
  arguments, at most three levels deep. Past that bound, where a script cannot
  be read, or where an interpreter's inline code cannot be read (`python3 -c`,
  `perl -e`, `awk '…'`, `ruby -e`, `node -e`), a command that names a denied
  program anywhere is refused rather than run. `\rm` is still a different
  prefix, and a renamed copy asked under its own name still runs.
- **`allow`** lets a command take the host lane without asking under `ask`,
  with or without an operator. It never widens `read-only` or `never`.
- A compound command (`&&`, `||`, `;`, `|`, `|&`, a single `&` for a
  background job, a newline or carriage return) is allowed only when *every*
  segment matches an allow rule; a trailing separator leaves an empty segment
  that matches nothing. The one exception is a pipe into a pure output filter:
  `head`, `tail` (not `-f`/`-F`), `wc`, `uniq`, `cut`, `tr`, `sort` (not `-o`),
  and `grep`/`rg` with one pattern (not `-f`, `-r`, `--pre`, `-z`). A filter
  takes only the flags listed for it and no file operand, so
  `cargo test 2>&1 | tail -20` runs under a `cargo test` rule while
  `| tee x`, `| less`, `| sh` and `| tail -f` still ask.
- A rule *saved* through "always allow" (below) is guarded: a saved `find`
  never covers `find -exec`, `-execdir`, `-ok`, `-okdir`, `-delete`, `-fprint*`
  or `-fls`, a saved `git config` never covers a write (set, add, unset, edit),
  and a saved relative-path script (`./scripts/test.sh`) covers it only while it
  resolves inside the workspace. A rule you state in `allow` is not guarded: it
  covers exactly what it names, as it always did.
- Output redirection is not covered by a prefix rule (`git diff > ~/.zshrc`,
  `cargo test > out.txt`, `&>`, `>>`, `>|`, `2>`), except a redirect to
  `/dev/null` (`NUL` on Windows) and a descriptor copy or close such as `2>&1`,
  `>&2` or `2>&-`. The whole target word must be one of these: `>&1x` writes a
  file, and asks. Input redirection from a file (`< input.txt`) stays covered.
- A command holding a character the reading does not follow (a control
  character such as a carriage return, or unquoted punctuation with no known
  meaning) is covered by no rule and is not in the read-only set. On Windows
  this includes an unquoted `,`, `;`, `^`, `%`, `!` or `'`.
- A command containing a command substitution (`$(`, backticks), process
  substitution, or a heredoc is never auto-allowed: the matcher cannot see
  what it would run. The same holds for unbalanced quotes. A backslash-newline
  is a line continuation, not a segment separator.
- A leading `cd <dir> &&` is stripped only when the directory is inside the
  workspace (or relative with no `..`); `~`, `$...`, and `-` are not known to
  be inside it, so the `cd` segment must match a rule itself. A leading
  `FOO=bar` assignment is stripped for the deny side only: on the allow side
  it makes the segment match nothing.

#### Saved rules ("always allow")

On a command approval, `p` saves what the call needs as rules for this project,
in Saya's state folder (never in project files). `/permissions saved` lists
them and `/permissions forget <prefix>` removes one. The approval shows every
prefix that will be saved. What is offered:

- A program and its first plain argument (`cargo test`, `npm run`), or the
  program alone when the first argument is a flag or there is none (`ls -la`
  saves `ls`, `make` saves `make`, `find` saves `find`). `git` always needs a
  plain subcommand, since a flag can hide `push`. `cargo +nightly test` saves
  `cargo +nightly test`.
- Output plumbing does not stop the offer: a trailing `2>&1`, `>&2`,
  `>/dev/null` (`NUL` on Windows), and pipes into the output filters above.
- Compound commands (`&&`, `;`, `||`, and a leading `cd` inside the workspace)
  save one rule per segment that no rule already allows, at most four commands.
  If any segment cannot be offered, nothing is offered.
- Interpreters only in their named forms: `python -m <module>`
  (`python3`, `python3.12`), `bun test`, `bun run <script>`, `deno test`,
  `deno task <name>`, `node --test`.
- A relative script inside the workspace keeps its path (`./gradlew build`,
  `./scripts/test.sh`).
- `cp`, `mv`, `ln`, `install`, `tee`, and `git checkout`, `restore`, `config`.

What always asks: any other redirect (`>`, `>>`, `2>`, `<`), a pipe into
anything but the filters above, substitution, heredocs, shells, bare
interpreters and inline code (`python x.py`, `node -e`), launchers (`env`,
`sudo`, `xargs`, `npx`, `timeout`, …), absolute and `..` paths, and the programs
that delete, overwrite, change ownership or permissions, stop processes, reach
the network, or rewrite or publish git history (`rm`, `dd`, `chmod`, `kill`,
`curl`, `scp`, `git push`, `reset`, `clean`, `rebase`, …). A deny rule or the
read-only SQL safety layer still decides first, and a saved rule is checked
again when it is loaded: one that the offer would not make today is refused.

`--allow-command <prefix>` and `--deny-command <prefix>` state the same rules
at launch, repeatably, on `saya start`, `saya run` and the interactive
session; the flags add to the configuration lists rather than replacing them.

`read_only_commands` — default `true` — is the switch over the built-in
read-only set. With it on, a `shell` call whose every part only reads runs under
`ask` and `accept-edits` with no question: `ls`, `cat`, `head`, `tail` (not
`-f`), `wc`, `file` (not `-C`), `stat`, `du`, `df`, `pwd`, `echo`, `which`,
`type`, `tree` (not `-o`), `find` (never `-exec`, `-execdir`, `-ok`, `-okdir`,
`-delete`, `-fprint*`), `grep` (not recursive), `rg` (not `--pre`, `--hidden`,
`-u`, `--no-ignore*`, `-L`, `-z`), `sort` (not `-o`), `uniq` (one file), `cut`,
`diff`, and `git` with `status`, `log`, `diff`, `show`, `branch` (no argument,
`-a`, `-r`, `--list`), `rev-parse`, `ls-files`, `blame`, or `remote -v`. Every
path such a command names must be relative and stay inside the workspace once
links are followed, from the directory the command runs in (and the program
`PATH` finds for it must not be a file in the workspace), and be one the
workspace tools also read — never a `.env`, a key or certificate, or a
credential directory. A pipeline of such commands qualifies, and so does a chain
of `&&`, `||`, `;` — but only when every part of it qualifies. One output
redirect to a file, a substitution, a `$`/`~` or brace expansion, an unquoted
glob, a heredoc, a leading `NAME=value`, a wrapper (`env`, `xargs`, `timeout`,
`sudo`, …), an interpreter's inline code, a recursive or link-following option
(`grep -r`, `ls -L`, `find -follow`, `git diff --no-index`), or any program
outside the list keeps the question, and so does any `git` spelling that pages,
execs, or writes (`-c`, `--exec-path`, `--ext-diff`, `--output`).

`git` can also run programs a repository names, so an unasked `git` command
needs a repository that would run none. Saya asks git which settings it would
use and runs unasked only when every setting the repository supplies is on a
short list known to be harmless (ordinary remotes, branches, `user.*`, core
defaults, colours, the keys editors and `gh` write). Any other setting, an
include, a `post-index-change` hook, a partial clone, a repository kept outside
the folder, a bare folder, or a `GIT_*` variable that changes what runs keeps
the question. Checked-out submodules are each judged the same way, and a linked
worktree is trusted when its repository names it back. Your own user and system
git settings are trusted, `git lfs install` among them; `git lfs install
--local` writes a filter into the repository, so such a repository is asked.

The deny list is unchanged by the set — a denied program in it is still refused —
and `bypass`, `read-only` and `never` read exactly as before. Set it to `false`
to answer every call yourself; the key can withhold the set, never state one.

A change inside the repository's git directory is always yours to approve. A
model `write`, `edit` or `delete` call whose target resolves inside `.git/` — or
inside the gitdir a `.git` pointer file names, as in a linked worktree — is put
to the operator under its own question in every mode but `bypass`; a
session-wide yes records no grant, so the next such write asks again.
`read-only` and `never` refuse it as they refuse every write. A `shell` command
whose argument or redirect target names the git directory is put to the operator
under `ask` and `accept-edits` even when an allow rule or a remembered answer
would otherwise pre-answer it; the read-only set above is unchanged, since a
read cannot change the git directory. The git configuration and hooks decide
what the user's next `git` command runs, so no rule, grant or mode short of
`bypass` pre-answers a change to them.

`[permissions]` is protected whole, like `[tools]`: a project's
`.saya/config.toml` cannot set it, and an attempt is reverted and reported as
`permissions`. A repository must not be able to hand itself the one consent
that answers every per-call question — nor state the rules that pre-answer a
command.

The key is read once, when the session starts, and carried on the session for
its whole life: `/reload` reports a changed value as taking effect in a new
session.

## Helper agents

`[agents]` states the helper lane a job may open: the two bounds its
scheduler runs under, and the helper types its `helpers` tool advertises, keyed
by the `subagent_type` a call sends.

```toml
[agents]
max_children = 3                     # helper children running at once
max_concurrent_model_requests = 4    # model requests in flight at once
max_background = 3                   # helpers running in the background at once

[agents.reviewer]
role = "analyst"        # read-only; the default for a new type

[agents.builder]
role = "implementer"    # may write, inside the job's own ceiling
allow_write = false     # ...unless this narrows it back to read-only
model = "fast-model"    # ...and its helpers ask for this model
```

`max_children` (default `3`, `1..=3`) is how many helper children one job may
have running at once. `max_concurrent_model_requests` (default `4`, `2..=4`) is
how many model requests the job may have in flight at once, root and helpers
together, so it must admit at least the two a coordinator needs. Both are whole
numbers; anything outside its range is a typed resolve error naming the key.
`--agents-max-children` and `--agents-max-concurrent-model-requests` override
them for one invocation. `max_background` (default `3`, `1..=3`) is how many
helpers may run in the background at once (see
[Background helpers](../capabilities/helpers-and-jobs.md#background-helpers)).
Background helpers hold child slots, so it is counted together with
`max_children` and can never exceed it. Like the rest of `[agents]` it is read
from your own config only; a project layer cannot change it. The three names
are reserved: a key in `[agents]` that is
not one of them is a helper type, and one of them written as a table is refused
rather than read as a type.

The two built-in types are `explore` (read-only) and `general` (implements one
piece); a config that declares no entry has exactly those. A declared entry may
only narrow a type that already exists: a new type starts read-only, and
`role = "implementer"` is what lets one write. A widening entry — `explore` as
an implementer, or `allow_write = true` on an analyst — is a typed resolve
error, not a silent no-op. A type is a shape, never a grant: each helper's
authority is still narrowed from the job's own scope, so a configured
implementer writes only where the job already could.

`model` gives a type's helpers a model of their own: they ask the job's own
endpoint for it, and without it they send exactly the model the job itself
sends. It selects what answers and never where the request goes — the provider,
base URL and credential stay the job's, so an entry cannot point a helper at
another provider — and it is bounded like `ai.model`. The name need not be one
of the built-in table's: a gateway serving a name of its own is served the same
way the root is. It never changes a helper's authority.

`[agents]` is protected: an untrusted project config can neither set either
bound nor add or retarget a type, and a reverted attempt is reported as
`agents`. It is a top-level table rather than a `[job]` key because a helper
type is not coding-only — the same shape a session or a run would advertise.

### Helper types from a file

A helper type may also be a Markdown file: `agents/<name>.md` in the config
home (yours, trusted) or `.saya/agents/<name>.md` in the workspace (the
repository's, untrusted). Front matter keys are `name`, `description` (up to 160
characters), `role`, `allow_write` and `model`, with the meanings above; any
other key skips the file. The body is the type's extra instructions, up to 8
KiB, and is handed to that type's helpers as user context that grants nothing.

A file follows the `[agents]` rules: it may add a read-only type or narrow one
that exists, never widen. A project file is held to one rule more: it cannot
choose a `model`, cannot add a writing type, and cannot redefine a type your
config or your own files declare. When `[agents]` and a file declare the same
name, the config wins and one note says so. At most 16 declared types load
across config and files together. A malformed, oversized or symlinked file is
skipped with one note and never stops the run. `saya config show` lists each
file type with its source and description. With no `agents/` directory present,
nothing changes.
