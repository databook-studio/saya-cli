# Changelog

All notable changes to SAYA CLI are recorded here. This project follows
[Semantic Versioning](https://semver.org).

## 0.5.14 — 2026-12-27

- **Text before a web address is no longer lost.** Where a file, a page or a command's output held a
  web address and an `@` anywhere after it, what stood before the address was missing in what
  the model read, in saved chats, and in the question an editor or app asks before a command runs.
- Files like that are covered by `/rewind` again.

## 0.5.13 — 2026-12-27

### The name

- **SAYA is written one way** in what the terminal, the commands' help, the sign-in page and the protocol
  say. Commands, files and settings are `saya` as before.

### Building from source

- **Rust 1.92 or newer is needed** to build SAYA CLI, `cargo install saya-cli`
  included (it was 1.89). The prebuilt binaries, Homebrew and
  `cargo binstall saya-cli` need no Rust compiler.
- **The program is smaller.** Release builds are made for size.

### Documents

- **A PDF can be attached.** Name one in the folder with `@report.pdf`, or send
  one from an editor or app. SAYA reads its text in a confined process of its
  own and gives the model the first pages.
- **Word, Excel and PowerPoint files are read too**, in the same process. A slide,
  about a page of a text, or some rows of a sheet stands for a page, and SAYA
  says which. Cells come with their address, their saved value and their
  formula; dates, amounts and percentages as the sheet shows them.
- **What an Office file holds and SAYA does not read is said**: pictures, charts,
  packed files, tracked changes, macros, rows there was no room for. Macros are
  named and never run. Older `.doc`, `.xls` and `.ppt` files are refused with what
  to do.
- **A new Word, Excel or PowerPoint file can be made** when you ask for one. The
  approval shows its content as text, and `/rewind` takes it back. Simple formulas
  of a workbook get their results, so that a preview shows them. The tool,
  `create_document`, is in a request only once it is asked for. It does not
  change a file that exists.
- **Further pages when they are needed.** While a chat holds a document, the
  model can read more of it with `read_attachment`. Requests of a chat without
  one are unchanged.
- **What could not be read is said**, by page, to you and to the model: letters
  without a name, pages that are pictures, damaged parts, form fields. The
  document's guide lists what cannot be noticed.
- **Arabic and Hebrew come out as plain letters**, also when a PDF names the
  joined shapes. A shape that Arabic shares with Persian or Urdu becomes the
  Arabic letter in an Arabic text; Persian keeps its own yeh and has the plain
  heh, and elsewhere the letter stays as the file names it.
- **Right-to-left pages say that their order may be wrong**, to you and to the
  model. Number cells of a table are read from the right, and percent signs,
  currency signs and minus signs stay with their number.
- **Nothing of a document is written to disk.** A saved chat keeps its name and
  number of pages.
- Over the protocol: `documents` in `initialize`, an embedded resource with a
  `blob`, and `_meta.saya.documents` in the prompt's result, whose `unit` says
  what a page is.
- **A chat that is loaded again shows its steps in the same words**, so also which pages of a document
  were read. What was asked of a database, a search or the web is still not kept.
- **What was not read of a workbook is said by its place**: the sheet, and the cell or the rows.

### MCP servers

- **Servers start on Windows.** A server was given only `PATH`, and programs such as `node.exe`
  stopped as they started. It now also gets a fixed list of system settings (folders, the command
  processor, the processor's description), never the whole environment and no key. On macOS and
  Linux it also gets `HOME`. The statement's `alsoPassed` names what is added.
- **An entry's own variable wins**, `PATH` included.
- **A slow first start is no longer a failure.** `npx` and `uvx` download a server the first time.
  A test waits up to 60 seconds and says that it may take a while. In a chat the first message waits
  about 5 seconds as before; a server that is ready later joins at the next message. A
  `startup_timeout_ms` you set stays as it is.
- **A server that ran out of time says so**, that its first start may take longer, and how to test
  it. The terminal now says in every chat why a server did not start.
- **Servers start side by side**, and only once for a chat in the terminal. One that is still
  starting when the chat ends is stopped with everything it started.
- **A failed start says why.** The quoted line of a server's stderr is the first that reads as an
  error, not the bottom of a stack trace.
- **Signing in over the protocol.** An editor or app can sign in to and out of a saved MCP server
  (`_saya/mcp/lookUpSignIn`, `signIn`, `cancelSignIn`, `signInAddress`, `signOut`) with the sign-in
  `saya mcp login` runs. The look-up says which hosts it goes to, for the question a host asks, and
  the sign-in goes just there. `_saya/mcp/list` says how each server stands, and a session's details mark one that needs a
  sign-in.
- **A web server can be saved with sign-in on**, with `saya mcp add --sign-in` or over the protocol,
  and testing one says whether it wants a sign-in or a key. Removing a server, or moving it to
  another address, forgets its sign-in.
- **An open session follows the sign-in.** It takes up one made since it started, and no longer
  brings back one that was signed out of. A sign-in the server has ended is listed as expired.
- **A sign-in is stored, renewed and removed in one step** among all SAYA processes that share the
  key store. One that could not be stored whole leaves none, and a server that is removed or changed
  while you sign in gets no tokens.
- **Other hosts are named before the browser opens.** Where a server signs people in at another host
  than its own, `saya mcp login` says which, and waits for Enter.
- **Stricter checks when signing in** to an MCP server.
- The statement's `usualSettings` says which variables in `alsoPassed` are usual system settings.
- **Closing a chat ends its servers first**, one that is still starting too, and only then says that
  the chat is closed. When the connection to an editor or app ends, every chat's servers are stopped
  at once, also those of a chat that was still opening.
- **A test can be cancelled** over the protocol, with `_saya/mcp/cancelTest`, and the next one can start
  at once.
- **The question about a call names the server**, the host it is at and the server's own title for the
  tool, in the terminal and over the protocol (`_meta.saya.mcp`).

### Approvals

- **Nobody is asked about an edit that cannot be made.** An edit of a file the model has not read, and
  a new document whose name is taken, are refused before the question, in the words the model always
  got after it. It then reads the file and asks. The file is checked again when it is written.
- **A call you said no to is marked** over the protocol (`_meta.saya.rejected`), live and when the chat
  is loaded again, so that an app does not show it as something that went wrong.

### Spending limits

- **A limit for a day and for a month**, beside the one for a chat: `/usage --day <usd>` and
  `/usage --month <usd>`, or `[limits] day_cost_usd` and `month_cost_usd` in the new `spending.toml`
  beside `config.toml`, a file older versions leave alone. All are unset until you state one. Every model call counts, from every chat, helper, worker and job, `saya ask`, `saya -p` and
  `saya acp`, and several running at once count together.
- SAYA says when 80 % of a limit is used. At 100 % no further request starts, a request already sent
  finishes, and the turn or job pauses with what it made. Raise the limit and it goes on, in sessions
  that are already running too.
- **Changed for `session_cost_usd`:** it now also counts estimates, from your own price or the list
  price, where the provider reports no cost, so a chat that never stopped before may now pause. It
  counts helpers, titles and memory too, and what the chat cost before it was reopened.
- A model with no known price is never taken as free: SAYA names it and says that a limit cannot
  count it. State a price with `[ai.prices."<model>"]` in `spending.toml`.
- An answer that is stopped or cut off counts, as an estimate from the request and the text that had
  arrived where the provider had not yet said what it used.
- A `spending.toml` that cannot be read is said, and never taken for no limit: what it stated before
  holds, and with nothing before it, requests that cost money wait until it is repaired or removed.
- `[ai] price_*_per_mtok` now holds only for the model stated beside it, and a project's file can no
  longer state a price.
- `/usage` shows what this chat, today and this month cost, and the limits.
- Over the protocol: `_saya/spending/get`, `spending` in setup plans, a notice for clients that ask
  for it, and the limit in a paused prompt's result.
- Deleting a chat takes its id out of the spending record; the amounts stay in their day and month.
- A spending record that is deleted while SAYA runs is made again with what this SAYA spent, and SAYA
  says so.
- A negative cost from a provider is no longer read as zero.
- A helper that a limit stopped does not look finished: the call that ran it is shown as failed, and a
  chat that is loaded again still says how each helper ended.

## 0.5.12 — 2026-12-25

### Editors and apps

- **Web search can be set up over the protocol.** Setup status names the search
  service without its key, setup plan and apply add, change or remove it, and
  `_saya/websearch/test` tries it.
- **MCP servers can be set up over the protocol.** `_saya/mcp/list` states what
  each server would run or contact and which keys it is handed; setup plan and
  apply add, change or remove one and keep the file's comments; `_saya/mcp/test`
  tries one and stops everything it started.
- **A key goes only where you chose.** A key not stored for a server or for web
  search, or another address for a service with a fixed one, takes an explicit
  choice, and the plan states the host and whose key it is.
- Setup states each provider's fixed address (`defaultBaseUrl`), and setup
  status shows the saved one (`baseUrl`) without credentials or query.
- An app that keeps reminders can offer the model one more tool, `reminder`.
  The app owns the list and the clock; a `[tools] allow` list must name it.
- A request line may be up to 20 MiB (it was 1 MiB, which refused most images).
  `initialize` states this (`maxRequestBytes`) and the bound of one picture
  (`maxImageBytes`), and a longer request is refused under its own id.
- A search of saved chats stops as soon as a newer one replaces it or the
  connection closes.
- A client can tell a review turn and an approved plan from typed words
  (`_meta.saya.kind`), and which listed commands need a Git or project folder
  (`_meta.saya.needs`).

### Turns and plans

- Approving a plan over the protocol now carries it out, in the same prompt and
  under the restored mode's approvals. Before, approving only changed the mode.
  `initialize` states this (`planApproval`).
- Stopping a turn now ends the command that is running. Before, the turn waited
  for it to finish. A call that was cut off is reported as failed.
- A command that ends with a non-zero exit, times out or is stopped is shown as
  failed, with how it ended, instead of done. A search or comparison that found
  nothing stays a result.
- A picture sent together with context from the app now reaches the model. An
  attachment that cannot be carried is named.
- A turn whose steps are different successful calls is no longer stopped as
  making no progress.
- A paused or stopped turn is described in plain words over the protocol, with a
  reason code, and names no terminal command.
- In the terminal, a message added to a running turn that mentions a file says
  that the file is not attached.

### Saved chats

- **Chats can be deleted over the protocol, and older ones reached.**
  `session/delete` removes a chat, and `session/list` continues past 50 with a
  cursor.
- Deleting a chat removes what belongs only to it: helper records and its jobs,
  with their command output, the file contents kept for undo, snapshots and
  database rows. Changes a helper has not applied need `--force`.
- Earlier versions left some of these behind. `saya sessions list` names them,
  and `saya sessions delete <id>` removes them.
- A delete that could not finish is reported as unfinished and completed at the
  next delete or start.
- A chat can be deleted while another chat has the same folder open.
  While an earlier version is working in that folder, which run is its own
  cannot be told, so the delete waits until it lets go.

### MCP servers and permissions

- `saya mcp add`, `remove` and `test` manage MCP servers from the terminal and
  show what will be run or contacted before asking. `saya mcp list` shows where
  each server is set and its program or address.
- A server program named by its full path finds the programs beside it, and on
  Windows a program named without its extension is found.
- A server that does not start or stops answering is reported with the last line
  it wrote to stderr, marked as its words.
- When a command that usually runs unasked is asked about, one line says why.

## 0.5.11 — 2026-12-24

### Security

- **A folder's git settings no longer run programs without a question.** An unasked `git` command
  needs a repository whose own settings, hooks and submodules are known to run nothing. Saya's own
  git reads skip them too.
- **A redirect is unasked only when it can write nothing**, and a command holding characters Saya
  does not read is asked about.
- **Unasked reads stay inside the folder.** Links are followed before a path is judged, and words are
  read the way the shell reads them.
- **A project cannot choose your provider or where your requests and keys go.** The provider,
  protocol and role settings in its `.saya/config.toml` are ignored unless you pass
  `--trust-project-config`.
- **An approval request shows what will run.** Characters that could hide or reorder its text are
  replaced in what editors draw, and the request says so.

### What you may notice

- **More questions in some cases.** A command that redirects to anything but the null device or
  another descriptor is asked about, as is one with unusual unquoted punctuation and, on Windows,
  `^`, `!` or a pair of `%`.
- **Git commands may ask in some repositories.** For example one with git-lfs or other filters set up
  for that repository, a partial clone, or a git directory kept outside the folder. Ordinary clones,
  worktrees and submodules stay unasked.
- **A project's provider and role settings no longer apply.** Set them in your own config file, or
  pass `--trust-project-config` for a project you trust.

## 0.5.10 — 2026-12-23

### Changed

- **`ask` asks before a sandboxed command that can change files.** It ran unasked and could write
  anywhere in the project. The question says it runs in the sandbox, with no network. Rules, earlier
  answers and the vetted read-only commands still skip it, an answer given for the sandbox never admits
  the host, and `accept-edits`, `bypass` and runs with nobody to ask are unchanged.

### Added

- **Forget from where it was saved.** Editors get the saved line with the `remember` call, and
  forgetting a section's last choice now removes its empty heading from `MEMORY.md`.
- **Commands before the first message.** Editors can list a folder's slash commands and skills
  without opening a session.
- **A "no" stays a no.** When you reject a call, the model is told you did, and not to make the same
  change another way unless you ask.
- **Image and audio models are marked.** When a provider's list says a model writes no text, editors
  get `chat: false` and `/model` leaves it out.
- **More models show their context size.** Editors get the window the provider's own model list
  states, and a routing suffix such as `:floor` no longer hides a known model's window.
- **Editors can search saved chats.** `_saya/sessions/search` finds words in questions, answers and
  titles across folders, within bounds, with a short redacted snippet.
- **Editors can ask for chat titles.** With `_meta.saya.generateTitles` a chat gets a short written
  title after its first answer, and workers a name from their task. Titles without it are cut at a
  word with an ellipsis.
- **Reopened chats show their steps.** Each turn saved from an editor keeps a bounded line per tool
  call (kind, title, status, file, lines changed, the redacted command), never arguments, output,
  contents or SQL, and `session/load` replays them between your message and the answer.
- **Saya remembers your choices.** State a lasting one in a chat ("always use pnpm here") and it is
  kept in `MEMORY.md` in Saya's data folder, for the project or for everywhere, and followed in later
  sessions. Only your own words and answers can write it, and it grants no permission. It replaces the
  project preferences, which move into the file; `[memory] choices = false` turns it off.
- **Editors can list skills.** `_saya/skills/list` answers each skill's name, description, scope and
  file, and each skipped one with its reason.
- **Editors can edit your standing instructions.** `_saya/instructions/get` and `set` read and replace
  the personal `instructions.md` in your config folder, never a project file. A stale read, a
  secret-shaped or over-long text and a symbolic link are refused; the change applies from the next turn.
- **Run a skill by name.** `/<skill> [words]` loads that skill for one ordinary turn on the full-screen
  terminal, `--plain`, `-p` and in editors, which list skills as commands marked
  `_meta.saya.kind: "skill"`. It grants nothing. Your own `commands/*.md` files now run on the
  full-screen terminal too, where they were refused as unknown commands.

### Fixed

- **Saya works without git.** With no usable git no chat could open. Folders now open and work as
  plain folders, what needs git says it is not installed, and a broken home, data folder or database
  says what is wrong instead of "job request is invalid".
- **Windows editors can mention files again.** `file:///C:/…` URIs were refused as outside the
  session's folder, and listed folders showed the `\\?\` prefix.
- **A stop at the wrong moment no longer loses a run's record.** A spent time budget or a cancel
  landing while a request was being recorded could end the turn with a persistence failure.
- **The first use of a new state folder no longer fails.** Two sessions starting together on a new
  machine could have one refused with "open the artifacts root lock (NotFound)".
- **Two asks started together no longer clash.** Each names its job uniquely; before, one could be
  refused because a snapshot with that id already existed.
- **A message can start with a path.** `/usr/bin/env what does this do?` is sent to the model instead
  of being refused as an unknown command. A plain unknown `/word` is still refused, and its "did you
  mean" hint names only commands that run where you typed it.
- **Rewind restores the files of the message you pick.** A message that edited nothing shifted the
  numbering, so `_saya/rewind` could restore the wrong files or none. It now goes back to what stood at
  the end of the message, also across `session/load` and an earlier rewind, and `msg-0` undoes the
  first message. The dry run names the same files as the real one, and `commandsRan` says when a shell
  command ran since. A state that could not be checkpointed is refused rather than replaced by an older
  one. `/undo` now undoes the whole of a turn that wrote more than once, and the run's first edit too;
  editing your last message no longer reverts an older turn's files when the last one changed nothing.
- **A stopped or failed request is remembered.** After a turn was cancelled, paused, stopped on a limit
  or failed, "try again" or "carry on" reached an agent that had never heard of the request, though
  files might have changed. The next turn, and any later run, resume, `session/load` or fork, now sees
  the request, the partial answer and a note of how it ended and which files changed. Editors get the
  ending as `_meta.saya.ended` when they load a session, and a prompt that ends in an error names its
  `messageId`. A cancelled automatic review no longer marks the answered request as unfinished, and
  neither does a stop that lands after the whole answer, while SAYA is learning from it.
- **Answers built on database data stay private on every front.** In the terminal and in editors, a
  turn that queried a database or used saved database knowledge was recorded as not data-derived, so
  with data sharing off a later resume could send its answer to a cloud model. Such turns are now saved
  as data-derived and are left out of the history, the compaction summary and the title request sent to
  an endpoint that may not receive query data. A fallback, escalation, review, side or helper model
  that is not local is left unused once a conversation holds database data, and the turn says so.
  Records saved by earlier versions are not rewritten.
- **`plan` and `read-only` now hold after a mode switch.** A session that switched to either mode could
  still change project files through `shell`, because the sandbox kept the write access of the mode the
  session opened in. The same applied to MCP tools, to `/start` jobs, to a session launched or resumed in
  `plan`, and after `/clear`, a model change or a compaction. A writing background helper is no longer
  started under either mode.
- **`/dev/null` takes writes in the macOS sandbox.** `2>/dev/null` failed with "Operation not
  permitted".
- **A provider failure says what happened.** A rejected key, no credit, a missing model, a
  conversation too long and a rate limit all read "could not reach the provider". Each now has its own
  sentence and next step, editors also get a `reason` code, and every retry wait is announced with its
  reason, length and count instead of passing in silence.
- **Editors: an approval shows what you approve.** A command was titled only by its folder, so some
  editors never showed the command itself. The title is now the command, statement or file, the full
  call or its diff comes with it, and a cut title says so. A worker's request carries the same, with
  the right kind, and no longer attaches to the lead's card.
- **Editors: asking about a busy chat no longer ends the engine.** A request for a chat's jobs, grants,
  details, team or MCP servers while it was compacting, clearing or changing its model crashed `saya acp`,
  and every open chat with it. These now answer as usual. `_saya/team/control`, `review` and `apply`, which
  need the run itself, answer "busy" until the operation finishes. A request that fails inside the engine
  is now answered with an internal error instead of being left without an answer.
- **Asking for helpers works on any message.** The `helpers` tool (and the web tools, for a URL) was
  decided by a chat's first message only. A later message can now add it, and "workers", "agents",
  "teammates" and "a team" count when the message asks for them.
- **Editors see saved chats again.** `session/list` without a `cwd` now lists the sessions of every
  folder instead of only the folder the engine was started in.
- **Chats can share a folder.** A second chat in a folder already open in the same `saya acp` process
  was silently limited to reading, even after the first was closed. Chats of one process can now all
  edit it, closing one frees it, and `_meta.saya.workspace` tells the editor what a chat may do and
  why when it is read-only.

## 0.5.9 — 2026-12-21

### Changed

- **Up to sixteen model profiles.** The `[[ai.endpoints]]` pool, per-endpoint token ceilings and the run
  store's endpoint counts accept sixteen entries (was eight), so a plan, build, side, review, fallback
  and escalate setup fits with spares.

- **Worker status tells the truth.** Each worker state carries a rising `seq` (and its provider's reported
  `tokens`, `null` until one is reported). A pause answers with the status now and says `paused` only once
  the worker holds at its boundary, a cancel is announced once, `queued` leaves the status vocabulary, and the
  team's sentences say "worker". A worker's message to the lead shows as one line ("<label> sent you a
  message") in the terminal fronts; the message itself still reaches the lead's next turn.

### Added

- **No-database engine archives.** Each release also publishes `saya-engine-<version>-<target>`
  (`.tar.gz`, `.zip` on Windows) for every platform: `saya` built with `--no-default-features`, without
  database support, checksummed in `SHA256SUMS` like the others. The plain archives, crates.io and
  Homebrew are unchanged.

- **Bypass permissions for editors, opt-in.** `[permissions] allow_bypass_in_editors = true` in your user
  config makes an editor session offer a `bypass` ("Bypass permissions") mode and accept it from
  `session/set_mode`, the `mode` option and `/mode bypass`; it is flagged dangerous, never listed or accepted
  without the key, and no project file, environment variable or peer can turn the key on. Deny rules, privacy
  rules and the read-only SQL layer still hold, team workers follow the chat's mode, and a new chat starts in
  `ask`. `saya config doctor` shows it, the capability is `bypass {allowed}`, and `_saya/setup/settings` and
  `_saya/setup/plan` read and change it as `allowBypassInEditors`.

- **A model and effort picker for editors.** A session's `model` option lists the provider's live models
  (current first, up to 100, with context window, reasoning and price where known) and falls back to the
  catalogue; a `profile` option switches the active phase to a configured profile for the chat; `effort`
  is offered for any model whose provider listing says it reasons, and follows a model change. Advertised
  as `modelPicker` version 1.

- **A team of workers that talk.** A session's background workers and the messages between them are one
  team: the lead (the model) gets `team_status`, `team_send` and `team_control`, each worker gets
  `team_status` and `team_send` (to the lead or a peer), and the person can message, pause, resume or
  cancel a worker (`/job message|pause|continue|cancel-child`, or the editor protocol). The tools exist
  only while a worker lives, so a session with none sends the requests it always did. A message is read at
  the recipient's next step and shown as "From <sender>"; a worker sends and is sent at most 32. A finished
  worker's result ends with the files it changed, the tests it ran and what it leaves open. `saya acp`
  adds `_saya/team/list`, `messages`, `send`, `control`, `review` and `apply` (an apply asks first and
  keeps the job's staleness check), live `session_info_update` team facts, a worker label on its permission
  requests, and advertises `team` version 2 with the resolved background cap.
- **Workers in editor sessions, on any profile.** Background helpers now run in `saya acp` sessions: a
  worker outlives the turn, is announced as a child session (with its profile, provider, model, type,
  skills and whether it writes), and its result is carried into the next prompt. Cancelling a turn
  leaves workers running; closing the session stops them. The `helpers` tool takes an optional
  `profile` (with two or more usable profiles) and `skills` (when skills exist), so the model can run
  a worker on another provider or hand it skills. With neither, the tool is advertised exactly as
  before. The agent advertises `team`.
- **Roles reach more of a session.** The side role also serves the memory-learning pass, and helper types
  that say `model = "small"` follow it when its endpoint is on the job's own route. `/reload` moves a
  phase that was following its role to the role the edited file names and says so. `_saya/setup/profiles`
  returns each profile's `baseUrl` (scheme, host, port and path only), and a plan that sends it back
  unchanged keeps the stored address.

- **`/escalate` on every front.** `/escalate` moves the session's current phase to the escalate profile
  at once, in the full-screen terminal, the piped session and editors alike, and is documented in the slash
  command reference.
- **Review model, fallback chain and escalation.** `[ai.roles]` gains `review`, `fallback` (at most four,
  used only after a rate limit, overload, server or connection failure has spent its retries) and
  `escalate`; `[ai.review] auto` and `[ai.escalation] when` say when a review follows a build turn and
  how a stuck turn reaches the escalate profile (asked, or automatic, once per turn). Every switch is
  said. Over the editor protocol: `phaseModels` version 2, `review`, `escalate` and `fallback` in the
  profiles and plan, `_saya/session/review`, `_saya/session/escalate` and a `reason` on every
  `phaseModel` update.
- **Models per phase.** `[ai.roles]` (`plan`, `build`, `side`) names the declared endpoint that serves
  each phase of a session, and `[[ai.endpoints]]` entries gain a one-line `description`. A session opens
  on its build profile, switches to the plan profile in plan mode and back when it leaves, and sends side
  requests (compaction summaries) to the side profile on its own endpoint, over any provider with its own
  key, ahead of `small_model`. A profile that cannot serve is said in one line and the session stays on its
  model. A model or provider chosen in a phase is that phase's choice for the session only. A project
  config may set a role only to a profile the trusted layers declared. `saya config doctor` reports each
  role. Over the editor protocol: `_saya/setup/profiles`, profiles and roles in `_saya/setup/plan`
  (setup version 3), `_saya/session/phaseModels`, `_saya/session/setPhaseModel` and a
  `session_info_update` with `_meta.saya.phaseModel` on every switch, advertised as
  `agentCapabilities._meta.saya.phaseModels`.
- **Advanced settings, cloud routes and a provider switch over the editor protocol (`saya acp`).**
  `_saya/setup/settings` lists the allowlisted advanced `[ai]` settings with the value in force and
  the layer that decides it (editable only for the default and the user file). `_saya/setup/plan`
  gains `settings` (the same allowlist, checked with the configuration's own bounds), `cloud` (the
  `[ai.cloud]` answers for Azure OpenAI, Amazon Bedrock and Google Vertex AI) and may leave out the
  provider and model when only settings change; a key provider without a key name now uses its
  environment variable. A session offers a `provider` config option to switch to a connected
  provider, never written to the configuration.
- **Providers, live models, local runtimes and check-before-save over the editor protocol
  (`saya acp`).** `_saya/setup/providers` now lists every provider, cloud routes included, with its
  group, kind, default address, whether a key is optional, what is already connected (active, a stored
  key, a set variable; never a value) and the cloud questions. New: `_saya/setup/models` (the provider's
  own list merged with the catalogue's facts, cached for ten minutes, a catalogue answer with a reason
  when the list cannot be had), `_saya/setup/local` (runtimes on loopback and the models they serve)
  and `_saya/setup/check` (the probe's request for a candidate nothing has been written for, with a
  `code` for a wrong key, model, address, a rate limit or a network failure). `probe` gains the same
  `code`. Advertised as `agentCapabilities._meta.saya.setup.version` 2.
- **First-run setup over the editor protocol (`saya acp`).** `_saya/setup/status`, `providers`,
  `plan`, `apply` and `probe` let a host configure Saya before any session exists, with the same
  operations as `saya setup`, `saya config doctor` and `saya config key`: what is configured and
  how the key is held, the provider menu, the exact key-level change to the user `config.toml`
  (nothing written until `apply`, which refuses a plan whose file changed since), and one consented,
  20-second "ping" of the provider. No key text is ever accepted or returned. Advertised as
  `agentCapabilities._meta.saya.setup`.
- **Hooks in the session details (`saya acp`).** `_saya/sessionDetails` lists the user's configured
  `[hooks]` (event, tool, command cut at 200 characters, source), at most 50, and says nothing when
  there are none. Advertised as `agentCapabilities._meta.saya.hooks`.
- **Helpers as child sessions (`saya acp`).** A helper the model starts is announced to the host with
  `_saya/childSession` (running, then done, failed or cancelled, with a one-line summary) and has a
  read-only session of its own: `session/load` replays its assignment and report, `session/list`
  marks it with `_meta.saya.parentSessionId`, and a prompt to it is refused in words. Cancelling the
  parent's turn cancels its helpers. Advertised as `agentCapabilities._meta.saya.childSessions`.
- **Jobs over the editor protocol (`saya acp`).** `_saya/jobs/list` shows the commands a session's
  model started in the background (running ones and the last eight that ended, with exit codes),
  `_saya/jobs/output` reads what a job wrote from an offset (stdout and stderr together, redacted,
  the last 256 KiB kept, 64 KiB per answer) without taking it from the model, and
  `_saya/jobs/stop` stops one. Advertised as `agentCapabilities._meta.saya.jobs`.
- **MCP servers in the session details (`saya acp`).** `_saya/sessionDetails` lists each configured
  MCP server with `connected`, `failed` or `disabled`, its tool count and, for a failure, one
  redacted line; never its command, arguments or any value it was handed. `_saya/mcp/setEnabled`
  switches a server off or on for that one session: its tools leave the next request and are
  refused if called, and no configuration file is written. Advertised as
  `agentCapabilities._meta.saya.mcp`.
- **Permission rules (`saya acp`).** `_saya/grants/list` shows the session's "allow for this
  session" answers and the folder's saved "always allow" rules, as `/permissions` does, and
  `_saya/grants/remove` withdraws one by id. A grant is only ever narrowed from here, never
  created or widened. Advertised as `agentCapabilities._meta.saya.grants`.
- **Ask the user, plan approval, effort, fork, rewind and memory items (`saya acp`).** A
  client that states `_meta.saya.askUser: true` gives the model an `ask_user` tool, added
  last, that puts a bounded question (1000 characters, six options) to the person through
  `_saya/askUser`. `plan` is a fourth mode: a turn that ends in it sends the plan as a
  permission request with "Approve plan" and "Keep planning". A model with a reasoning-effort
  control gets an `effort` option. Turns are named `msg-<n>`; `_saya/forkSession` opens a new
  session on the conversation up to a message, and `_saya/rewind` cuts the conversation,
  restores files through the run's checkpoints, or both, with a dry run. `sessionDetails.memory`
  lists the folder's project preferences and `_saya/memory/forget` withdraws one. A host that uses
  none of them sees no change, and the request bytes and the always-on tool list are unchanged.
- **Attach editor context to a prompt (`saya acp`).** A host may send up to eight
  items (`cell`, `selection`, `table` or `text`) in `_meta.saya.context` of
  `session/prompt`. Each is shown to the model as a labelled block of untrusted data
  ahead of the question, never as the user's own words, and is redacted first. Text over
  16 KiB, or past 64 KiB in all, is cut with a marker the block carries; a ninth item or
  a malformed one refuses the prompt. Nothing attached is saved with the session, and a
  prompt with no context sends the same bytes as before. The agent advertises the
  bounds in `agentCapabilities._meta.saya.contextAttach`.
- **Insert text into the host's editor (`saya acp`).** A client that states
  `clientCapabilities._meta.saya.insertText: true` gives the model one extra tool,
  `insert_into_editor`, added after every other. A call becomes the request
  `_saya/insertText` (`sessionId`, `text`, `language`, `target` of `cursor` or
  `newCell`) and the host answers `{applied}`; a decline, an error or a silent host is
  reported to the model plainly. It runs nothing and never touches the SQL path. Without
  the flag the tool list and every request are unchanged, and `[tools] allow` can narrow
  the tool.
- **Host-provided connections (`saya acp`).** A host that manages its own connections passes
  them in `_meta.saya.connections` of `session/new` and `session/load`: up to 16 of
  `{name, kind, ...}` with the fields a `connections.toml` profile has, kinds `postgresql`,
  `mysql`, `sqlite`, `snowflake`, `clickhouse` and `bigquery`. A secret is a reference
  (`{env}`, `{file}` or `{keyring}`, resolved on the same machine) or an inline value; an inline
  value is held in memory for that session only, never logged, echoed, saved or shown to the
  model. The host's connections are the session's whole set (the user's saved profiles are not
  reachable from it), every query still passes the read-only safety layer, and a host cannot ask
  for a write mode. An unknown kind or field, a wrong type or a count over the limit is refused
  with `-32602` naming the field, never its value. The `session/new` and `session/load` result
  reports each connection as `ready` or `failed` (with a redacted one-line reason) in
  `_meta.saya.connections`. Advertised in
  `agentCapabilities._meta.saya.hostConnections`. Only in the default build.
- **Structured SQL events (`saya acp`).** A client that states
  `clientCapabilities._meta.saya.sqlEvents: true` receives `_meta.saya.sql` on the
  `tool_call_update` of each `bounded_sql_query`: `{queryId, connection, sql, status, columns,
  rows, rowCount, truncated, elapsedMs, error?}`, first `running`, then `ok`, `error`,
  `refused` or `cancelled`. Rows are bounded (50 rows, 256 KiB) and `truncated` says when they
  were cut; integers a JavaScript host cannot hold are sent as text with the column type
  `bigint`. The host's rows are the user's own query result: they arrive even when the model's
  copy was cut or redacted, while SQL text and errors are redacted and the model's view and the
  data-sharing gate are unchanged. Without the flag no frame changes. Advertised in
  `agentCapabilities._meta.saya.sqlEvents`. Only in the default build.
- **Session titles, per-turn usage and session details for hosts (`saya acp`).** After a
  session's first answered prompt the agent sends a `session_info_update` with the
  session's `title` (the first question, one redacted line, the words `session/list` already
  shows; no model call). The `session/prompt` result carries
  `_meta.saya.turnUsage {inputTokens, outputTokens, cost?}`, the sum of what the provider
  reported for that prompt's answering calls, and none when it reported nothing. The new
  request `_saya/sessionDetails {sessionId}` answers the instruction files the session loaded
  (`path`, `bytes`), its skills (`name`, `description`), the context window with the last
  measured input tokens and labelled estimates, and the memory mode, bounded to 64 files, 256
  skills and 200-character descriptions. Advertised in
  `agentCapabilities._meta.saya.sessionDetails`. Nothing reaches the model.
- **A `databases` cargo feature, on by default.** `saya-cli` can now be built without database
  support: `cargo build -p saya-cli --no-default-features` links no connector and no database
  driver, offers no database tools, commands, slash commands, setup steps or doctor sections, and
  puts no database text in a request. It is an everyday agent for files, the shell, the web, jobs,
  skills, MCP servers and plugins. The default build, the crates.io package, Homebrew and the
  release archives keep the feature and are unchanged.

### Fixed

- **A locked OS key store no longer stalls a launch.** Reading a stored key from the OS key store now
  gives up after 30 seconds with "the OS key store did not answer in time", so a locked keychain or an
  unanswered access prompt cannot hold a session start.
- **MCP tool calls ask the editor (`saya acp`).** A call to an MCP tool used to be refused as
  "approval was not granted" without any request reaching the editor. It is now put to the editor as
  `session/request_permission`, with allow once, allow for this session and reject.
- **A switched-off MCP server is not found by `mcp_search`.** Its tools are neither listed nor
  loaded while the server is off for the session.
- **No stray shell line in macOS job output.** The sandboxed shell no longer writes
  `Error opening /private/var/select/sh` into a job's output; the sandbox allows reading that one
  link, and nothing more.
- **Two sessions opened in the same millisecond no longer collide.** Session and job ids are
  `p<milliseconds>-<pid>`; the millisecond now never repeats within a process, so a second
  `session/new` is not refused as "already running". The format and the time order are unchanged.
- **A session that only ran a built-in command is listed.** `session/list` now shows a session
  that answered only slash built-ins, with its folder and time; a session that ran nothing
  still leaves no record.
- **A built-in command sent with attachments says they were not used.** A prompt that is a
  built-in (`/help`, `/usage`, ...) plus resource links, buffers or images used to drop the
  attachments silently; the answer now says so first. A command of your own still carries them
  into its turn.
- **A build without database support no longer fails on a connection profile.** With
  `--no-default-features`, a `default_profile` in `config.toml`, `--profile`, `SAYA_PROFILE`
  or the `SAYA_DB_*` environment used to make every session (`saya acp`, the interactive
  and one-shot paths) fail with "connection profile ... was not found". Such a build now
  ignores every way of naming a profile. The default build is unchanged.
- **A declined permission request is no longer reported as a child-authority refusal.** When an
  editor rejected (or cancelled, or dropped) a write's `session/request_permission`, the call's
  failed update and the tool result the model read said "the child authority does not grant this
  tool". They now carry the approval wording every other front uses ("tool call denied by
  approval policy", "approval was not granted"). A refusal the authority itself makes keeps its
  own wording.

## 0.5.8 — 2026-12-11

### Added

- **Service-account keys for Vertex AI.** `GOOGLE_APPLICATION_CREDENTIALS` may now name a
  `service_account` key file: Saya signs an RS256 assertion with its PKCS#8 key and
  exchanges it at the key's `https` `token_uri`, caches the token until five minutes
  before expiry, and sends the key's `quota_project_id`. The call is bounded (15 s, no
  redirects, 64 KiB cap) and no key, assertion or token is printed.
- **`client_secret_post` for remote MCP sign-in.** A configured client secret is
  sent the way the authorization server's `token_endpoint_auth_methods_supported`
  allows: HTTP Basic when listed or when the metadata says nothing, the request
  body when only `client_secret_post` is listed, nothing for a public client. A
  server that lists neither stops sign-in before the browser opens. The code
  exchange and every refresh use the same method; the secret stays a secret
  reference and is never printed, logged or stored.
- **`saya package show NAME`.** Prints an installed package's scope, url, pinned
  commit, digest, trust state (project scope), the commands and skills it
  provides with their one-line descriptions, and whether a README and a LICENSE
  are present. It is offline: it reads the lock and re-hashes the stored files
  as every load does, and a failed check says so and lists nothing from them.
  File contents are never printed. An unknown name lists the installed names.
- **AWS container and instance credentials for Bedrock.** After environment keys
  and the shared credentials file, Bedrock reads the container credentials
  endpoint (`AWS_CONTAINER_CREDENTIALS_RELATIVE_URI` or `_FULL_URI`, with an
  authorization token or token file) and then EC2 instance metadata, IMDSv2
  only. Calls are bounded (short timeouts, no retry, 64 KiB cap), run only when
  Bedrock is the chosen provider, and credentials are cached until five minutes
  before they expire. `AWS_EC2_METADATA_DISABLED=true` skips instance metadata.
  `saya config doctor` names the source and never a value.
- **Azure OpenAI with `api = "responses"`.** The Azure route now serves the
  Responses API with the same URL style and `api-key` or Entra credential as
  chat completions, and `saya config doctor` names the API in use.
- **More of the editor protocol.** `saya acp` lists a folder's sessions
  (`session/list`, newest 50, the records `saya --resume` sees) and closes one
  cleanly (`session/close`: the turn in flight is cancelled, the lock released).
  A session offers its mode and its model as options an editor can change
  (`session/set_config_option`; the model only from the provider's catalogue,
  the mode under the same rules as `session/set_mode`). The built-in slash
  commands that need no terminal (`/help`, `/model`, `/compact`, `/clear`,
  `/mode`, `/usage`, `/tasks`, `/skills`, `/connections`, `/init`, `/review`)
  run in the editor and are listed to it; the others are refused in words
  instead of being sent to the model. The model's task list is sent as a plan,
  and the reported token counts as usage. A session that is not open now
  answers `-32002` (resource not found) rather than `-32602`.
- **Cloud routes in the provider picker and in setup.** `azure`, `bedrock` and
  `vertex` appear in the `/provider` list and in `saya setup`; `saya setup
  azure|bedrock|vertex` goes straight to that route. Each asks the fields it
  needs (Azure: endpoint or resource, deployment, API version, key or Entra ID;
  Bedrock: region, AWS credential chain with an optional profile, or an API key;
  Vertex: project, location, Application Default Credentials or a ready token)
  and writes the `[ai]` and `[ai.cloud]` tables as `docs/providers.md` describes.
  A credential is asked for as an environment-variable name (a key may go to the
  OS keyring), never as a value, and a refusal does not repeat what was typed.
  In the terminal interface, choosing a route hands the terminal to those
  questions and applies the result. When a route's credentials are missing, the
  line says what to set (for example `AWS_PROFILE`, or `gcloud auth
  application-default login`), without printing any value.

### Changed

- **`read-only` has a sandboxed shell on Linux.** The checkout is now granted
  read and execute only inside the sandbox, so a job or session in `read-only`
  mode can run `ls`, `cat`, `git status` and the host's toolchain, and every
  write under the checkout is refused. The startup check proves the checkout
  refuses a write and still reads. A denial of only part of a writable checkout
  is still refused, never widened.
- `/provider azure|bedrock|vertex` switches to the route when your configuration
  is already complete for it (the same check the missing-key line and doctor
  use), as for any other provider; otherwise the terminal interface opens that
  route's questions and the line front points at `saya setup <route>`.
- `saya config doctor` reports Vertex AI (Application Default Credentials) and
  Azure with Entra ID by what is missing instead of by an unset key variable,
  and names the Vertex host the route really contacts (by location).
- `/reload` reports a changed provider preset and `[ai.cloud]` table as applied
  from the next turn, which is what happens.

- **`[job.check]` after shell and helper changes.** The check, which ran only
  after the main agent's own edit tools, is also owed after a `shell` or
  `helpers` call that changed files in a Git working tree. Saya reads the
  folder's Git status before and after the call (bounded, no tree walk) and runs
  the check only if it moved. A command that changed nothing, a read-only mode
  and a folder that is not a Git working tree never trigger it; the per-run
  limits are unchanged.

### Fixed

- **Azure key readiness.** An Azure route on key auth with no API-key reference is no
  longer treated as ready: `/provider azure` asks the setup questions instead of
  failing on the next turn with "API key unavailable".
- **ACP `session/close` with a turn that will not stop.** When the cancelled turn has
  not ended within the wait, the close answers an error and the session stays open,
  listed and locked, instead of being removed while its run still holds the job.

- **Remote MCP session re-initialise.** When a server forgets a session (`404`),
  the new session now starts with a freshly built `initialize` request with a new
  id instead of replaying the first one.
- **Vertex provider label.** `saya config doctor` names the wire a Vertex model goes out
  on: `vertex (anthropic)` for a Claude model, `vertex (gemini)` for Gemini.

## 0.5.7 — 2026-12-09

### Added

- **Prompt-only packages.** `saya package add <git-url>[@ref]` installs a bundle
  of slash commands and skills from a Git repository over https or ssh, pinned
  to the commit it resolves to; `list`, `verify` and `remove` manage them, and `update` shows what a ref
  now points at and re-pins only on your yes. A
  package holds text only (no hook, server, setting, executable, symbolic link
  or submodule), is checked against size, count, depth and name limits before
  anything is written, and is fetched with the system `git` without a checkout
  so hooks and filters cannot run. Every load re-checks a digest of the files.
  Packages load after your own and the project's commands and skills, so they
  never displace them; with none installed, requests are unchanged. A project's
  `.saya/packages.toml` names packages that load only after you trust them, and
  the terminal interface asks once.
- **Amazon Bedrock.** `provider = "bedrock"` reaches Claude, Amazon Nova and
  other models through the Bedrock Converse API, in the region named by
  `[ai.cloud] region` (or `AWS_REGION`). Authenticate with a Bedrock API key
  (an `api_key` reference or `AWS_BEARER_TOKEN_BEDROCK`) or with AWS access keys
  from the environment or a profile in the shared credentials file; each request
  is signed when sent. Saya reads the credential chain only when Bedrock is the
  provider, and single sign-on, assume-role and instance metadata are not read.
  Claude ids use a thinking budget for a stated reasoning effort and cache
  points on the system prompt and tools; a throttled request is retried on the
  usual backoff. `saya config doctor` names the region and the credential
  source without printing a value.
- **Azure OpenAI.** `provider = "azure"` reaches a model deployed in your own
  Azure OpenAI resource: `base_url` is the resource root and `model` the
  deployment name, with an optional `[ai.cloud] api_version`. The key is sent
  in an `api-key` header from a reference (`AZURE_OPENAI_API_KEY` by default).
  The new `[ai.cloud]` table (every credential a reference, every value
  bounded, protected from a project config) carries cloud settings, and
  `saya config doctor` names the missing ones and where each credential comes
  from without printing a value.
- **Microsoft Entra ID for Azure OpenAI.** `[ai.cloud] auth = "entra"` sends a
  bearer token instead of an API key: a ready token from a reference
  (`credentials`), or a client-credentials sign-in (`tenant_id`, `client_id`,
  `client_secret` as a reference, optional `authority_host` and `scope`). The
  token is cached in memory until a minute before it expires, and a request the
  API rejects with HTTP 401 refreshes it once. The token request is bounded in
  time and size and never follows a redirect.
- **Google Vertex AI (Gemini).** `provider = "vertex"` with `[ai.cloud] project`
  and `location` (`global` allowed) reaches Gemini models in your own Google
  Cloud project, authenticated with a bearer token. The token is a ready one
  (`[ai.cloud] credentials`, or `GOOGLE_OAUTH_ACCESS_TOKEN`) or comes from your
  Application Default Credentials file (`gcloud auth application-default
  login`): the refresh token is exchanged, cached until a minute before expiry,
  and refreshed once on an HTTP 401. A service-account key file is refused with
  a clear message in this release. The credentials file is read only when
  `vertex` is the chosen provider, and `saya config doctor` names its path
  without opening it.
- **Claude on Google Vertex AI.** With `provider = "vertex"`, a model id that
  starts with `claude-` (for example `claude-sonnet-4@20250514`) is sent to the
  Anthropic publisher on the same route, with the same settings and
  credentials: the model is in the URL and the request body carries the Vertex
  AI API version.
- **`[job.check]`** runs a check command of yours (an argv array, such as
  `cargo check`) once after the main agent's edits and sends a failure back to the
  model at the next safe point. User config only; it runs under the same shell
  policy as any host command, with a timeout, a process-tree kill, a tail-kept
  redacted output cap, and a guard against repeating the same failure. Unset,
  requests are exactly as before. See [Files and shell](docs/capabilities/files-and-shell.md).
- **Editor integration over the Agent Client Protocol.** `saya acp` speaks
  newline-delimited JSON-RPC on stdin and stdout so an editor can use Saya as its
  agent, on the same run the terminal uses. It opens sessions over an absolute
  folder with the terminal's workspace rules, records them so `session/load` and
  `saya --resume` can take them back, and streams answers with tool calls reported
  as they run (kind, title, file, diff; redacted and bounded). Calls that need
  approval are put to the editor as permission requests (once, for the session,
  or reject; a saved project rule is never offered); `--deny` rules and the
  read-only SQL layer decide first, and `bypass` cannot be selected. Prompts may
  carry text, file links, the editor's unsaved buffers and images; `session/cancel`
  stops a turn. File reads and writes stay with Saya's guarded tools, and
  client-supplied MCP servers are ignored. It never prompts on the terminal. See
  [Editors](docs/capabilities/editors.md).
- **Run Saya on pull requests.** A composite action (`databook-studio/saya-cli`)
  installs a released binary with its checksum verified and runs a read-only
  `saya -p`, exposing `result` and `exit-code`; [Run Saya in CI](docs/using/ci.md)
  covers the workflow, other CI systems, exit codes, and safety defaults.
- **A pre-registered OAuth client for remote MCP servers.** `oauth_client_id`
  (and, for a confidential client, `oauth_client_secret` as a secret reference)
  replace dynamic client registration for authorization servers that do not
  offer it.
- **`saya mcp list`** shows each configured MCP server and, for remote servers
  that sign in, whether it is signed in, signed out, or expired (and whether it
  can refresh), without printing a URL or a token.
- **`[ai] small_model`** is an optional cheaper model for the requests that
  summarise or extract (compaction summaries, post-turn knowledge extraction) and
  for helper types that say `model = "small"` (or `model: small` in a type
  file). Unset, every request is exactly as before. `saya config doctor` names it
  when set.
- **`api = "responses"`** selects the OpenAI Responses API for `openai` and
  `openai_compatible` routes, under `[ai]` or on a `[[ai.endpoints]]` entry. It
  is stateless (`store: false`), replays encrypted reasoning when it fits the
  replay bound, and streams under the same byte, event and time limits as the
  other providers. Chat completions stays the default; only a Responses-only
  model on the native OpenAI route switches on its own.

- `saya -p --json-schema <file-or-json>` finishes with a final answer that
  matches a JSON Schema (documented subset, 64 KiB bound). A mismatch gets one
  bounded repair turn; a final mismatch exits `7` with the errors in the result.
  The result object gains `structured`, and text output prints the JSON value.

### Changed

- `saya config doctor` says, once per table present, that `[limits.run]` and
  `[jobs.fetch]` are ignored since 0.5.6 and what replaces them (`[limits.job]`;
  `saya start --fetch`). Both still parse. The report no longer lists
  `limits.run.*` values, which nothing read.

### Documentation

- **Run Saya on a schedule.** [A new page](docs/using/scheduling.md) gives
  copy-pasteable cron, launchd, systemd timer and Windows Task Scheduler
  entries for `saya -p` and `saya start`: how the key reaches the job without
  appearing in the entry, where results and logs go, the exit codes to alert
  on, and why an unattended run must be read-only or explicitly scoped.
- **The Linux sandbox is described.** Files and shell no longer says the sandbox
  is proven on macOS only: it states what the Linux confinement (Landlock and
  an unprivileged user and network namespace) allows and denies, what the host
  needs, that a host without it has no sandbox lane, and that `read-only`
  has no shell on Linux.
- **What Saya contains on Windows is stated.** Windows has no OS sandbox; the
  new section lists which commands run, which are refused when nobody can
  approve, what `read-only` and `never` mean there, and what to use instead.

### Fixed

- On Windows, stopping or timing out a job or host shell command now kills the
  whole process tree through a job object (kill on close, no breakaway), with
  `taskkill /T` as the fallback. This is process-lifetime containment only, not a
  sandbox: Windows still has no OS sandbox.
- **Claude on Vertex AI.** A Claude model on the Vertex route is looked up as the
  Anthropic model it is (context window, price, image input), including a
  Vertex version suffix such as `@20250929`, and the doctor lists its Anthropic
  notes. Gemini on Vertex is unchanged. A request also sends
  `x-goog-user-project` when the credentials file states a `quota_project_id`.
- A fresh piped session no longer says "this record carries no run link": there
  is no record to resume, and that sentence is kept for an old record that
  truly lacks a link.
- A stopped background helper's pending approval is withdrawn: its card leaves
  the screen (or its held ask is dropped), the helper's request resolves as
  denied, and no later answer reaches it.
- A helper started in the foreground now claims its id through the same
  reservation background helpers use, so two helpers of one turn never share an
  id.
- The session-end list of a writing background helper's changes says whether
  they were applied, or that they are waiting in the helper's checkout and how
  to apply them.

- **A remote MCP server that forgets a session** (`404` for a request carrying
  `Mcp-Session-Id`) no longer ends the call: Saya starts a new session and
  retries once. A second `404` is an error.

### Removed

- Unused `saya-harness` dependencies (`chrono`, `sqlparser`, and the
  `saya-connectors` dev-dependency) and the `http_fetch` / `http_download` tool
  definitions that only tests used.

## 0.5.6 — 2026-12-09

Teach Saya your project's know-how with skills, connect MCP servers over HTTP
with sign-in, let helpers work in the background while you keep going, and
start every kind of detached work as a job.

### Changed

- **`saya run` now starts a job.** `saya run "<goal>" --allow <scopes>` is the
  job `saya start` starts, with the scopes as its approval, so there is one
  kind of background work: it shows in `saya job list`, `saya job show` and the
  session panel, and no run directory is created. `none` is a read-only job,
  `workspace-write` lets it write in the folder, `fetch:<scheme>+<host>` limits
  its web fetch to that host, and `sql:<connection>` names a database profile.
  `--budget wall-clock`, `turns` and `tokens.orchestrator` map onto the job's
  limits (`--coding-max-elapsed-seconds`, `--coding-max-logical-model-requests`,
  `--coding-max-job-tokens`); `tool-calls` is refused with the `[limits.job]`
  key to set. The command prints one line on stderr saying it started a job.
  **Migration:** `saya run list`, `show` and `log` still read runs made
  earlier, with a one-line note; `saya run resume` and `saya run cancel` refuse
  with a line saying to start the goal as a job (`saya run show <id>` prints
  it). `[limits.run]` and `[jobs.fetch]` are still accepted and no longer read;
  move ceilings to `[limits.job]`. Per-step endpoint binding (`--allow
  endpoint:`) is refused.
- **`saya start --fetch <scheme>+<host>`** (repeatable) limits a job's
  `web_fetch` to the stated hosts. Stating a host approves it, so the job
  fetches it with no prompt and no operator, and every other host is refused,
  redirects included. A read-only job with a stated host can fetch it.

### Added

- **Background helpers.** In an interactive session the model can launch a
  helper with `background: true` on `helpers`: the call returns at once and the
  helper's result joins the conversation at the next safe point, as untrusted
  input, once. `[agents] max_background` (default 3) bounds them; Esc leaves
  them running, and quit, `/clear` and `/resume` stop them. A writing helper is
  admitted when the session's folder is a Git working tree: it works in a
  managed checkout of its own, your folder stays byte-identical, and nothing is
  applied automatically. Its result names the changed files, its row reads
  "done · changes ready (N files)", and `/job review` and `/job apply` bring the
  changes in with the same fresh approval and the same check that your folder
  has not changed under it as any job's apply. Ending the session keeps the
  checkout and lists it once. A folder Git does not root refuses a writing
  helper and says so. Other surfaces (`saya -p`, `--non-interactive`,
  `--turn-file`, job runs) do not offer the argument and send the same requests
  as before.
- **Remote MCP servers, with sign-in.** `[mcp_servers.<name>]` accepts a `url`
  (HTTPS, or `http` on the loopback interface) instead of a `command`, with
  optional `headers` that are secret references and `auth = "oauth"`. Remote
  tools join the same `mcp__<name>__<tool>` family and `mcp_search`. `saya mcp
  login <name>` signs in through your browser (OAuth with PKCE; tokens live in
  the OS key store) and `saya mcp logout <name>` forgets it. A call to an
  unadvertised `mcp__` name now says to find it with `mcp_search` first. See
  `docs/capabilities/mcp.md`.
- **Running-work panel and `/work`, `/bg`, `/stop`.** `Ctrl+J` and `/job` now
  open a "Running work" drawer that lists background helpers beside your jobs
  (running, waiting for your approval, done, stopped, failed) with `↑`/`↓`,
  `Enter` to read a finished helper's summary and `x` then `y` to stop one; the
  status row shows `bg N` only while helpers work. `/work` opens the same drawer
  (the line surface prints the rows), `/bg <task>` starts a read-only explore
  helper through the same admission and cap as the model's call, and `/stop
  <id|all>` stops them. The line surface now says when helper results are sent
  to the model.
- **Background helpers and approvals, rewinds and quitting.** A background
  helper's approval card is titled with its id, never opens over a half-typed
  line (it waits, rings once and shows "1 approval waiting (Ctrl+J)" until the
  composer is empty or you press `a` on its row), and results read after a
  rewind say the files were rewound. Esc says how many helpers still run, and
  quitting joins them before the folder lease is released.
- **Custom helper types from a file.** A Markdown file in `agents/<name>.md`
  (config home) or `.saya/agents/<name>.md` (workspace) declares a helper type
  with `description`, `role`, `allow_write` and `model` front matter and a body
  of extra instructions for that type's helpers. Files follow the `[agents]`
  rules: a project file can only add a read-only type or narrow one, and the
  config wins a name clash. Bad files are skipped with a note.
- **Skills.** A folder with a `SKILL.md` in your config home's `skills/` or the
  workspace's `.saya/skills/` is offered to the model by name and description,
  and its instructions load only when the model asks for them through one new
  `skill` tool, in a session and in jobs (`saya -p`, `saya start`, `saya run`).
  A run with no skills sends the same requests as before. Project skills are
  untrusted text and grant nothing. `/skills` lists what loaded and what was
  skipped. The transcript step for the tool reads `<name> skill loaded`. See
  `docs/capabilities/skills.md`.
- **`--worktree` starts a job in its own checkout.** It is a shorter spelling of
  `--managed` (and `--checkout`) on `saya start`, `saya job start`, `saya
  follow-up` and the session's `/start`. It cannot be combined with
  `--in-place`.
- The `/model` picker shows a model's context window from the provider's own
  listing when the listing states one (for example OpenRouter's
  `context_length`), instead of "window unknown". Built-in catalogue values
  still take precedence, and unusual values in a listing are ignored.
- **MCP tools can be found by search.** When the configured MCP servers offer
  more tools than `[tools] mcp_search_threshold` (default 10), a job or session
  advertises one short `mcp_search` tool instead of every `mcp__` definition.
  The model searches the already-fetched tool list by words, and each match is
  advertised in full from the next request on (up to 20 at a time). A call to a
  tool that was not found yet is refused with a line pointing to `mcp_search`.
  At or below the threshold nothing changes, and approvals are unchanged.

### Fixed

- **Approval cards name where a job or writing helper really works.** A card for
  a job started with a checkout, or for a writing background helper, says "in
  helper-1's checkout" (or the job's) with the checkout's path instead of the
  folder you opened Saya in, and a background helper's card is titled with its
  id. Such a card opens without taking the keyboard, so keys you type are never
  read as an answer; press `Tab` to answer it.
- `saya config doctor` now warns when `SAYA_API_KEY` is set alongside the key
  variable your provider names (for example `OPENROUTER_API_KEY`). It says
  `SAYA_API_KEY` is in use instead and that `unset SAYA_API_KEY` stops it. Only
  variable names are shown, never values. Which key wins has not changed.
- **Search skips version-control folders.** `glob` and `grep` no longer list or
  read inside `.git`, `.hg`, `.svn` or `.jj`, wherever they sit in the project.
- **A wrong `grep` type explains itself.** The refusal says `type` is a
  language filter, lists the accepted values and points to `glob` for file names.

## 0.5.5 — 2026-12-08

Point at files and tables with `@`, drop an image into a message, run a command
yourself with `!`, steer a running turn with `Ctrl+T`, and let `/init` and
`/review` draft your project instructions and review your changes. Diffs read at
a glance, with new themes for any terminal.

### Changed

- **A new README and a reorganised guide.** The README leads with what Saya does
  every day, with short recordings of each part. The docs are split into getting
  started, using Saya, capabilities and reference pages; the old page paths point
  to their new homes.
- **Diffs read at a glance, and the chrome is quieter.** Added and removed
  lines now paint a tinted ground behind the whole line (the `+`/`−` sign keeps
  its green or red), in the changes pane, the approval panel and the transcript's
  edit blocks. The status line, borders and captions use neutral greys instead of
  tinted ones (the violet accent stays on focus and titles), and the dark
  palette's green, red, amber and blue are brighter so they read clearly on dark
  grounds. Light colours keep at least 4.5:1 contrast on white, and every
  foreground is checked against its ground in every theme.

### Added

- **More themes, and `auto` finds your terminal's background.** `[ui] theme` and
  `--theme` accept `ansi` (only your terminal's own 16 colours, so its theme
  decides the hues), `dark-colorblind` and `light-colorblind` (blue and orange
  instead of green and red). `auto` now asks the terminal for its background
  colour (waiting at most 100 ms, never in headless or piped runs and never
  under `NO_COLOR`), then reads `COLORFGBG`, then falls back to dark.

- **Ctrl+T steers a running turn.** While a turn works, `Ctrl+T` sends the text
  you composed into it: the model reads it before its next request (after the
  current tool results), and the transcript marks it `↳ steered` between the answer before it and the
  answer after it (the saved session keeps it too). Enter still
  queues a line for the turn after. At most four steers wait, a text that ends
  up undelivered because the turn finished first is sent as the next turn once,
  ahead of any queued line, and `Esc` still stops the turn. The line REPL does
  not steer live.
- **Put an image in a message.** Name a `png`, `jpg`, `gif` or `webp` file in a
  message — `@path`, or a path your terminal inserts when you drop or paste a
  file — and the image is sent with that message, shown as `image attached:
  name (W×H, size)`. It uses the `read` tool's bounds (3 MiB each, at most 4,
  private paths refused, relative paths kept inside the workspace). All four
  provider interfaces carry it; a message with no image sends exactly the
  request it did before. The model catalogue now records which models take
  images where the vendor says so, and `[ai] accepts_images = true|false` states
  it for a gateway or local model; a model known not to take images refuses the
  message in one line before anything is sent.
- **`!command` runs a command yourself.** A line that starts with `!` — `!git
  status`, `!cargo test` — runs in the session's folder through the same `shell`
  and policy the model uses (deny rules still refuse it; under `ask` typing it is
  the approval; `plan` refuses), shows its exit code and bounded, redacted output
  as a command block in the transcript, and rides your next message to the model
  as a note. No model turn starts by itself. `!` alone hints, `\!` sends a
  literal message, and `saya -p` does not read `!`.
- **`/init` drafts your project's `AGENTS.md`.** The model looks at the folder's
  layout, manifests and conventions with its normal read tools and writes a
  concise `AGENTS.md` at the workspace root. Words after `/init` are added as
  guidance; an existing file is improved in place, not replaced. The write goes
  through the usual edit approvals, the prompt is sent only when you type
  `/init`, and a session with no workspace refuses in one line.
- **The `@` list shows tables and files together.** Rows are labelled, ranked
  with matches at the start of a path segment first, and cut to 200. The file
  walk is bounded and says `more files; keep typing` when it stops early; the
  listing is kept for the session and refreshed after a turn that changed files.
  Private paths (`.env*`, keys, private dot-directories) are never listed.
- **`saya sessions export <id>` and `/sessions export` write a session as
  Markdown.** The file has a header (session id, folder as `~/…`, times,
  provider (the preset when one is set) and model, connection names), each turn with its tool steps as
  one-line summaries, and a count of direct commands not replayed. Every string
  is redacted, no database rows or connection strings are included, and it is
  capped at 500 turns and 2 MiB with a footer when cut. It is written privately
  to `./saya-session-<id>.md` (or `--output`) and never over an existing file
  without `--overwrite`.
- **`/review` reviews your working changes, read-only.** The model runs `git
  diff`, `git diff --staged` and lists untracked files with its normal tools, then
  reports findings ranked by severity with `file:line`, covering correctness,
  security, tests and your repository's own conventions. Words after `/review`
  are added as guidance. The turn runs read-only like `plan` mode and your mode
  is back as it was when it ends, however it ends. The prompt is sent only when
  you type `/review`, and a session outside a git workspace refuses in one line.

### Fixed

- **Text on either side of a tool call stays apart, and a small change keeps both
  its lines on the approval card.** The words before and after a call were glued
  into one run; they are now two answer blocks and, in the saved record and the
  export, two paragraphs. A job's card for a one-line change no longer cuts the
  added line: the context around it goes first.
- **The session header names the database's dialect.** It read `demo (, 0 tables)`
  for a profile the session had not read yet; it now shows `demo (sqlite)`, and
  adds the table count once a cached schema states one.
- **A multi-line query keeps its spaces in the step line.** Line breaks in SQL or
  a command become one space instead of running the words together.
- **`/investigation save` confirms instead of dumping the document.** It prints
  the id, name, connection, the SQL on one line, where documents live and the
  review note; `investigation show` still prints the whole document.
- **`/model` filtering reaches every model a provider lists.** The picker holds up
  to 2000 models, searches all of them, and shows at most 200 at a time.
- **A resumed session is no longer empty.** The full-screen terminal now keeps
  the model's settled turns in the saved session, so `/sessions`, `--continue`
  and `--resume` show and count the conversation. Direct commands (`/sql`,
  `/export`, `/chart`, `/investigation`) are kept as a count only, never their
  results: the session list shows "3 commands" instead of "0 turns", and a
  resume says how many it cannot replay.
- **A job's file-change approval shows the diff.** The "Allow this file change?"
  card for a job started with `/start` now carries the same bounded unified diff
  a session's own file change card shows.
- **`/diff` works without `/recovery on`.** When nothing is recorded, `/diff`
  opens the last turn's changes (the `Ctrl+D` pane) instead of asking for
  recovery, and the whole-session form says exactly what it needs.

## 0.5.4 — 2026-12-06

Name a provider instead of looking up its URL, pick a model from a list, see
what a session costs as you work, find models running on this machine, and keep
API keys in the OS keyring.

### Added

- **Name a provider instead of a protocol.** `provider = "groq"` (also
  OpenRouter, DeepSeek, Mistral, xAI, Together, Fireworks, Cerebras, Z.ai,
  Moonshot, and Hugging Face) fills in the protocol, base URL, API-key
  variable, and a default model. Values you set still win, existing
  configs resolve as before, `saya setup` offers the providers, and
  `saya config doctor` shows the provider name with its protocol.
- **Model catalogue.** One bundled table now holds each known model's context
  window, list prices (with the date they were read) and the default model per
  provider. `/usage` shows an estimated cost, labelled with its price date, when
  the provider reports none; `[ai] price_input_per_mtok`,
  `price_output_per_mtok` and `price_cached_input_per_mtok` set your own prices.
- **Pick a model or provider from a list.** Typed bare, `/model` and `/provider`
  open a picker in the full-screen terminal (type to filter, `Enter` applies
  it like the typed command). The model picker shows catalogue models for the
  current provider with their context window and list price, then the models
  the provider lists, requested only when the picker opens and bounded in
  entries, bytes, and time. `/provider` now also takes a named provider such as
  `groq`. The plain terminal front prints the same lists as numbered text.
- **Usage in the status line.** The full-screen status line shows the session's
  tokens, the share of the context window the last request used, and the cost
  (`~` when estimated), the same figures `/usage` shows. It narrows on small
  terminals and `[ui] status_cost = false` hides it.
- **Find local models.** `saya setup` adds a "use a local model" provider choice and
  `saya config doctor --task ai --discover-local` lists the Ollama, LM Studio,
  llama.cpp and vLLM runtimes answering on this machine's loopback ports, with
  their models. It runs only when asked, never at start-up or in a headless
  run, warns about a model that cannot call tools, and does not widen what
  counts as a local endpoint: database values still reach only Ollama on
  loopback unless `allow_data_sharing = true`.
- **API keys in the OS keyring.** `api_key = { keyring = "NAME" }` now reads the
  macOS Keychain, Windows Credential Manager, or Linux kernel keyring, with a
  clear error and no silent fallback where no store exists. `saya setup` can
  store the key there (hidden input; only the name goes in the config),
  `saya config key set|delete NAME` manages entries, and
  `saya config doctor --task ai` reports found, missing, or store unavailable.
- **Provider quirks in one table.** Provider- and route-specific request
  behaviour (reasoning replay and effort spelling, thinking and temperature
  rules, OpenRouter attribution headers) now lives in one table with a reason
  per row, and `saya config doctor --task ai` lists the rows that apply to your
  provider and model. Requests are unchanged.

## 0.5.3 — 2026-12-04

Saya installs in one line, keeps itself current, and works the same on Windows
as on macOS and Linux. Approvals can be saved, `/diff` covers the whole
session, and step details show what a command printed.

### Added

- **One-line install.** `scripts/install.sh` (macOS, Linux) and
  `scripts/install.ps1` (Windows) download a release, check it against the
  release's `SHA256SUMS` before unpacking, and install to a user folder
  (`~/.local/bin` or `%LOCALAPPDATA%\Programs\saya`). They never use `sudo`,
  never edit a shell profile, and print the `PATH` line to add.
- **`saya update`.** Replaces the running binary with the latest release after
  checking the archive against the release's `SHA256SUMS`; a mismatch leaves the
  installed binary untouched. `saya update --check` only reports. Homebrew and
  cargo installs print their package manager's command instead of replacing
  themselves.
- **A quiet new-version notice.** The full-screen session checks for a newer
  release at most once a day, in the background, and shows one quiet notice
  when there is one. `[ui] update_check = false` or `SAYA_NO_UPDATE_CHECK=1`
  turns it off; scripted and headless runs never check.
- **Static musl builds for Linux.** Releases now include
  `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` archives,
  smoke-tested in Alpine. `scripts/install.sh` picks musl when there is no
  glibc or it is older than 2.39, or when `SAYA_LIBC=musl`; `saya update` stays
  on the libc it was built for.
- **winget and scoop manifests.** `scripts/generate-package-manifests.sh X.Y.Z`
  writes both from the release's `SHA256SUMS`, ready to submit.
- **"Always allow" saves command prefixes.** On a command approval, `p` saves
  the rules the call needs for this project, kept in Saya's state folder rather
  than in project files, and the approval lists every prefix it will save. A
  program and its first argument (`cargo test`), or the program alone when a
  flag comes first or there is no argument (`ls -la`, `make`), is offered, and
  so are `2>&1`, `>/dev/null` and pipes into `head`, `tail`, `grep`, `wc`,
  `sort`, `uniq`, `cut` and `tr`; a chain of up to four commands with `&&`,
  `;` or `||` (or a leading `cd` inside the workspace) saves one rule per
  command; `python -m <module>`, `bun test`, `bun run <script>`, `deno test`,
  `deno task <name>`, `node --test`; relative scripts such as `./gradlew build`;
  `find`; and `cp`, `mv`, `ln`, `install`, `tee`, `git checkout`, `git restore`
  and `git config`. A saved rule never lets a chained or substituted command
  through: any other redirect, a pipe into anything else, `tee`, substitution
  and heredocs still ask, and a saved rule still asks for `find -exec`/`-delete`,
  `git config` writes, and a script that resolves outside the workspace. Rules
  you write in `[permissions] allow` are not guarded and behave as before; the
  `2>&1`/`/dev/null` and output-filter allowance applies to every allow rule. Shells, bare interpreters and
  inline code, launchers (`npx` included), absolute and `..` paths, and programs
  that delete, change permissions, stop processes, reach the network or rewrite
  git history are never offered. Deny rules and read-only SQL safety still win.
  `/permissions saved` lists the rules and `/permissions forget <prefix>`
  removes one.
- **Whole-session `/diff`.** `/diff session` shows each file's net change since
  the session started (bounded to 20 files and 32 KiB) and `/diff turn` the last
  turn; Tab switches between them in the Ctrl+D pane.
- **Step details show the command's output.** Ctrl+O detail shows the
  command's output under its outcome, redacted and bounded to 40 lines and
  4 KiB (head and tail, with a cut marker). What the model receives is
  unchanged.
- **`saya -p` is a session.** A headless run claims a session id, records its
  turn and its job link, and `saya -p "<task>" --resume <id>` continues a saved
  session with the earlier turns in context. `job_id` stays an alias of
  `session_id` in the result object, and a folder no in-place job can root
  (such as the home directory) runs with no workspace instead of being refused.
- **`saya start "<task>"`.** One argument starts a background job with a new
  id; two arguments still mean `<id> <task>`.
- **`[ai] stall_timeout_seconds`.** Sets how long a silent provider stream may
  pause before the request is retried (default 120, 30–600), applied on
  `/reload` and shown by `config doctor`.
- **Shell completions documented** for bash, zsh, fish and PowerShell.
- **Several connections, one line of guidance.** When two or more databases are
  connected, the model is told to name the connection in every database call
  and to ask when the question does not say which one.
- **Session folders in the picker.** The session picker and `saya sessions
  list` show each session's folder.

### Changed

- **Windows.** A multi-line edit written with plain newlines now matches a file
  with Windows line endings, in single and batch edits, and keeps the file's
  endings. Session and job paths run on Windows in CI, and `docs/commands.md`
  lists what works there. A follow-up on a job that ran in place gives one
  clear message naming `--checkout`.
- **The managed runtime helper** names the host it refuses (it supports arm64
  macOS and arm64 Linux), on every platform, before checking the project.
- **The `web_fetch` approval** states the host, the byte limit and the time
  limit.
- **Dependencies** updated, including tokio 1.54.1 and rmcp 3.12.0.

### Deprecated

- **`[host_commands]` is retired.** The second command lane it shaped is no
  longer offered; commands run through `shell`. The section still parses and
  has no effect, `config doctor` and the session's startup notice name the
  replacement once, and an unset `pass_env` variable no longer stops a session
  from starting. `command:<program>` grants and `--deny` apply to `shell` as
  before.

### Fixed

- `scripts/install.sh` and `scripts/install.ps1` refuse an archive whose `saya`
  entry is a symlink or other non-regular file.
- Several tests that failed under load or in parallel now check the same
  property without a timing bound load can break, and tests no longer write
  inside the source tree.

## 0.5.2 — 2026-11-25

A session starts from one provider key, and state commands take effect on the
open conversation at once. A long conversation keeps old tool results as short
summaries; a short one sends them whole.

### Added

- **`/usage` and a session cost ceiling.** `/usage` shows this session's
  requests, prompt, cached and completion tokens, the reported cost and the
  context share in one bounded panel. `[limits] session_cost_usd` sets a cost
  ceiling, and `/usage --limit <usd>` sets one for the session: when the next
  request would start with reported spend at or above it, the turn stops.
  Unreported cost never trips the ceiling.
- **Start with one provider key.** With one known provider key in the
  environment and no provider stated anywhere, Saya uses that provider and its
  default model and says so in one line. Two keys make an interactive run ask
  which to use, a provider stated in any layer wins, and data sharing stays at
  its default, off. The first screen names the next step when a provider or a
  workspace is missing.

### Changed

- **`/model`, `/provider`, `/connect` and `/privacy` apply at once.** A state
  command now reaches the next request of the open conversation: the run is
  recomposed from the state the command stated and seeded with the settled
  transcript, so the change is in effect without starting a new session.
  Before the first turn the next message composes the run the command asks
  for; while a turn runs the change waits for it to end.
- **A long conversation sends old tool results as short summaries.** Tool
  results are replayed whole until they reach a size budget — a share of a
  known model window, with a fixed ceiling when the window is unknown — so a
  short job sends exactly what it did before. Past the budget, one pass
  replaces results a later call has made unnecessary, such as a file read
  again or a command run again, then old command and search output. A summary
  keeps the tool name, its redacted arguments, the outcome and result size,
  and the first and last lines; a superseded result names the later call
  instead of asking for another call. The latest read of each file stays whole
  unless the conversation is far past the budget, when its summary says to
  read the file before editing it. Passes are batched, so the cached prefix is
  not rewritten on every turn.
- **A change inside a repository's `.git` directory always asks.** A model
  write, edit or delete whose target is inside the checkout's git directory,
  and a shell command that names it, is put to the operator in every mode
  except `bypass`; plan and read-only still refuse, and a session-wide yes
  records no grant, so a second git write asks again.

### Fixed

- **A job started from a session keeps the folder's lease when its session
  ends.** The job is handed the open folder lease, so the folder has a holder
  at every moment and a job that outlives its session still writes it under a
  lease.
- **MCP `clientInfo` reports Saya's own version.** The version in the MCP
  initialize handshake is the crate's version, not a hand-copied constant.
- On Windows the full-screen interface no longer handles each key twice.

## 0.5.1 — 2026-11-24

Chat now runs on the job engine behind a new full-screen terminal UI, and a
session starts answering sooner and sends less on every turn.

### Breaking changes

- The positional `/start <id> "<task>"` form is removed: an unquoted first
  word is task text, never an id.
- The old full-screen UI and the old per-turn chat engine are removed; `saya`
  opens the new UI. `saya --plain` (or `SAYA_PLAIN=1`) runs the line REPL on a
  terminal instead.

### Changed

- **A new full-screen session.** A command palette (`Ctrl+K`, or `/` on an
  empty line) and a key sheet (`?`), input history with `Up`/`Down` recall and
  `Ctrl+R` search (persisted, `--param` values redacted), a background jobs
  drawer (`Ctrl+J`), `/setup` handed to the guided wizard, `/reload` without a
  restart, and colour-free (`NO_COLOR`) and `--ascii` rendering. The keys are
  listed in `docs/commands.md`.
- **One engine for chat and jobs.** A chat session is a run on the job engine:
  the same tools, limits and approvals as `saya start`, and `saya ask` answers
  through the same session.
- **`/start` shares the session's folder**, the way a sub-agent works in its
  parent's directory. `/start --checkout` (and `saya start --checkout`, an alias
  of `--managed`) runs the job in a separate checkout, applied with
  `/job apply`. `/undo`, `/rewind` and a job's rewind never overwrite a file
  another run changed since; they list it as "changed since by another run"
  and restore the rest.
- **Faster first answer.** The session prepares its run while you type, so
  sending only starts the turn.
- **Database tools on demand.** The database tools and the database prompt are
  sent only once a request shows database work (SQL, data words, a connection,
  table or column name). Until then the model sees one short `use_database`
  tool it can call to turn them on. Other requests are about half the size.
- **One command catalogue.** `/status` is one panel; `/export` absorbs
  `/report`; `/permissions` (alias `/grants`); `/history` (alias of
  `/sessions`); `/rotate` is `/compact --new-session`; bare `/continue`
  resumes a paused turn; `/job` owns the job controls (`/approve`, `/deny`,
  `/message`, `/pause`, `/cancel-child`, `/follow-up` keep working with a
  once-per-session note). `/run`, `/runs` and `/recovery` still run but are
  no longer listed. In the full-screen UI every catalogue command works:
  `/clear`, `/compact` and `/rotate` act on the open conversation, and the
  status row names the current model and database after `/model`, `/provider`
  or `/connect`.
- **The approval is a panel above the composer.** It shows the exact command,
  the file change as a diff or the query, and where it runs ("on your machine,
  not sandboxed"), and takes one answer per line; typing never answers it —
  the panel answers only while it holds the keyboard, and `Tab` moves the
  keyboard. "1 of N" appears while calls wait, and a long folder keeps its
  name.
- **Every step of a turn is listed with what it ran.** `Ctrl+O` shows each
  step's outcome, and a turn that changed files ends with "Changed: …", whose
  diffs `Ctrl+D` opens.
- **A quieter screen.** The status row is mode · model · database, with a
  context and cost meter when both are known; toasts get their own row; the
  welcome suggests what the workspace holds; one key sheet lists every key by
  group; the palette lists everyday commands first.
- **The first request carries the workspace.** A bounded summary of the
  workspace is gathered in the background at launch and rides that request.
- **`@path` mentions in the composer** (and in the line REPL): a completion
  list of the workspace's files, and the files mentioned are attached, bounded.
  Private and ignored files are never offered or attached, and the read tool
  refuses a private path.
- **Fenced code blocks are highlighted**, and `/status` states context use and
  cost.
- **`Esc` twice on an empty line edits the last message**, its file edits
  rewound first; a bell and a desktop notification mark a waiting approval or
  the end of a long turn (`[ui] notifications`, `[ui] notify_after_seconds`).
- **Helpers in chat.** A session can use helpers; their tool steps fold under
  the helper that made them, and `Esc` stops them.
- **`--deny` follows the real program** through `command`, paths, `env`,
  `sh -c`, `xargs`, `find -exec`, `eval`, `timeout`, `nice`, `nohup` and
  `stdbuf`; inline interpreter code (`python -c` and the like) fails closed.
- **A vetted read-only command runs without asking.** Under `ask` and
  `accept-edits` a `shell` call whose every part only reads (`ls -la`, `cat`,
  `git status`, a pipeline of such commands) no longer puts a question to the
  operator. The set is decided by the same reading `--deny` uses, so a write, a
  substitution, a wrapper, an environment assignment, a path or an unknown
  program still asks. A path outside the workspace or a private file, a
  `$VAR` or `~` expansion or a glob, a recursive grep, or git in a repository
  whose configuration names a program still asks too; `--deny` still refuses
  first, and `[permissions] read_only_commands = false` turns the set off.
- `run_command` in `[tools] allow` is a one-release alias of `shell`, and a
  `command:<program>` grant keeps authorising that program through `shell`.
- Deleting a session also removes its finished job; `saya job list` hides
  session-owned jobs (`--all` shows them).
- **A lighter `/start` in a session.** `/start <task>` generates the id (state
  `--id <id>` to choose one) and, with no `--write`, may edit the whole
  workspace, like `saya -p`; an explicit `--write` narrows it. The task is the
  whole remaining text with the flags removed, and the session names the id it
  chose.
- **A message is the default.** The TUI placeholder and welcome invite a plain
  message ("Ask a question or describe a change"); `/start` for long or
  background work is listed in `/help`.
- Choosing a saved session from `/sessions` or `/resume` resumes it in the
  full-screen UI.

### Fixed

- **A transient provider failure is retried, not fatal.** A request whose
  connection dies before a response, or a gateway answer that outlives the
  provider's own retry schedule, is re-sent under the configured backoff
  instead of ending the job on its first attempt. A stream that a gateway
  keeps alive but never feeds is cut after the two-minute content window and
  retried rather than spending a continuation.
- The Linux runner sandbox allows `/dev/null`, so background shell commands
  (`cmd &`) and `>/dev/null` redirections no longer fail with a permission
  error.
- The "knowledge supplied" line is shown again in chat, the last SQL query is
  carried into the next turn, and the session prompt states the workspace root
  again.
- A turn the engine refuses before sending anything (the context window is
  too small) is reported as a budget stop, not as an answer.
- A full disk or unwritable diagnostics directory no longer fails a job; the
  job records one "diagnostics incomplete" event and finishes.

## 0.5.0 — 2026-11-13

### Highlights

- **Jobs.** `saya start` runs a job in a folder or a managed checkout;
  `saya follow-up` adds work; `saya job` lists, shows, reviews, applies,
  resumes, rewinds, or reconciles it.
- **One-shot mode.** `saya -p "<task>"` runs one headless job and exits with a
  result code; `--format json` and `ndjson` make it scriptable.
- **Edits land where you work.** A Git folder is edited in place by default,
  with before-images, a baseline undo, and a changed-path report; `--managed`
  asks for an isolated checkout.
- **A shell for the agent.** The session, `saya run`, and jobs can run commands
  on the host or in the sandbox, including long builds in the background.
- **Control.** Four permission modes, `[permissions] allow`/`deny` command
  rules, one `--tools` list, and plan-first jobs.
- **Extensions.** MCP servers, hooks, web search and fetch, helper agents,
  images, notebooks, and your own markdown slash commands.
- **Saved work.** `saya demo`, guided `saya setup`, saved investigations with
  typed parameters, `/report`, and portable contracts with dbt import.
- **Continuity.** A versioned session continuation, `/notes`, `/rotate`,
  `/sessions`, project preferences, and `/recovery`.

### Known limitations

- **Windows has no OS sandbox.** Jobs run on Windows, but every command they
  run is a host command: the header and `saya doctor` report
  `host:unsandboxed`, and a command runs only through the same approval policy
  as any other host command. Confined runner extensions refuse where the
  platform proves no sandbox, and the managed Node runtime is supported only
  on arm64 macOS and arm64 Linux; each refuses with a clear error where it is
  unsupported.

### Breaking changes

- `[jobs] wall_clock_seconds`, `tokens_per_endpoint`, `turns`, and `tool_calls`
  moved to `[limits.run]`; `[jobs.fetch]` stays. Rewrite the keys.
- `[ai] investigation_max_logical_answering_requests`,
  `investigation_max_requested_tool_calls`, `investigation_max_elapsed_seconds`,
  and `investigation_max_known_reported_tokens` moved to `[limits.session]` as
  `requests`, `tool_calls`, `elapsed_seconds`, and `known_tokens`. `[limits.ask]`
  may state its own values. Rewrite the keys.
- `[jobs.runner]` and `[jobs.interpreter]` are gone. Move `program_dir` to
  `[job] program_dir` and use the `shell` tool for commands; `allow` and
  `timeout_seconds` have no replacement.
- `[run] max_iterations` is gone. Use `limits.run.turns`; `SAYA_MAX_ITERATIONS`
  is no longer read.
- `--allow runner:<program>`, `--allow interpreter:<program>`, and
  `--allow scratch` are usage errors. Use `shell`; drop `scratch`.
- Workspace tools are `read`, `list`, `glob`, `grep`, `write`, `edit`, and
  `delete`; the old `workspace_*` names are unknown tools.
- A Git repository is edited in place by default. Scripts that need an owned
  checkout must pass `--managed` or set `[job] root_mode = "managed"`.
- `ConfigError`, `AgentError`, `ToolError`, and `CancellationReason` are
  `#[non_exhaustive]`: add a wildcard arm to matches in another crate.

### Added

- **Native jobs.** `saya start <id> <task>`, `saya follow-up <id> …`, and
  `saya job <verb>` (`list`, `show`, `events`, `resume`, `review`, `apply`,
  `rewind`, `worktrees`, `doctor`, `export`, `notes`, `reconcile`, and the
  rest) run and manage durable jobs. The session has `/start`, `/follow-up`,
  `/job`, `/approve`, `/deny`, `/message`, `/pause`, `/continue`, and
  `/cancel-child`.
- **The `-p/--print` one-shot.** `saya -p "<task>"` runs one headless job in
  the current directory and exits 0 completed, 2 usage or consent refusal,
  5 failed, 6 paused, or 130 cancelled. `-p -` reads the task from stdin
  (16 KiB). `--write`, `--job-id`, `--max-turns`, and `--max-budget-usd` shape
  the job; `--format json` prints one result object and `--format ndjson`
  streams agent events. An edit-capable `-p` with no `--write` may edit the
  whole workspace; an explicit `--write` narrows it.
- **Shared one-shot consent.** Under `accept-edits` or `bypass`, `saya start`
  and the TUI `/start` panel need no `--approve`, and an empty `--write` scope
  means the current folder. `saya job resume` answers with the same result
  object and exit code as `saya -p`.
- **In-place jobs by default.** `saya start` edits a Git working tree in place
  unless `--managed` or `[job] root_mode = "managed"` asks for a checkout.
  `--in-place` forces the folder, and `follow-up` follows the job's record.
  A managed start that cannot use a checkout falls back in place with a stated
  reason in `managed_fallback`.
- **In-place write scope and undo.** A write job records bounded before-images
  (4,096 paths, 8 MiB per file, 512 MiB total); `saya job rewind <job> --baseline`
  restores them and removes what the job created. A non-`-p` write
  job with no stated scope is refused. `saya job review` reports tool changes
  and `shell_changes` separately, and marks a change its journal does not
  account for as `foreign_changes`; rewind leaves that path unless `--force`
  is passed. `saya job apply` finalizes in place and refuses a folder changed
  since review.
- **Managed checkouts.** A job can still use an owned checkout with explicit
  review and apply-back; `saya job worktrees` lists them, and review reports
  ignored paths, nested repositories, and truncated change sets.
- **Plan-first jobs.** `saya start --plan` and session `plan` mode advertise
  read tools and `submit_plan` until you approve the plan; approval opens the
  write tools.
- **Checkpoints and rewind.** `saya job rewind <job>` lists checkpoints and
  `--to <turn>` restores one; the model has a `rewind` tool over the same store.
- **The `shell` tool.** The session, `saya run` steps, and jobs run commands on
  the host under the approval rules or in the sandbox (`sandbox: true`), and
  can start a background command and read or kill it. A foreground command
  defaults to a 120 s timeout (up to 600 s) and moves to the background when it
  expires. The fifth live background run is refused, naming `shell_kill`.
- **Permission modes.** `ask`, `accept-edits`, `plan`, and `bypass`, switched by
  `/mode`, Shift+Tab, or `--permission-mode`; `[permissions] allow_bypass` is
  required for `bypass`.
- **Command permission rules.** `[permissions] allow` and `deny` state command
  prefixes, evaluated segment by segment for compound commands; a deny rule
  refuses in every mode, including `bypass`. A command with a substitution,
  heredoc, unbalanced quotes, redirection, background `&`, or leading
  environment assignment is never auto-allowed. `--allow-command` and
  `--deny-command` state the same rules at launch. The rules are trusted-layer
  only.
- **One tool allow list.** `--tools name,…` or `[tools] allow` narrows the
  model tools on the session, `saya ask`, `saya run`, and jobs with helpers.
  The list only removes tools.
- **Helper agents.** `[agents.<name>]` declares a helper type with a role, write
  access, and an optional model; `--agents-max-children` and
  `--agents-max-concurrent-model-requests` set the two bounds.
- **MCP.** `[mcp_servers.<name>]` starts a stdio server whose tools appear as
  `mcp__<server>__<tool>`. `saya mcp serve` exposes `list_profiles`, `schema`,
  and `contracts`, plus `query` and `investigation_run` only when data sharing
  is allowed; its profile allowlist is fixed at startup.
- **Hooks.** `[hooks]` runs commands before and after a tool call, at turn end,
  and at `session_start`, `session_end`, and `permission_request`. A
  `pre_tool_use` exit 2 blocks the call; a `permission_request` exit 2 denies
  and exit 0 falls through to the normal prompt.
- **Built-in `/commit` and `/pr`.** Both are ordinary command prompts; a user
  or repository command with the same name replaces them, and `/help` states
  the precedence.
- **Web search and fetch.** `[web_search]` configures a search backend, and
  jobs gain `web_search` and `web_fetch`.
- **Richer file tools.** `read` numbers every line (up to 2,000), returns
  images, and shows notebook cells; `notebook_edit` changes one cell. `grep`
  gains output modes, context, language types, multiline matching, and a cap;
  `edit` gains `replace_all`; `glob` sorts newest-first. A whole-file `write`
  is capped at 1 MiB.
- **Bigger bounded results.** A `shell` command may be 64 KiB (was 8 KiB), a
  `read` retains 256 KiB (was 64 KiB), and shell output entering the model is
  capped at 30,000 characters with both ends kept and the rest saved to a
  private spool the job can read.
- **Instructions and preferences.** `AGENTS.md` files from the workspace root
  down to the working directory and a personal `instructions.md` ride each
  request as labelled, untrusted guidance (32 KiB project, 16 KiB personal,
  64 nested files, symlinks refused); `/context` shows what loaded.
  `saya preferences add|list|edit|forget` stores confirmed per-worktree notes.
- **Sessions.** A saved session carries an optional versioned continuation;
  `/notes` sets your notes on the summary, `/rotate` continues in a smaller
  successor, and `saya sessions list|delete` manages saved sessions.
- **`/recovery`.** Opt-in per session, it records the previous bytes of file
  edits and restores one only while the file is still that edit's result.
- **`saya demo`.** Builds a deterministic synthetic SQLite database of
  customers, orders, and contacts and opens it read-only; no provider is
  needed. `--reset` rebuilds it, `SAYA_DEMO_DIR` moves it, and the first screen
  offers it when no database is configured.
- **`saya setup` and `/setup`.** A guided flow drafts a provider and a database
  profile, shows the exact TOML, probes the database (and, with consent, the
  provider), then writes on confirm. It covers SQLite, PostgreSQL, MySQL,
  Snowflake, ClickHouse, and BigQuery; probes run one at a time (15 s each,
  120 s for Snowflake browser SSO); secrets are requested as environment
  variable names only. Writes are atomic, backups are private, and an
  interrupted commit leaves a recovery marker.
- **Saved investigations.** `saya investigation save|list|show|edit|run|export|import|delete`
  stores one bounded read-only query per JSON document (500-document cap,
  128 KiB import). Saving validates the SQL but never runs it. Replay needs no
  provider, resolves only an explicit or stored binding, and refuses a stale
  review until `--revalidate`. `/investigation` and the TUI picker use the same
  operations; a TUI replay runs in the background and Esc detaches it.
- **Typed parameters.** `--param-spec name:type[:required]` declares `:name`
  placeholders and `--param name=value` binds them; values are never stored.
  PostgreSQL, MySQL, SQLite, and BigQuery bind natively; Snowflake needs
  keypair auth, and ClickHouse refuses parameterised SQL.
- **Captured answers.** A successful result carries a provenance line and is
  captured in memory for the session (up to 32 MiB). `/export --snapshot`
  writes the captured result without querying; `/export --refresh` re-runs the
  query; `/report` writes a neutralised Markdown report (at most 100 rows,
  2 MiB). Agent captures are limited to the rows the model saw and are labelled.
- **Portable context.** `saya contracts export|import` moves Active claims as a
  `saya.context` document; import files them Pending for review.
  `contracts import-dbt` reads a dbt manifest (schema v10–v12, 32 MiB, 5,000
  nodes) and imports node and column descriptions plus `relationships` tests.
- **Clarification.** The agent may ask one focused question instead of guessing;
  `saya ask` exits 6 with a `clarification_needed` event.
- **Config inspection.** `saya config doctor --task query|ai|coding` reports one
  task's readiness, `config show --explain` names the layer that supplied each
  setting, and `/reload` applies configuration changes between turns.
- **Managed runtimes.** `saya runtime install-node`, `install-deps`, and
  `check-node` install and use a pinned Node runtime; each needs `--yes`.
- **Job reporting.** `saya job show`, `saya job export`, and the `saya start`
  result report provider usage, the progress object, the outcome, changed
  paths, and readiness.
- **`--verbose` diagnostics.** A fixed `saya local metrics` section is printed
  to stderr after a settled turn; stdout and the exit code never change.
- **Sandbox toolchain.** A sandboxed command reaches the host's resolved
  `cargo`, `rustc`, `rustup`, `node`, `npm`, `npx`, `python3`, `pip3`, `go`,
  `uv`, and `make` (at most 16 directories), read-only and executable.
- **Ordinary repositories snapshot.** A tracked credential-shaped path is
  included with a `sensitive_tracked_included` warning instead of refusing the
  job, and relative in-repository symlinks are snapshotted and carried through
  apply-back. A Git job's proposal lists the untracked sensitive paths it omits
  (`omitted_sensitive`, bounded to 64 paths) with the full count.
- **Provider attribution.** Every request identifies Saya with a
  `User-Agent`; the OpenRouter endpoint also receives app-attribution headers,
  and `[ai] app_attribution = false` opts out. No other host receives them.
- **Doctor and Git compatibility.** `saya job doctor` separates optional items
  from blocked ones. Git 2.34 and newer is supported; older Git is refused with
  the found and minimum versions.
- **Background completions are announced.** An exit notice is appended to the
  next request; a headless job waits for a live run instead of polling, and a
  repeated silent read of one run waits 30 s, then 60 s, then 120 s.
- **Tool digest trail.** When compaction evicts tool results, the digest records
  paths and counts only — `read`, `wrote`, `edited`, `deleted` — never content.
- **Budget flags and progress limits.** `--coding-max-*` flags set the job
  ceilings; `[limits.job]` stops a job on lack of progress (`no_progress_turns`
  default 8, `repeat_limit` default 3) and keeps runaway backstops (2,000
  requests, 6,000 attempts, 10,000 tool calls, 7 days). `wall_clock_seconds`
  is unset by default, and `budget_mode = "uncapped"` removes the backstops.

### Changed

- **Help and wording.** Every global flag's `--help` text is one line, with
  detail in `docs/commands.md`. User- and model-facing text says "job" rather
  than code-specific wording.
- **Provider retries.** The default schedule is 500, 1000, 2000, 4000, 8000,
  16000, 30000, 30000 ms, each jittered; `[ai] retry_delays_ms` overrides it.
  A request is retried only on 429, 5xx, or a connection failure, never after
  the stream delivered content. A stream with no text, reasoning, or tool-call
  delta for 120 s is aborted and retried. Retries skip a 30 s reserve and are
  clamped to the job's remaining wall clock.
- **One request has a total deadline.** `[ai] request_timeout_seconds`
  (default 600 s) bounds each request; on expiry the partial reply is kept.
- **Context follows the window.** When `[ai] context_byte_budget` is unset and
  the window is known, it is four bytes per token times 90%, clamped to
  256 KiB–4 MiB. Compaction triggers at `compaction_trigger_percent` (default
  50) of the window.
- **Progress means material change.** A repeated inspection, a zero-match
  search, and a command that wrote nothing and succeeded are idle. A ranged
  read or a changed result is progress. Consecutive idle calls count against
  `limits.job.no_progress_turns`.
- **`shell_output` waits inside the call.** The first read of an id answers at
  once; a repeated silent read waits 30 s, then 60 s, then 120 s, clamped to
  the job's clock. `wait_ms` is gone.
- **Reasoning.** With no `reasoning_effort`, Anthropic routine turns use
  adaptive thinking with low effort; `high` is chosen only for the first
  request and the first after a diagnostic failure, and a second consecutive
  failure asks for `medium`. Signed thinking is replayed to the Anthropic
  route.
- **Edit and write results show the change.** An `edit` result carries the
  changed lines with context (`changed_excerpt`); a `write` result carries a
  numbered head. Read-only calls in one turn run concurrently (at most four).
- **Start is faster.** The working tree is inventoried once, checkout
  verification is reused, a headless start prepares no unused candidate, and
  the sandbox probe no longer blocks the first model request.
- **Long commands no longer stop a healthy job.** A background read that shows
  new output or a status change counts as progress; a silent poll does not
  advance the no-progress guard.
- **A generic system prompt.** The fixed prefix now begins `You are an agent
  working in this workspace.`
- **Outcomes are explicit.** A run that ends with the model's final answer is
  `completed`; a guard stop is `paused` and names its reason. A job no longer
  stops at the retired 80-request, 300-tool-call, 1,200-second, or 400k-token
  defaults.
- **`saya run` uses `shell`.** Steps run commands with the `shell` tool; the
  `runner:` and `interpreter:` scopes are gone.
- **`/export` no longer overwrites silently.** An existing destination is
  refused unless `--overwrite` is passed; writes are atomic.
- **Leaner tool descriptions.** Job surfaces advertise leaner descriptions and
  withhold tools until they are allowed or needed.
- **File analysis routes through the shell.** When a workspace holds CSV, TSV,
  Parquet, NDJSON, JSONL, or DuckDB files and the `duckdb` CLI is on `PATH`,
  the prompt routes them through `duckdb -readonly -json -c "<SQL>"` with a
  `LIMIT`.

### Fixed

- **In-place helpers.** A helper of an in-place job works in the same folder
  under the root's lease, and its edits are covered by `show`, `review`, and
  `rewind`.
- **Managed review skips Git-ignored paths.** One bounded Git listing replaces
  thousands of additions; nested repositories and special files are reported as
  not included.
- **A spent job clock reports a timeout, not a provider failure**, including
  mid-stream.
- **Stream cuts have their own consecutive bound** and no longer spend the
  output-truncation allowance; a completed reply resets it.
- **Reasoning effort reads exits correctly.** Exit 1 from `grep`, `rg`, `diff`,
  `test`, or `[` is an ordinary "no"; a compile or collection failure is
  diagnostic.
- **The request prefix is append-only across turns.** Earlier reasoning and the
  session task note are no longer cleared, so the provider's prompt cache keeps
  hitting.
- **A batched `edit` or `write` no longer refuses when the only change is this
  run's own earlier edit**; a change by anyone else still refuses.
- **A stale `expected_digest` still applies when the anchor resolves** exactly
  once (or with `replace_all`) against the current content, with a note that
  the file changed since it was read; zero or several matches still refuse.
- **A write outside the job's scope names up to eight paths it may write** and
  says the job can still finish inside them or report what it needs.
- **A deferred or finished headless job says "changes are in the workspace; run
  `saya job review <id>`"** instead of claiming the owner will prepare a
  candidate.
- **Workspace file tools accept absolute paths under the root**; a path outside
  it is refused, naming the root.
- **A literal `grep` with no matches says to pass `regex: true`** when the
  pattern holds metacharacters; `glob` and `grep` advertise `type`, and `grep`
  advertises `multiline` and `head_limit`.
- **A zero-match `edit` names up to three nearby regions.**
- **A successful shell view is a read witness** (`cat`, `head`, `tail`,
  `sed -n`, `nl`), so a later `edit` without `expected_digest` is admitted.
- **An in-place job removes its empty `.saya` scratch directory** at job end.
- **A read-only job advertises `read`, `glob`, and `grep` over its folder.**
- **A provider request with no tools omits the `tools` field.**
- **A Git failure names its first stderr line**, redacted and bounded, with a
  remedy.
- **Git 2.34–2.44 works.** Saya probes Git once, uses `--no-lazy-fetch` on
  2.45+, and falls back to newline-terminated `git worktree list --porcelain`
  below 2.36.
- **A headless `shell` call that cannot ask runs in the sandbox and says so**;
  a refusal names `--approval-mode bypass` as the way to a host shell.
- **A stream cut after content continues once** within a bounded allowance.
- **`saya runtime check-node` accepts an ordinary Git root** and ignores its
  root `.git` metadata.
- **The tool journal records every call** — name, status, duration, bounded
  arguments — even after the result-body budget is spent.
- **A crash around a checkpoint no longer looks like a committed edit.**
- **Instruction projection stays sound** when redaction grows a source past
  its measured budget, and a missing instruction directory is treated as absent.
- **`saya sessions delete` clears a tombstone-only leftover.**
- **Headless launch grants make their tools usable**: `workspace-write`,
  `fetch:<scheme>+<host>`, `command:<program>`, and `sql:<connection>` un-hide
  the matching family under `--approval-mode ask` with no prompt surface, and
  every call is still judged on its own arguments.
- **`[ui] theme` is honoured**, and `--no-color` resolves through normal
  configuration with its source attributed correctly.
- **A download no longer overwrites an existing destination**; pass
  `expected_digest` to replace it.
- **A `Stop` hook runs when a helper finishes and when a `saya run` step's loop
  ends.**

### Removed

- **The DuckDB connector and dialect.** A profile with `type = "duckdb"` fails
  with a message naming the profile and pointing at the `duckdb` CLI or another
  supported database.
- **The `scratch` run scope**, `--allow scratch`, and `/allow scratch`; the
  token is now an unknown scope.
- **The `run_program` model tool**; `shell` replaces it.
- **The `render_chart` model tool**; the `/chart` slash command replaces it.
- **The `scratch_sql` and `scratch_import` tools** and the scratch database
  behind them.

### Security

- **Host shells do not inherit Saya's secrets.** A command run outside the
  sandbox has every configured provider and database secret name removed from
  its environment, plus `SAYA_API_KEY` and every `SAYA_*` name; resolved secret
  values are scrubbed from the captured output.
- **The sandbox stays closed.** A sandboxed command gets read-only toolchain
  directories but never `$HOME`, Saya's state root, `.ssh`, `.aws`, `.gnupg`,
  `.config`, or `.docker`; network stays off and writes stay inside the
  checkout.
- **Sensitive-path matching follows real credential shapes.** The snapshot and
  in-place predicates share one list: `.aws`, `.ssh`, `.azure`, `.gnupg`,
  `.kube`, and `.saya` directories; `.env`, `.env.*`, `.netrc`, `.npmrc`,
  `.pypirc`, `credentials.json`, `id_rsa`, `id_ed25519`, and the `.pem`,
  `.key`, `.p12`, and `.pfx` extensions. Names that merely contain `secret` or
  `credentials`, and files under a generic `.config` or `.docker` directory,
  are ordinary content again.
- **Symlinks are validated by case-folded, NFC-normalized path.** A chain that
  reaches an escaping link through a case or Unicode variant is refused at
  snapshot, materialization, delta, apply-back, and the in-place plan; a chain
  is bounded at 40 hops, and a symlink added, retargeted, or deleted by a job
  is refused in apply-back with the path named.
- **Untracked secrets are omitted** from a snapshot; a tracked credential-shaped
  path is included only with a visible warning.
- **Saved SQL and context refuse credential-shaped content** rather than
  redacting it, because they keep SQL semantics exactly. Investigation import
  validates the whole document, and contract import files claims Pending — a
  file's approval is never authority.
- **Command rules are trusted-layer only.** A project's `.saya/config.toml`
  cannot set `[permissions]`, and a deny rule refuses in every mode, including
  `bypass`.
- **The read-only SQL boundary is unchanged.** Every query — direct, agent,
  investigation replay, MCP, or job — crosses the same safety gate and row,
  byte, and time bounds.

## 0.4.1 — 2026-09-25

### Added

**A `runner:<program>` grant with no runner to use it now says so.** Seeding
`runner:<program>` — at launch with `--allow`, or mid-session with
`/allow` — when this session composed no runner, or a composed runner's
`[jobs.runner] allow` does not carry the program, is a usage error (U8: a
grant the composition cannot honour seeds nothing) naming the gap and the
fallback: host commands still run, they just ask for approval.

**`scratch_import` stages one contained workspace CSV into scratch.** The
scratch grant now admits a bounded CSV import where a workspace is bound:
one regular, contained file up to 32 MiB; up to 500,000 rows and 512 VARCHAR
columns; fields up to 64 KiB. Quoted RFC 4180 CSV is parsed by the harness,
then inserted transactionally, so a failed import never creates or replaces a
table. DuckDB external access remains locked off; `read_csv` remains refused.

**Post-turn extraction disables itself after two consecutive misses.** A
session's extraction is a **miss** when the reply is cut off at the
output-token limit or the transport stalls or times out; every other
outcome — success, a parse failure, a non-JSON reply, an HTTP error, an
ingest failure — resets the count. On the second consecutive miss, learning
is disabled for the rest of the session: from the next turn on no
extraction request is made at all, and the turn whose miss tripped it says
so once (`AgentEvent::KnowledgeLearningDisabled`, rendered on every surface
— text, TUI, ndjson): "memory: learning disabled for this session —
extraction with `<model>` was cut off or stalled `<misses>` times in a row.
Recall still works; `/remember` still stores a rule." The breaker lives in
the session, not persisted — a new or resumed session always starts
enabled; the one-shot `saya ask` path and each candidate attempt get a
fresh breaker per call, which can never trip within one turn.

**Headless runs on the same approval engine (U4).** The run's per-call
decider is the same `SessionPolicy` a session consults, frozen: seeded from
the run's `--allow` tokens, unable to prompt, unable to accumulate. An
`ask`-mode call the seeds do not cover denies with the engine's own reason —
"cannot prompt: a headless run's approval is its `--allow` scopes" — instead
of a bare refusal, and `record` refuses on the frozen policy, so a headless
session grant is impossible by construction, not merely unused.

- **`sql:<connection>` gates a run now.** The refusal entry left the
  grammar's `NOT_YET_WIRED` list: the stated token seeds the frozen decider,
  so under `--approval-mode ask` the read-shaped SQL tools' calls naming
  that connection run without asking, on the connection it names only. The
  token builds no plan capability; the run's `PlanApproved` journal payload
  carries it, so a resume re-derives the grant from the journal — never from
  an editable file. Run behaviour for every pre-existing scope is
  byte-identical (the pinned run suites pass unmodified).
- **`/run --seed-grants <tail…>`.** The slash adapter's one word: the
  session's grants are filtered through the run's own parser — accepted
  tokens join the child's `--allow`, refused ones are named to the user
  before the child's stream begins, never silently dropped. The child's
  parser stays the authority on everything it receives.
- **`/grants` states the mode first under bypass.** "mode bypass: every call
  runs without asking; grants are not consulted" precedes the listing — a
  token count alone read as "nothing runs" when the truth is that everything
  does.
- **The scope refusal's tail names its surface.** A run re-runs the command
  without the scope (exact bytes unchanged); a slash command has nothing to
  re-run — `/allow` is re-issued without the token.

**The fourth approval mode: `bypass` (sessions).** `--approval-mode bypass`
(or `/approvals bypass`) runs every tool call without asking — one typed,
global, informed consent, given once at the flag instead of once per call,
in the mode's own word (never "yolo", "danger", or a softened "auto"). It is
a consent transformation, not a containment transformation: the SQL safety
layer, the sandbox, the placement guard, the probe, the allowlists, and every
bound are untouched, and a run never takes bypass (`saya run --approval-mode
bypass` refuses at start — a run's approval is its `--allow` scopes).

- **Honest advertisement.** Under bypass the session advertises the
  write-shaped tools whether or not a prompt surface exists — a piped REPL
  runs under bypass too, which is the point of the demo surface. The
  advertised-but-unusable anti-pattern cannot return: bypass's advertised
  tools are usable, because the engine resolves `Allow`.
- **The activation line.** At launch, at `/approvals bypass`, and again on a
  resume, the session prints the mode's own words: what bypass does, what
  still applies, the none-staged sentence (nothing stages interpreters), and
  — where the host did not prove — "run_program is unavailable: the sandbox
  probe did not prove this host", said under every mode on the startup
  notice.
- **The interpreter door (retired in 0.5.0).** `[jobs.interpreter]` and the
  `interpreter:` scope were removed with `run_program`; nothing stages an
  interpreter, and interpreter calls keep the family refusal.
- **The red indicator.** The status bar and the headless status line render
  `approval:bypass` in `danger()` red; the colour map carries an explicit
  bypass arm, and a parity test closes the catch-all hole that would have
  greyed a fourth variant silently.
- `/approvals ask` leaves bypass mid-session (effective for turns started
  after the change); grants made before the toggle ride it and are consulted
  again under `ask` — bypass consults no grant and records none. A bypass
  session's nested `/run` forwards no approval mode to the child, which
  states its own scopes or takes the run default (read-only).

**`saya run` — headless, resumable, budgeted runs.** A run takes a goal, proposes a
plan, and executes it step by step without a person at the keyboard, and a
long run that is interrupted picks up where it stopped instead of starting over.

- **Resume.** Every lifecycle event is journalled before it is mirrored to the
  store, so a run that dies resumes at its first incomplete step. A step that
  was mid-flight restarts from its beginning rather than pretending to resume
  inside an episode whose tool calls cannot be replayed. A crash that leaves a
  torn final line is repaired before the first append, because appending after
  a fragment produces a complete-looking line that parses as nothing.
- **Scopes are approved once, with the plan** — not per tool call, which is what
  makes a long run usable. A headless run states its scopes with `--allow` or
  refuses to start; `--allow none` states the empty scope set — a deliberately
  read-only run, with the episode's per-tool-call approval at its read-only
  default. A plan asking for a capability the run does not hold is rejected,
  naming the step and the missing scopes. There is no mid-run revision flow:
  a resume replays the bound plan exactly as persisted, without re-validating
  it against the run's scopes.
  **Today exactly one scope binds: `workspace-write`.** `scratch`, `fetch:`,
  `runner:` and `endpoint:` parse and are then *refused*, because no tool in a
  run's universe consumes them yet — see `docs/commands.md`.
- **Budgets pause rather than stop.** Wall-clock and token ceilings pause the
  run (exit `6`, resumable); turns and tool-calls bound each episode. Budgets
  come from `[jobs]` and `--budget`, never from the environment, so a run is
  reproducible from its spec and config. Every episode calls the single
  `orchestrator` endpoint, so `tokens.orchestrator` is the only token ceiling
  a run accepts: a `tokens.<role>` key naming another role — from `--budget`
  or a leftover `[jobs]` entry — is refused at start rather than silently
  capping the run.
- **Exit codes gain `6`** — paused and resumable. The previous scheme had no
  class for incomplete-but-not-failed, so a paused run would have exited `0`.
- `saya run list | show | log | resume | cancel`, `/run`, `/runs` and
  `/run cancel`, and an NDJSON wire that is the run journal's own observer, so
  the stream cannot drift from the durable record.

**Workspace tools.** `workspace_read`, `workspace_list`, `workspace_write`,
`workspace_edit`, `glob` and `grep`, all through one containment seam: arguments validated before
any filesystem call, symlinks refused at every component, no-follow opens with a
post-open identity check, atomic `0600` writes that are never executable.
`grep` reports what it *skipped* alongside its matches, because a capped search
rendered as empty reads as proof of absence.

**A run-scoped scratch database** (ADR 0003) — the first writable SQL in the
product, and deliberately not reachable through any `DatabaseConnector`. SQL
against user-registered databases stays read-only by construction: the gate
takes no mode and no permit, and the scratch writer is a different type with its
own validator that never enters the connection registry.

**Fetch.** `http_fetch` and `http_download` behind an egress policy: HTTPS only,
private and link-local address ranges refused, destinations declared then
approved, redirects re-judged per hop, and every DNS-resolved address checked
before connecting. Fetched content reaches the model only as an escaped context
block. Downloads are resumable by digest and bounded by a run budget.

**Config.** `[[ai.endpoints]]` binds roles to named endpoints, with per-endpoint
`base_url` and `api_key` on the trust boundary — a project-layer config cannot
add an endpoint or retarget one without `--trust-project-config`.
`[limits.run]` declares default run budgets.

### Fixed

**Session history orders close saves correctly.** Listing and pagination now
compare full filesystem modification timestamps, while the displayed time
retains millisecond precision. Sessions saved within the same millisecond no
longer reverse order because their IDs differ.

**Launch `--allow` seeded only `command:` tokens — every other scope was a
silent no-op.** `session_loop.rs` fed the shared grammar-then-composition
gate (`seed_launch_allow`, the same one `/allow` uses) a pre-filtered copy
of the launch's `--allow` tokens holding only `command:` seeds; a token of
any other shape (`workspace-write`, `scratch`, `fetch:…`, `sql:…`,
`runner:…`, `interpreter:…`) never reached either check, so it neither
seeded nor refused — it just vanished, with the session starting normally
as if nothing had been stated. Every launch seed now goes through the one
gate `/allow` uses: honoured when the composition carries it, a launch
usage error with its own reason when it does not (the same reason `/allow`
gives), never silently dropped.

**A grant offer named a capability the composition could not carry (U8).**
The `[s]` answer offered `interpreter:<program>` for any interpreter-shaped
call — with `[jobs.interpreter]` empty (the default) the fact line said
"refused by name" while the answers line below offered the grant; pressing
it recorded a dead token that pre-answered every later identical ask into
the same refusal, with no further prompt, for the rest of the session. The
suggester now consults the session's composed doors — a token is offered
only for a program the composed `[jobs.runner]`/`[jobs.interpreter]` allow
carries, a workspace root, scratch, or fetch member that exists — and the
prompt falls back to its two answers when nothing is carried. `/allow`
refuses a token the composition cannot carry, with its reason, in the
surface-aware refusal register. The headless run's frozen decider is
composed from the run's own scopes and wiring, so a `--allow` seed still
pre-answers exactly what it always did.

**A `--allow none` run's resume re-granted from the edited `spec.json`
(U8).** The empty `PlanApproved` payload was indistinguishable from a
journal written before the payload field existed, so the none run took the
pre-field spec fallback. The payload is now `Option<Vec<String>>`: the
field-less line stays "scopes unstated" (the documented back-compat
fallback, unchanged), and `"scopes":[]` is the stated empty approval — a
none run's resume re-grants exactly nothing, whatever the file says.

**The session's process-fork fact was macOS's, stated on every platform
(U8).** "Children an interpreter spawns are refused by the sandbox" is the
macOS Seatbelt measurement; on Linux nothing in the Landlock + namespace
confinement restricts fork, so the warning told the user children are
refused while they ran. The clause is now the running platform's own: on
Linux it says children run, under the same bounds as the interpreter.

**`--approval-mode read-only` auto-approved every gated tool.** The decider
returned true by construction, so a side-effecting tool would have run without
asking. It now reads the tool's declared effect. This was harmless only while
every tool was read-only; it is fixed before the first one that is not.

**A resumed session ignored an explicit `--approval-mode`.** The persisted value
won, so a deliberate attempt to tighten approval on resume was discarded.

**Redaction ran before disk but not before the model.** Scrubbing now happens at
the context boundary, closing a channel that writing-time redaction never
covered.

**Charts wrote unredacted query rows to a temp file nobody removed**, and the
`0600` tightening was unix-only, so on Windows the file was world-readable.

**A dropped provider stream lost the run** instead of retrying at the turn
boundary, and a failed salvage call discarded the work it was salvaging.

**A redacted tool result read like corruption, and "fixing" it destroyed the
secret.** A masked tool result now carries a note naming how many
secret-shaped values were replaced, and `workspace_write`/`workspace_edit`
refuse a write that would add `[redacted]` occurrences beyond what the file
already holds on disk — the model can no longer copy the placeholder back
over the real value.

### Added — earlier in this cycle

- **A release now fails — loudly — when the Homebrew tap does not serve it.**
  The 0.4.0 release looked complete while `brew install` kept serving 0.3.2 for
  a month: the tap-bump job failed one second in on an expired
  `HOMEBREW_TAP_TOKEN`, and nothing a person actually looks at noticed. A new
  `verify-tap` release job runs after the bump and checks the public tap
  token-free via `scripts/check-homebrew-tap.sh` — the check must not need the
  tap token, because a check gated on that token could never detect the token
  being broken, which is the failure it exists to catch. It runs on the bump's
  success *and* failure, reads the tap anonymously, and fails the release with a
  message naming the served and expected versions when they disagree. When the
  token is deliberately unset (the documented bump no-op), staleness downgrades
  to a `::warning` instead of a failure, so a channel that was opted out of
  never blocks a release. A network failure during the check fails with "could
  not run" (a distinct exit code), never as staleness, so infrastructure noise
  does not train people to ignore the check.

- **saya now knows how large a model's context window is.** Until now the only
  bound on a conversation was `[ai] context_byte_budget`, a configured byte
  ceiling with no relation to any model, so `glm-5.2` and a 32K-token local
  model were treated identically and saya could not tell a 1M-token model from
  a 32K-token one. A small built-in table maps published model names — GLM,
  GPT, Claude, Gemini, and the common Ollama families, each entry carrying its
  vendor source — to their documented window in tokens. The lookup is
  exact-match and honest about what it does not know: a gateway-served model the
  table has never heard of stays unknown rather than guessed at, because a wrong
  window would either refuse work that would have succeeded or promise headroom
  that does not exist. A new `[ai] context_window_tokens` setting declares the
  window for a model the table will never list (a private gateway's own naming),
  and a declared value wins over the table. Nothing blocks or truncates on the
  answer yet — knowing a window and acting on it are separate changes.

- **`saya ask --format ndjson` now reports token and cache usage.** The stream
  gains a `usage` event carrying the token counts the provider reported for a
  call — one event per provider call, labelled `call: "answer"` for the
  answering rounds and `call: "extraction"` for the post-turn learning call,
  which is billed separately. A consumer reading the stream can now compute a
  cache hit rate (`Σcached / Σinput` over the answering calls) without
  hand-probing the gateway; previously a long run produced no usage
  data at all. Nothing else about the stream changes: no existing field is
  renamed or restructured, and a provider that reports no usage emits no `usage`
  event — absence means "unknown", not zero, and an unreported cache figure
  serialises as `null` where a reported zero serialises as `0`.

### Changed

- **Post-turn extraction has no wall-clock ceiling.** The 25-second
  `EXTRACTION_TIMEOUT` that wrapped the post-turn structured-extraction call
  is gone — a deliberate departure from AGENTS.md's "bound untrusted work —
  time" rule for this one path. A slow model may now take as long as it
  needs; the call is bounded only by the provider transport's own limits
  (the per-attempt connect timeout, the per-chunk stream idle timeout, the
  output-token ceiling, bounded retries). In its place, a per-session
  circuit breaker trips after two consecutive misses (see "Post-turn
  extraction disables itself after two consecutive misses" above).
  `LearningSkipReason::TimedOut` stays in the serialized contract (a
  resumed session's history may still carry it) but the runtime no longer
  produces it.
- **The agent finishes the computation a question asks for.** Two classes of
  failure had the agent holding the right pieces and stopping short: it handed
  back the operands of a ratio or a percentage and left the division to the
  reader, and it answered a superlative — "which driver had the fastest lap" —
  with every driver ordered by lap time instead of the one row the question
  named. The answer contract now states
  both rules directly: compute the ratio, the percentage, or the difference and
  answer with that value; answer a superlative with its row and the value that
  makes it so, not the ranking it came from, with every row tied with it still
  part of the answer. The previous "the top one" wording is folded into the
  superlative clause, which generalizes it. The contract stays under its stated
  byte ceiling (978 of 1200), so the added attention cost is two lines, and no
  SQL generation, tool, or loop behaviour changes — prompt text and its tests
  only. ([databook-studio/saya-cli#61])

### Fixed — earlier in this cycle

- **A long question is no longer cut off as you type it.** The input box
  truncated any line wider than the terminal, leaving the rest invisible and the
  cursor pinned to the border, and it did not grow. Nothing was ever lost on
  send — the whole buffer was always submitted — but a pasted question could not
  be proofread or edited. Lines now wrap and the box grows with them. Wrapping
  counts characters rather than display width, so a full-width CJK character
  still misplaces the cursor by a column.
  ([databook-studio/saya-cli#57])

- **Memory extraction no longer fails on every turn against gateways that
  reject `reasoning_effort: "minimal"`.** The extraction call asked for minimal
  reasoning using a spelling some OpenAI-compatible endpoints reject outright
  with HTTP 400 — a Fireworks-backed gateway among them — so nothing was ever
  learned and the failure read as a generic, apparently transient error. The
  OpenAI-family wire now omits the field for that variant, as it already did for
  the default, and the endpoint's own configuration decides.
  ([databook-studio/saya-cli#56])

- **The status-bar indicator no longer tells you data is protected when it is
  being shared.** The interactive status line and the TUI status bar showed
  `privacy:on` exactly when cloud data sharing was *enabled* — i.e. when row
  values were being sent to the model provider — so a reader concluded the
  opposite of what was happening. The segment is renamed `sharing:on` /
  `sharing:off`, naming what is actually happening (`sharing:on` = row values
  are sent to the provider) rather than a protection claim that a flipped label
  could still be misread as. `sharing:on` is amber (caution: data is leaving
  the machine); `sharing:off` is green (safe: data stays local). Enforcement is
  unchanged — `query_data_allowed`, the CLI flags, and the config layering are
  untouched. `/privacy` now reports `on`/`off` in the same vocabulary so the
  two surfaces cannot disagree. ([databook-studio/saya-cli#59])

## 0.4.0 — 2026-09-06

Not 0.3.3: this release changes two library-crate contracts, listed under
**Changed (breaking, for users of the library crates)** below. Nothing changes
for users of the `saya` binary.

### Added

- **A read-only BigQuery connector.** Schema discovery, bounded queries, and a
  per-job scan ceiling — the public datasets these questions sit on reach into
  the terabytes, and one unbounded cross join is a typo away. Read-only is
  enforced in the SQL safety layer and by the service account's IAM role rather
  than by narrowing the token, because running any query at all creates a job:
  a token scoped to `bigquery.readonly` looks safer and simply refuses every
  query. A dataset may be written as `project.dataset`, and discovery reads a
  public dataset's `INFORMATION_SCHEMA` from the project that owns it rather
  than the one paying for the query — without that, only the paying project's
  own datasets could be described at all. The dataset name is validated when
  the connector is built, since it is formatted into that statement. Failures
  whose reason code describes the submitted statement carry Google's message —
  a missing table, an unrecognised column, a table that requires a partition
  filter — while an unanticipated reason stays redacted and authentication
  responses never echo the body. 401 and 403 are distinguished, so a permission
  problem does not send a reader hunting a key that was never wrong.

- **`--candidates N`** answers with the best of N independent attempts, choosing
  between them by what their queries *return* rather than what their SQL says.
  Defaults to 1 — today's behaviour exactly, at no extra cost — because each
  extra attempt is another full agent run. Attempts usually agree on a
  well-constrained question, so the setting is unlikely to earn its cost there;
  it exists for the ones that are not.

- **`result_shape`** runs a query and returns only its row count, whether the
  row cap was hit, and the column names and types — never a cell value. Learning
  that a filter matched nothing or that a join multiplied the rows should not
  cost a thousand rows of context.

- **`column_health`** reports nulls, null percentage, distinct values and zero
  counts per column, with no values. It exists because a question once answered
  "10,912 deliveries per day" for one driver: a date function returned NULL for
  every row, so every driver collapsed into one group and a per-day average
  silently became a lifetime total. Nothing errored and nothing warned.

- **`join_check`** reports whether a join multiplies or drops rows before the
  answer depends on it. A join on a non-unique key inflates every SUM and AVG
  over the other side, and the query still succeeds and still looks plausible.

- **Sessions record what actually ran.** A saved session now carries each tool
  call — the statement, whether it succeeded, and the *shape* of its result.
  Row values are never stored. Previously nothing durable held the SQL, so a
  resumed session could not show what it had done.

### Changed

- **The agent is told what an answer should look like.** Answers often had the
  right numbers and the wrong presentation: working columns left in, rounded values, reformatted dates, a
  whole ranking returned where one row was asked for. The prompt now states the
  contract — the columns asked for and no others, no rounding, ISO dates, "the
  highest" means that row, answer every quantity the question names, and keep
  rows tied at a cut-off.

- **The dialect is the connected engine's, whatever the schema says.** A SQLite
  file restored from a PostgreSQL dump still declares `jsonb` and `point`; the
  model read those types, wrote PostgreSQL syntax, and every statement was
  rejected. The prompt now says which engine it is actually talking to.

### Fixed

- **A statement that already failed is not run again.** One question re-sent a
  byte-identical failing query 384 times over ten minutes, each rejected in
  under a millisecond, until the time budget ended the run. A repeat is now
  refused and the earlier error handed back instead, so the turn carries what is
  needed to change approach. A run that exhausts its budget also nominates its
  best answer rather than ending on whatever happened to run last.

- **Failed queries say what was wrong.** PostgreSQL, MySQL, DuckDB, Snowflake
  and ClickHouse reported every failure as "query failed", so a missing table, an
  unrecognised column and a syntax error were indistinguishable and the agent had
  nothing to correct against. Each now names the fault when it describes the
  submitted statement — DuckDB even passes on its "did you mean …?" suggestions.
  Faults that would echo stored data, such as a failed type conversion or a
  constraint violation, stay redacted deliberately.

- **Prompt caching works.** saya reported a cache hit rate while never asking
  the provider to create a cache entry. It now marks the stable prefix, and the
  previous query's text moved off the system prompt — it changed on every
  follow-up, which discarded the cached prefix each turn. Long conversations are
  now compacted once rather than trimmed every turn, and the context budget is
  enforced on turns that run several tools at once, which it previously was not.

- **Charts report why a query failed** instead of discarding the reason.

### Fixed — earlier this cycle

- **Dependency and CI action updates.** The duckdb pin moves to 1.10505.0 with
  the decode migration that release requires, and the pinned CI actions move
  forward. These supersede the Dependabot pull requests that proposed them.

- **Snowflake sign-in works on regional and privatelink accounts.** The
  account name sent during authentication carried the full identifier the
  deployment is reached on, while the identity provider matches the bare
  account — so SAML failed with "matching user is not found" on exactly those
  accounts. The browser callback also refused the CORS preflight that precedes
  a cross-origin token post, which stalled sign-in with no token arriving.
- **DuckDB values added by newer releases no longer break the build or the
  row.** Geometry reads as hex like any other blob and 128-bit unsigned
  integers keep their digits as text, and a kind this build has never seen
  renders visibly rather than claiming the column was empty.

- **SQLite can do arithmetic again.** `sqrt`, `pow`, `ceil`, `floor`, `mod`,
  the logarithms and the whole trigonometric family were unavailable on SQLite
  profiles — 19 of 23 standard functions — because the bundled build was not
  compiled with `SQLITE_ENABLE_MATH_FUNCTIONS`. Any question involving a
  distance, a rate or a rounding boundary failed on SQLite while working on
  PostgreSQL, so the engine a profile happened to point at silently decided
  which questions could be answered. The released binaries and any build from
  the repository carry the flag; installing from crates.io needs
  `LIBSQLITE3_FLAGS=-DSQLITE_ENABLE_MATH_FUNCTIONS`, because a Cargo config
  cannot reach a build the user starts elsewhere. The README says so.
- **A failed SQLite query says what was wrong with it.** Every failure reported
  the same "SQLite query failed", so a missing function, a misspelt table and a
  typo were indistinguishable and the agent retried blind. Failures that name
  something absent from the SQL — an unknown function, table or column, or an
  ambiguous column — now say which name and what kind. Only that recognised set
  is reported: the identifier came from the caller's own SQL and discloses
  nothing about stored rows, and any other failure keeps the redacted wording.
- **Schema discovery names tables the way the engine will accept them.** Every
  database was reported to the model as `catalog.schema.table`, including
  SQLite, which parses neither part, and MySQL, which has no separate schema.
  Shown a name its own engine rejects, the model wrote it back and the
  statement failed, costing a wasted round trip before it retried
  unqualified. Keys now carry the
  depth the engine accepts, and fall back to the full name if that would make
  two tables collide. The same rule is stated in the system prompt, for every
  engine and regardless of memory mode.

- **Assisted memory no longer records facts about columns that do not exist.**
  Observed columns are gathered from result sets and SQL text, so a SELECT
  alias — or a column belonging to the other side of a join — could be stored
  as a fact about a table that never had it, then recalled later as if it were
  real. A measured corpus held three such claims against one table. The
  resolver now refuses a claim whose column the resolved table does not have.
- **A model can no longer confirm its own inference.** A proposal reports
  whether it came from the user, and a self-reported user origin was enough to
  write a confirmed, binding claim. In a 119-fact corpus the only two confirmed
  claims were the model's own reasoning labelled as the user's words.
  Confirmation now requires the turn to show an assertion; without one the
  proposal is still recorded, as the inference it is.

### Changed (breaking, for users of the library crates)

- **`ChatRequest`, `ChatResponse` and `TokenUsage` are now `#[non_exhaustive]`,
  and are built through constructors.** These three types gained fields in this
  release — three on `TokenUsage`, two each on the others — and every addition
  broke struct-literal construction in any crate outside `saya-agent`. Marking
  them stops that recurring: fields may be added from now on without breaking a
  downstream build. The enums beside them were already `#[non_exhaustive]`; the
  structs were not, which was an oversight rather than a decision.

  Construct them with `ChatRequest::new(model, messages)`,
  `ChatResponse::new(message)` and `TokenUsage::new(input, output)`, then attach
  the optional parts: `with_tools`, `with_response_format`,
  `with_reasoning_effort` on a request, and `with_cached_input`,
  `with_cache_creation`, `with_reasoning` on usage. The usage builders take
  `Option<u64>` so a call site still says plainly whether a count was reported
  at all — `None` is "the provider did not say", which is not `Some(0)`.
  Reading these types is unchanged; only construction moves.

### Added

- **Show the model's chain-of-thought on demand.** A new `[ai] show_thinking`
  setting (default off), a `--show-thinking` flag, and a `/thinking` slash
  command toggle the display of the model's reasoning in the transcript. It
  arrives once per provider round-trip rather than token by token, so on a turn
  that calls tools it appears in installments, before each call. Off by
  default: thinking is verbose (measured at ~2x the answer length) and restates
  database contents in prose, so a user who did not ask for it never sees it. When on, reasoning renders as a dimmed block visually
  subordinate to the answer — never mistakable for it — using the existing
  secondary style. What is shown is never stored: reasoning lives on the
  per-call `ChatResponse` and the in-memory `ReasoningText` event, neither of
  which has a field on the persisted `SessionLine` or `RedactedTurn`, so a
  session saved while thinking is on contains none of it. `Ctrl+B` (copy
  transcript) and `Ctrl+Y` (copy last answer) exclude thinking blocks — the
  clipboard is a channel off-screen, and model prose that may restate row
  values belongs on screen to the person already reading the answer, not on
  the system clipboard; `/help thinking` names this, and names the one path
  that is not filtered: selection mode (`Ctrl+O`) hands the screen to the
  terminal, whose own drag-select cannot be filtered, so entering it while
  reasoning is visible says so. The `/thinking` toggle
  affects only subsequent turns: reasoning from earlier turns was not retained
  and cannot be re-rendered. `show_thinking` is not security-critical — it
  renders locally to the person who already sees the answer and cannot
  exfiltrate anything the answer does not already show — so the project layer
  may set it without `--trust-project-config`. The headless renderer stays
  silent for reasoning events (a pipe has no transcript), and a content event
  still reaches the loud path so the silence is not a blanket one.

- **`ChatRequest` carries a `reasoning_effort` the extraction call sets to
  `Minimal`, alongside the JSON mode it already set.** This is the honest lever
  for "think less" — ask for it directly rather than suppressing reasoning as a
  side effect of the response shape. The two are separate: `response_format` is
  the answer's form, `reasoning_effort` is how hard to think. The extraction call
  sets both, because the JSON shape is the only mechanism measured to actually
  cut the chain-of-thought on the gateway in use, while the effort hint is the
  correct lever that other endpoints honour; dropping JSON mode would silently
  restore the multi-second waits, so the mechanism that works stays and the
  correct lever is added alongside it. Support for the effort hint is
  endpoint-dependent and frequently a no-op: against the configured gateway
  (`glm-5.2`), `reasoning_effort: "minimal"` produced 223 reasoning tokens
  against a 270-token baseline — the hint was accepted and ignored. saya reports
  what it asked for, never that the effort was applied; whether the model
  complied is only knowable from the reported reasoning tokens. The main agent
  loop is unchanged: it sends nothing, leaving effort to the endpoint, so a
  self-hosted gateway operator's own configuration wins and the main loop keeps
  real reasoning. Each provider translates the variant it honours — OpenAI's
  `reasoning_effort` string, Ollama's `think` boolean, Anthropic's and Gemini's
  thinking token budgets — or drops it; a provider with no equivalent still
  works.

- **`/usage` counts the learning call, labelled apart from the answer.** Every
  turn makes two provider calls: the one that answers, and the extraction call
  that decides what to remember. Only the first was counted, so the session
  total silently omitted a call you paid for — and because extraction is
  invisible in the transcript, nothing else would have revealed the omission. A
  total that quietly leaves something out makes every number beside it suspect.
  The two are reported separately rather than merged, since the point is to see
  what learning costs. A provider that reports no usage for the extraction call
  still adds nothing to the total and stays distinguishable from one that
  reported zeros; a timed-out extraction reports whatever the provider billed
  rather than nothing at all.

- **`contracts approve-all` approves the whole review queue — and reports
  every item it refused.** Candidates were only ever confirmable one at a time
  (`contracts decide --confirm <prefix>`), and a measured store held 26
  pending candidates the user had been told about 26 times without acting —
  the gap was the action, not the notice. The batch approves the same bounded
  queue `contracts queue` shows (default limit 50, `--limit` overrides, clamped
  to 200; the active profile by default, `--profile` to name another) and sends
  **every** candidate through the same per-item validation the single-item
  confirm applies, so a batch is expected to be a mixture: an item dismissed
  between the queue read and the sweep is refused as a conflict, and a
  candidate whose object the cached schema can no longer vet is refused rather
  than rubber-stamped. Nothing is hidden and nothing is rolled back: the queue
  is printed first on every path, then each approval and each refusal is
  reported by claim id with the reason it was refused, and the summary names
  both counts. Without `--yes` the command prints the queue and approves
  nothing (the same deny-by-default `--non-interactive` applies to approvals),
  so a script cannot bulk-confirm by accident; with `--yes` the sweep runs.
  Exits 0 when anything was approved (or nothing was waiting) and 2 when every
  item was refused. A partial batch is a success by design — approving 22 of
  26 and naming the 4 refusals is the correct outcome. Slash surface:
  `/approve-all [--yes] [limit]`. The recall receipt now also points at the
  action the learn path already named: unconfirmed claims render as
  `(N unconfirmed — review with /queue)`, and a recall that found nothing (or
  found only confirmed claims) stays silent as before.

### Added — earlier this cycle

- **`/usage` shows session token totals and a cache hit rate that can say
  "unknown".** The TUI printed one line per turn — `9828 tokens in · 1082
  tokens out` — never accumulated, never showing cache or reasoning spend, and
  nothing for the second provider call (extraction) that also spends tokens. A
  session that ran twenty turns gave you twenty numbers and no total. `/usage`
  now sums every field S21 added (input, output, reasoning, cached input, cache
  creation) across the session and shows the cache hit rate as
  `Σcached / Σinput` — a ratio of sums, not a mean of per-turn rates, stated in
  the command's help text and in the breakdown itself so a reader knows what
  the number is. A field no provider reported renders as `—`; the hit rate
  renders as `unknown` when no turn reported cached tokens, never `0%`. This is
  why S21 made the fields `Option`: a provider that omits `cached_tokens` is
  not reporting a cache miss, and a rate computed over a missing denominator is
  unknown, not zero. The per-turn line stays; `/usage` is the breakdown.

### Added — earlier this cycle

- **The model's chain-of-thought is captured — and cannot be persisted.** A
  reasoning model's thinking was generated, billed, and dropped on the floor:
  `glm-5.2` returns a `reasoning_content` field on every response, including
  "reply with the single word: ok", and saya never read it. It is now parsed
  into a new `ProviderEvent::ReasoningDelta`, accumulated per turn under the
  same `MAX_STREAM_BYTES` bound as content (a hostile endpoint cannot stream
  unbounded "thinking" into memory), and carried on `ChatResponse.reasoning`
  as `Option<String>`. Four providers parse it: OpenAI-compatible
  `delta.reasoning_content` (with `reasoning` as an alias — providers differ on
  the spelling), Anthropic `thinking_delta.thinking` and the `thinking`
  content block, Gemini parts marked `thought: true`, Ollama `message.thinking`.
  A provider that reports no reasoning leaves it `None`, no error, no behaviour
  change. The field lives on `ChatResponse` — transport for one call — and
  **never** on `ChatMessage`, which is what gets replayed to the provider as
  history and what session persistence is shaped around. With no reasoning
  field on `ChatMessage`, "reasoning is never written to a session file" and
  "reasoning is never replayed as history" are structural: there is nothing for
  a session writer or history builder to copy. Capture is unconditional; the
  `show_thinking` toggle that gates *display* is a later slice. This slice ends
  when reasoning reaches `ChatResponse`.

- **The model's chain-of-thought is carried across the crate boundary — and
  still cannot be persisted, and still is not displayed.** The prior slice
  captured reasoning on `ChatResponse.reasoning` inside `saya-agent` and bound
  it to a turn-local it dropped. This slice forwards that dropped value onto
  the event stream as a new `AgentEvent::ReasoningText { text }`, mirroring
  `AssistantText` (one event per turn, the accumulated string), so the CLI
  *can* reach the thinking. It crosses a renderer that has turned three prior
  events into `Not implemented: unrecognized agent event` printed under a
  correct answer in the headless `saya ask` path, each time with a green
  suite (`KnowledgeLearningSkipped`, `KnowledgeProposed`,
  `KnowledgeLearningStarted`): `terminal_event` renders `ReasoningText` to
  `None` — silent, not an error — and a test pins both that and that a content
  event still reaches the loud path, so the fix is not a blanket silence. This
  is the one case where "renders to nothing" is a scope decision (display is
  the next slice) rather than a nature-of-the-event decision (reasoning is
  content, not progress); the comment names that so a future reader does not
  conclude reasoning is progress. The TUI accepts the event and pushes nothing
  to its transcript — display, and the `show_thinking` / `--show-thinking` /
  `/thinking` toggle that gates it, is the next slice. The non-persistence
  guarantee survives the crossing: reasoning lives on `ChatResponse` and on the
  in-memory `ReasoningText` event, never on `ChatMessage`, so a session
  (`SessionLine` / `RedactedTurn`, role + content only) and the replayed
  provider history have nowhere to copy it — a test pins that a session
  persisted after a reasoning turn contains none of it. A provider that reports
  no reasoning emits nothing, byte-identical to today.

- **The extraction call's token spend is no longer invisible.** The

- **The extraction call's token spend is no longer invisible.** The
  non-streaming `complete()` path now carries the usage a provider reports on
  the returned `ChatResponse`, instead of dropping it. Three of four providers
  (OpenAI, Anthropic, Ollama) already route `complete()` through `collect()`,
  which drove `stream()` and threw the `Usage` event away; `collect()` now
  threads the last usage event through. Gemini overrides `complete()` and
  bypasses the stream, so its parsed `usageMetadata` is threaded directly. The
  field is `Option<TokenUsage>`: `None` means the provider reported nothing,
  distinct from `Some(TokenUsage::default())` — a silent provider is not
  mistaken for a free one (absent is not zero, as in the prior slice). The
  `let _ = usage(&body);` discard in the Gemini parser is gone; that parsing now
  earns its keep. Nothing displays this yet — session totals and `/usage` are
  the next slice; this one ends when `complete()` returns the numbers.

- **Token usage can report what it does not know.** `TokenUsage` gains three
  optional fields — `cached_input_tokens`, `cache_creation_input_tokens`, and
  `reasoning_tokens` — parsed from each provider's wire shape (OpenAI
  `prompt_tokens_details.cached_tokens` / `completion_tokens_details.reasoning_tokens`,
  Anthropic `cache_read_input_tokens` / `cache_creation_input_tokens`, Gemini
  `cachedContentTokenCount` / `thoughtsTokenCount`). A provider that omits a
  number leaves it `None`, distinct from a reported `0`: a cache hit rate over
  unknown data is unknown, not 0%. `reasoning_tokens` is documented per field as
  inclusive of `output_tokens` on OpenAI but separate on Gemini, so a later
  display layer does not double-count. The two existing counters keep their type
  and meaning, and `TokenUsage` stays `Copy`. Nothing displays these yet — that
  is the next slice.

### Changed — read this before upgrading

- **The wait after an answer is shorter, because the extractor stops paying for
  reasoning it throws away.** Post-turn extraction — the second provider call
  that decides what to remember — ran on a reasoning model that emitted
  thousands of chain-of-thought tokens before a ~500-token JSON answer, none of
  which saya reads. On `glm-5.2` through the Vivanti gateway the same call that
  took 8s (and could run to 25s) now requests JSON mode and returns in roughly
  a second, with the same proposals. JSON mode is set for the extraction call
  only: a turn that answers in prose still answers in prose. The OpenAI and
  Ollama providers translate the intent; Anthropic and Gemini ignore it (the
  prompt already asks for JSON and the fence-stripper still handles wrapped
  output), so a provider that cannot honour it degrades to today's behaviour
  rather than erroring. The 25s timeout stays — it guards a provider that
  ignores the hint, not a problem this fixes.

## 0.3.2 — 2026-08-31 — first run, and an owl

### Changed — read this before upgrading

- **`saya config init` writes your user config directory, not `.saya/`.** The
  starter `config.toml` and `connections.toml` now land in the trusted user
  layer (`~/.config/saya/`, or `$SAYA_CONFIG_HOME/saya/`), so a first run no
  longer warns that it ignored the templates it just wrote. The project layer
  is untrusted for security-critical settings; writing only there meant the
  tool's own onboarding produced a state its own security model rejected, and
  the next command scolded you for it. Pass `saya config init --project` to
  write the old `.saya/` pair — for team-shared, non-secret settings checked
  into a repository. A command run after `--project` warns until you pass
  `--trust-project-config`; that is the trust boundary doing its job, and
  `saya config doctor` explains how to apply the settings.

### Added

- **`config doctor` advises a next step and exits non-zero when the setup cannot
  work.** It keeps its factual lines and adds actionable advice when something
  is missing — `run saya config init` when nothing is configured, or "set the
  referenced environment variable" when a profile's secret does not resolve. It
  exits `3` (connection/config) when no profile is selected or the selected
  profile's secret is unresolved, and `0` otherwise, so a script can tell a
  broken setup from a working one. Warnings (a missing cloud API key, an ignored
  project override) stay `0`.

- **The three first-run failures name an actionable next command.** An
  unreachable AI provider says to start the provider or run `saya config doctor`
  — not to re-run `init`, since a gateway that is momentarily down is not a
  missing config. An unresolvable secret reference says to set the environment
  variable (or a `.env.saya` file with `--env-file`); `init` cannot supply a
  secret.

- **The post-turn learning wait says what it is waiting for.** A turn is not
  over when the answer finishes: extraction, the second provider call that
  decides what to remember, runs inside the same call the TUI awaits. The status
  bar said "thinking" after visible output, which reads as a hang. It now shows
  `running learning`, and the extraction budget moved from 15s to 25s — measured
  over 12 turns (p50 4.7s, max 13.1s, 2 timeouts), because the old cap was
  protecting you from a wait nobody had explained rather than one that was too
  long.

- **A new mascot: saya is an owl whose pupils are terminal cursors.** It replaces
  the diamond in the README and on the TUI splash. An owl watches everything and
  touches nothing, which is what read-only means. The four states — idle,
  thinking, answering, error — are unchanged in kind: the pupils are the glyphs
  that get substituted.

### Fixed

- **`saya ask` no longer prints "Not implemented: unrecognized agent event"
  after a correct answer.** A progress-only event has no headless rendering, and
  the renderer's catch-all turned that into an error line directly beneath the
  reply. Progress events now render to nothing; events carrying content still
  reach the loud path.

- **The TUI empty state no longer sends first-run users to a file that is not
  created.** It said to add a profile to `.saya/connections.toml`, which stopped
  being where `config init` writes.

- **The untrusted-override warning is one line, not four.** It named all four
  settings on every command, which in a repository that ships a `.saya/config.toml`
  meant a wall of text before every `config show` or `connection list` — and a
  warning you see every time is one you learn to scroll past, which costs exactly
  the case it exists for. It stays on every run and on stderr; `config doctor`
  now carries the detail of which settings were ignored and why.

- **`/help` lists commands in described groups.** It printed 28 commands as bare
  syntax over six dense lines with one description among them, so learning the
  surface meant running `/help <name>` 28 times.

### Documentation

- **The README is 136 lines instead of 355.** Roughly 190 of them restated
  `docs/connections.md` and `docs/configuration.md` — TOML for every connector,
  Snowflake auth modes, sslmode tables — and had already gone stale. It now
  carries only what changes slowly; anything enumerable points at `docs/` or at
  `saya --help`, which is generated from the code and cannot drift.

## 0.3.1 — 2026-08-29 — hardening

A hardening pass over 0.3.0: 30 fixes and 20 features across the read-only
safety layer, the agent loop, the connectors, and the CLI/TUI surface.

**Read Changed before upgrading.** Despite the patch version, this release
contains six breaking changes, and three of them can stop SAYA starting or
connecting on a setup that worked in 0.3.0: a stale config key now refuses to
parse, PostgreSQL requires TLS by default, and the project config layer is no
longer trusted for security-critical settings.

### Repository note

Two internal operator guides for launching the CLI and smoke-testing the REPL
shipped in the `v0.1.0` initial public release and were removed in `0.3.0`.
Their historical contents remain available in git history. Neither contains
credentials or infrastructure detail. See
[RELEASING.md](RELEASING.md#internal-only-paths-must-not-reach-a-public-ref).

### Changed — read this before upgrading

Six changes alter behaviour you may be relying on. Three of them can stop
SAYA starting or connecting on a setup that worked in 0.3.0.

- **An unknown key in `config.toml` or `connections.toml` is now an error.**
  Previously a typo fell back to the default silently — worst case a typo'd
  `sslmodee` dropped TLS enforcement with no signal. The error names the
  offending key and lists the valid ones.

  This bites on upgrade if your config carries a key that no longer exists.
  In particular `retention_days` was removed (it was parsed, merged and
  surfaced in diagnostics while nothing read it), so a config that sets it
  will not start. Delete the key.

- **PostgreSQL `sslmode` now defaults to `require`, not `prefer`.** `prefer`
  lets an active attacker answer the SSL request with a refusal and collect
  the credentials in plaintext. A server that does not offer TLS will now be
  refused rather than silently downgraded — including a local development
  Postgres. Set `sslmode = "disable"` explicitly for those; see
  [connections.md](docs/connections.md). Note `require` encrypts but does not
  verify the certificate: use `verify-full` where you need that.

- **The project layer is no longer trusted for security-critical settings.**
  A repository's `.saya/config.toml` can no longer set `ai.base_url`,
  `ai.api_key`, `ai.allow_data_sharing` or `run.read_only` — a cloned
  repository is untrusted input, and those four decide where your API key is
  sent, whether rows leave the machine, and whether read-only enforcement
  stays on. SAYA warns when it ignores one. Pass `--trust-project-config` (or
  set `SAYA_TRUST_PROJECT_CONFIG`) to accept them.

- **Enter no longer approves a tool-approval prompt.** The prompt can appear
  while you are typing your next message, so an implicit Enter must never
  allow SQL to run. Press `y` to allow; `n` or Esc to deny.

- **`saya contracts review` is removed; use `saya contracts decide`.** Two
  commands confirmed or rejected a claim and `review` was the weaker one: its
  `--confirm` and `--reject` were independent flags, so `--confirm --reject`
  (or neither) was caught only at runtime, with a "choose exactly one" error,
  and it took a 64-character claim id. `decide` takes a single `--decision`
  flag clap rejects at parse time, and the short `ki-xxxx` prefix `contracts
  list` prints. `decide` scopes to a profile and takes `--profile`, so a claim outside
  the active one is still reachable. The slash commands
  `/confirm` and `/reject` already route to `decide` and are unchanged.

  Before: `saya contracts review ki-… --confirm`
  After:  `saya contracts decide ki-… --decision confirm`

  Neither command was documented, and nothing routed to `review` but the CLI
  itself, so the removal should not affect recorded workflows; if a script used
  `review`, swap the line above.

- **`saya config show` no longer accepts `--resolved` or `--redacted`.** Both
  flags were accepted and ignored since the initial release: `config show`
  always printed the one view it has — the resolved, redacted configuration —
  regardless of either flag. A script passing `--resolved` or `--redacted`
  succeeds today and will now fail with an "unexpected argument" error; drop
  the flag. The printed output is unchanged, because the flags never had an
  effect. `--redacted` is gone in particular because a flag that implies
  redaction is optional is worse than no flag — redaction is not optional, and
  the flag invited someone to look for the off switch.

### Fixed

- **The read-only guard now applies to the whole statement tree.** A denied
  function reached through `FROM` as a table function, through `LATERAL`, or
  schema-qualified (`pg_catalog.pg_read_file`, `main.read_csv`,
  `x.load_file`) was accepted. `FOR UPDATE` and `FOR SHARE` inside a derived
  table took row locks on a connection reported as read-only. Both are
  closed, on every backend.

- **Transcript redaction no longer fails open.** A credential header was only
  recognised at the start of a line, so a pasted `curl -H 'Authorization:
  Bearer …'` kept its token. A private-key block whose closing marker was cut
  off — the normal case, since transcripts are byte-capped — was written out
  in full.

## 0.3.0 — 2026-08-20 — conversational memory

SAYA learns your data vocabulary from ordinary conversation and carries it
between sessions. Everything else in this release is secondary to that.

### Added

- **Memory and data contracts** — SAYA remembers typed facts about your tables (a
  reporting time column, an alias, a grain, a column's role) and uses them when
  building later queries.

  **It learns from conversation, not commands.** Say "we count a rental by
  `return_date`, not `rental_date`, because a rental only counts once it comes
  back" while asking an ordinary question, and SAYA answers *and* records the
  fact — including the reason. A later session, in a new process, recalls it and
  says so. `saya contracts remember` still exists for stating a fact directly,
  and `contracts list` / `show` / `forget` / `queue` inspect and reverse what is
  known.

  **Nothing is remembered unless you turn it on.** `[memory] mode` defaults to
  `off`, so upgrading changes nothing; `assisted` enables recall and post-turn
  learning. A fact you state yourself is recorded as confirmed; anything SAYA
  merely infers is a candidate, inert until a human confirms it in
  `contracts queue`. Repetition never promotes a candidate.

  **What reached the model is always visible.** Every turn that used memory
  prints a `memory supplied` receipt naming each claim, so recall is inspectable
  rather than asserted. When SAYA departs from a confirmed claim it says so in
  the answer and prints `memory overridden`. When a turn's learning fails or
  times out it prints `memory not recorded` — a fact you stated is never dropped
  in silence. `--verbose` reports the learning boundary itself: the gate
  decision, the objects involved, the outcome, and how many facts were kept.

  Claims are typed and bounded, not free text: they cannot hold SQL, credentials,
  file paths or instructions, and the store refuses those shapes rather than
  scrubbing them. Recalled context reaches the model as quoted, delimited data
  marked untrusted — never as instruction — so a claim can never enable a tool or
  authorise a query. Every statement still passes the same read-only safety layer.

  Claims know the shape of the object they describe, so a schema refresh marks a
  claim stale when a column it depends on is removed, renamed, retyped or becomes
  nullable — and marks nothing at all when the database simply could not be
  reached. Two confirmed claims that contradict each other are both shown and
  marked disputed rather than silently resolved. Forgetting a claim erases its
  value *and* its reason from the database file, not merely from the API's view.

  Also adds scoped preferences (`saya preferences`) for timezone, date grain,
  output style and default profile.

- **SQLite** — connect to SQLite database files with `type = "sqlite"` (`path`,
  optional `read_only` defaulting to true). Read-only by default and through the
  bounded SQL safety layer; `:memory:` is not supported.

### Changed

- `[memory]` is configured by a single `mode` (`off` | `assisted`). The earlier
  `recall` and `learning` keys are gone.
- A single-valued claim (a grain, a default time column, a column's role) can now
  be corrected: re-stating it with a different value replaces the old one and
  names what it displaced, instead of reporting a duplicate and silently keeping
  the first value.
- `contracts remember` confirms in words rather than echoing a 64-character id.
  Machine-readable output still carries the id.

### Removed

- `contracts import` / `contracts export`. Sharing contract files as TOML is a
  separate concern from conversational memory and was cut from this release.

### Fixed

- **Charts now plot decimal columns.** `NUMERIC`/`DECIMAL` values (e.g. `SUM`/`AVG`
  and money columns) decode to JSON strings; `/chart` and `render_chart` treated
  them as non-numeric and silently dropped them, producing empty bar/line/area/
  scatter charts. Numeric strings are now recognized and plotted.

## 0.2.0 — 2026-08-09

### Added

- **SQL visibility** — the exact SQL a tool is about to run is now shown in the
  approval prompt (both the TUI dialog and the headless `[y/N]` prompt) and
  echoed into the transcript / headless output, so you approve and audit the
  real query text rather than a generic "read-only SQL query" label. In the TUI
  the executed SQL renders as a labelled, multi-line block (broken before each
  major clause) instead of a collapsed one-liner, and the approval panel now
  sits directly above the input box — with the formatted SQL inside it — rather
  than floating in the middle of the screen.
- **Cross-database queries** — a new `bounded_sql_query_all` agent tool runs one
  bounded, read-only query against every connected database in a single
  approval and returns per-database results. Each database runs independently,
  so a dialect mismatch on one is reported alongside the others' successes
  instead of aborting the whole call.
- **Copy & paste from the TUI** — `Ctrl+O` toggles selection mode (releases the
  mouse so your terminal's own drag-select and copy work, with a `SELECT`
  indicator in the status bar); `Ctrl+Y` copies the last answer and `Ctrl+B`
  copies the whole transcript. Copies go to the OS clipboard via the platform
  tool (`pbcopy` / `wl-copy` / `xclip` / `clip`) and also emit OSC 52 so copies
  reach the local clipboard over SSH.
- **Resumed sessions show their history** — resuming a session (via the
  `/sessions` picker or `--resume` / `--continue`) now replays the prior turns
  into the transcript — each question, the tools it ran, and the answer.
- **Launch splash** — before the first question the TUI shows a centered splash
  (name, tagline, your configured databases, example prompts, and key hints)
  instead of an empty panel; it disappears the moment you ask something.
- **Role rail in the transcript** — every transcript line carries a colour-coded
  left rail (you / saya / tool / system / error) so turns read as distinct groups.
- **Colour-coded status bar** — profile in the accent colour, provider/model
  dimmed, approval mode coloured by risk (green read-only, amber ask, red never),
  and privacy coloured.
- **Markdown in answers** — assistant answers render `**bold**`, inline
  `` `code` ``, `#` headings, `-`/`*` bullets, and GitHub-style tables (drawn as
  box tables) instead of raw text.
- **`/export <path>`** — write the last query's results (from `/sql` or an agent
  tool) to a `.csv` or `.json` file. CSV uses RFC-4180 escaping; JSON is an array
  of column-keyed objects.
- **Follow-up refinement** — the agent receives the SQL it most recently ran, so
  a terse follow-up ("now show the lowest instead", "filter to 2023") adapts the
  previous query instead of rediscovering the schema.
- **Charts to interactive files** — `/chart [type]` and a new `render_chart`
  agent tool render the query result as a self-contained, interactive **Chart.js**
  HTML file (bar/line/area/pie/doughnut/scatter) and open it in the browser; the
  AI chooses the chart type when you ask it to visualize data.
- **`/explain [sql]`** — show the `EXPLAIN` query plan for the given SQL, or the
  last query if omitted (full, un-truncated plan text). Read-only; works across
  PostgreSQL, MySQL, DuckDB, and Snowflake.

### Changed

- Numeric columns in result tables are right-aligned so figures line up on their
  digits, while text stays left-aligned.

### Fixed

- **Postgres enum / unknown-type columns** no longer fail a query with an opaque
  "PostgreSQL query failed". User-defined types (e.g. `mpaa_rating`) are decoded
  from their raw text instead of erroring the whole result.

## 0.1.2 — 2026-08-05

### Distribution

- Added an **Intel macOS** (`x86_64-apple-darwin`) build to the release matrix,
  so releases now cover Linux x86_64, macOS arm64, macOS x86_64, and Windows
  x86_64.
- Prepared crates.io publishing: the workspace libraries are now publishable
  (`saya-types`, `saya-config`, `saya-store`, `saya-agent`, `saya-connectors`),
  enabling `cargo install saya-cli`.
- Added `cargo-binstall` metadata so `cargo binstall saya-cli` downloads the
  prebuilt binary instead of compiling.

## 0.1.1 — 2026-08-05

First release published with prebuilt binaries (Linux, macOS, Windows) and
SHA-256 checksums. No user-facing behavior changes versus 0.1.0.

### Dependencies

- Updated `ratatui` 0.29 → 0.30, `toml` 0.8 → 1.1, and `base64` 0.22 → 0.23.

### Build & CI

- Parallelized compilation (removed a one-job throttle) — roughly halved CI and
  release build times for the bundled DuckDB C++ compile.
- Added dependency/build caching (`rust-cache`) and de-duplicated CI runs.
- Release job now builds only (tests and clippy already run on `main`),
  compiling DuckDB once instead of three times.
- Bumped `actions/upload-artifact` and `actions/download-artifact` to current
  major versions.

### Security

- Documented triage of two unfixable/unreachable advisories (`rsa`
  RUSTSEC-2023-0071, `rkyv` RUSTSEC-2026-0235) in `.cargo/audit.toml`.

## 0.1.0 — 2026-08-05

### Interactive full-screen TUI

- Replaced the inline reedline REPL with a full-screen **ratatui TUI**: a
  scrolling transcript, a status bar, and a bordered multi-line input box pinned
  to the bottom.
- Slash-command popup that opens automatically on `/` with **fuzzy** matching;
  Tab/Enter accept, arrow keys navigate, Esc dismisses.
- `@table` / `@table.column` autocomplete from the cached schema of the active
  and included profiles.
- Live streaming answers into the transcript with a spinner, elapsed timer, and
  the currently-running tool; **Esc** cancels an in-flight request.
- Raw SQL in-session via `/sql`, rendered as an aligned table; interactive
  `/sessions` picker (profile / model / turns / age) and resume.
- Tool-approval modal for `approval:ask`; mouse-wheel and PageUp/PageDown
  scrolling; persistent input history; two-stage Ctrl+C; F1 help overlay;
  bracketed paste; input syntax highlighting.
- Non-TTY input (pipes/CI) runs a headless executor; `reedline` and
  `nu-ansi-term` dependencies removed.

### Performance

- Cap rows fed to the model from a query tool at 50 (display path unchanged),
  return a compact schema from `schema_discovery`, and send `temperature` +
  a stable `prompt_cache_key` on OpenAI-compatible requests.
- `[ai].temperature` is now configurable (default `0.1`).

### Earlier

- Added multi-database agent navigation: connect additional read-only databases
  alongside the primary with `--include-profile` (and interactive `/include`),
  and the AI agent inspects and queries any connected database by passing an
  optional `connection` argument to its tools. The agent is told the name and
  SQL dialect of every connected database; a failed secondary connection is
  skipped while the primary run continues.
- Added a native Anthropic (Claude) provider (`provider = "anthropic"`):
  streaming `content_block` parsing, `input_schema` tool declarations, top-level
  `system`, and `x-api-key`/`anthropic-version` headers.
- Added a Google Gemini provider (`provider = "gemini"`): buffered
  `generateContent` with `functionDeclarations`, `systemInstruction`, and the
  `x-goog-api-key` header. All five documented providers (Ollama,
  OpenAI-compatible, OpenAI, Anthropic, Gemini) are now implemented, so
  configuration and runtime agree.
- Added a rich interactive line editor (reedline) with in-session command
  history recall and line editing, plus a status header (active profile,
  included databases, provider/model, approval mode, and privacy state). Piped
  input keeps the plain line reader for predictable scripting/CI.
- Cloud row-data sharing for Anthropic and Gemini is gated on
  `--allow-data-sharing`, consistent with the other cloud providers.
- Added `saya config init` for credential-free project templates.
- Added local archive packaging with checksum and extracted-binary smoke tests.
- Added a manually triggered release-candidate workflow for native CI builds.
- Documented the supported provider, installation, configuration, connection, and
  release boundaries.

## 0.1.0

- Initial private-alpha CLI surface for PostgreSQL, MySQL, DuckDB, Snowflake,
  Ollama, and OpenAI-compatible providers.
