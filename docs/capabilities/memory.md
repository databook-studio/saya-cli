# Memory

Saya keeps two different things, and they are switched separately:

- **Your own choices**, such as "use pnpm, not npm" or "use British spelling", in a `MEMORY.md`
  file. On by default in interactive chats.
- **Knowledge about your databases**, the typed items the rest of this page describes. Off by
  default.

## Your choices: `MEMORY.md`

The file sits in Saya's data folder, beside its state database (on macOS
`~/Library/Application Support/saya/MEMORY.md`; on Linux and Windows the matching data folder).
It is never in your project, and a project's configuration cannot move it.

```markdown
# Memory
Choices SAYA remembers for you. Edit or delete any line.

## Everywhere
- Use British spelling

## /Users/me/work/shop
- Use pnpm, not npm
```

A section is `Everywhere` or a project folder. Edit or delete any line: the change applies to the
next turn. Anything else you write in the file (other headings, prose, comments) is kept as it is
and ignored. When Saya removes a section's last choice it removes the section's heading too, unless
you wrote something under it.

**Writing.** In the full-screen terminal, `saya --plain` at a terminal, and editor chats, Saya can
save a choice when you state one, and shows "Remembered: …" as it does. What is checked:

- It must quote words you typed yourself: a message, a steer, or your answer to a question it asked.
  For an answer, the option you picked is enough on its own. Text in a file, a web page, command
  output or an attachment cannot be quoted, and a question you dismiss counts for nothing.
- The saved line must be made of your words: at least 60% of its meaningful words must be in what
  you typed (for an answer, the question and your answer), give or take a plural or `-ing`.
- For an answer, the line must also hold the answer: "Use tabs?" answered "No" can be saved as
  "Use tabs: no", never as "Use tabs".
- A yes or no must survive: if the sentence you quoted says "never", "not", "no", "don't", "avoid",
  "stop", "without" or "instead of", the line must too, and the other way round. Only English
  negations are recognised.

The checks do not prove the line means what you meant, so it is always shown. Nothing is saved in
`read-only` or `never` mode; `plan` allows it. Helpers, jobs, `saya ask` and piped input never
write. Questions with options to pick from are an editor feature.

The tool is offered only after you have answered a question, or typed something that sounds
lasting: "always", "never", "from now on", "prefer", "remember" and the like anywhere, or a sentence
that opens with "use", "keep", "every", "make sure", "favour", "call me", "I want" or "I'd rather".
If Saya did not save something, say "remember" with it, or add it yourself:

```bash
saya preferences list                              # what applies here, and the file's path
saya preferences add "Use pnpm, not npm"           # for this project
saya preferences add --everywhere "Use British spelling"
saya preferences forget pp-…
```

In a chat the same is `/preferences`, or `/memory`.

**Reading.** Each turn carries the `Everywhere` lines and then this project's, as untrusted
guidance under your current request. A line that looks like a secret or holds control characters
is skipped. Each section holds at most 64 lines of 1024 bytes and 16 KiB in all, and a file over
256 KiB or not valid UTF-8 is not read and never overwritten.

**Memory never grants a permission.** No permission, sandbox or SQL decision reads it.

**Off.** `choices = false` under `[memory]` in your user configuration stops chats reading and
writing it (your own `saya preferences` commands still work). A project file cannot turn it on or
off. `[memory] mode` governs database knowledge only.

Preferences saved by earlier releases move into the file the first time their folder needs memory;
they are removed from the state database only after the file is written.

## Database knowledge

Saya can remember what you tell it about your databases — that `orders.created_at` is the reporting
time column, that "customers" means `analytics.public.accounts`, that a table has one row per shipped
order — and use that when building later queries.

**Memory is off by default.** Turning it on is one setting. Nothing accumulates until you do.

## What Saya remembers

A **knowledge item** is one short, typed statement about one fully qualified database object, bound
to the connection profile it was made under.

Each item occupies a **slot** — the position it fills for that object:

| Slot | Example | How many |
| --- | --- | --- |
| `table.description` | one row per shipped order | several |
| `table.alias` | customers | several |
| `table.grain` | one row per customer per month | **one** |
| `table.default_time` | `created_at` | **one** |
| `column:<name>.description` | the account's billing tier | several |
| `column:<name>.role` | `identifier`, `dimension`, `measure`, `timestamp`, `sensitive` | **one** |
| `relation.join_rule` | `orders.customer_id = customers.id, and only where customers.is_active` | several |
| `metric.definition` | `mrr = SUM(subscription_amount) WHERE status = 'active'` | several |

Single-valued slots hold exactly one value. Telling Saya a new grain for a table replaces the old
one; it does not accumulate a second opinion for something to arbitrate later. The database enforces
this, not a convention in the code.

An item is **not** free text and not a note. It cannot contain SQL, credentials, file paths, or
instructions — those shapes are refused at storage rather than filtered, and the payload types have
no variant capable of holding them.

## Getting started

```bash
# Tell Saya something
saya contracts remember analytics.public.orders --kind time-column --value created_at

# See what it knows
saya contracts list
saya contracts show analytics.public.orders

# Ask a question that benefits from it
saya ask "orders by month"

# Change your mind
saya contracts forget ki-1a2b3c…
```

In the REPL and TUI the same operations are one command, `/contracts <verb>`: `list`, `show
<catalog.schema.object>`, `queue`, `confirm <claim-id-prefix>`, `reject <claim-id-prefix>`,
`confirm-all [--yes]`, `export <path>` and `import <path>`. `/contracts` alone lists every
contract; `/contracts show analytics.public.orders` shows one. They call the same code as the
commands above, so they cannot disagree. `/remember` and `/forget` stay short verbs of their own.
The older spellings `/contract`, `/queue`, `/confirm`, `/reject` and `/approve-all` keep working
for one release as aliases of those verbs and print a one-line note naming the new spelling
(`/approve-all` became `/contracts confirm-all`; it was never about job approvals).

## Configuration

```toml
[memory]
mode = "off"                   # off | assisted: database knowledge only
choices = true                 # MEMORY.md; user configuration only
max_contracts = 5
max_claims_per_contract = 12
max_context_bytes = 16384
```

**`off`** — nothing is read and nothing is written. No store access at all.

**`assisted`** — what you state explicitly becomes active knowledge and is supplied to the model on
later turns. What Saya infers from a conversation becomes a pending proposal, labelled unconfirmed
wherever it appears, until you keep or dismiss it.

The three numbers bound what reaches the model on any one turn: at most five objects, twelve items
per object, and 16 KiB in total. Truncation is explicit — when items are dropped for space, the turn
says so rather than presenting a subset as the whole.

## What every turn tells you

Before the model is called, Saya prints what memory supplied:

```
memory supplied · 2 claims (1 unconfirmed)
  pagila.public.rental  [current]  (profile: docker_postgres)
    ki-a86a…  default_time_column  return_date  active
    ki-4f21…  table_grain  one row per rental  pending  (unconfirmed)
```

It says **supplied**, not *used*. Recall places items in the model's context; whether the generated
SQL honours them is a separate question, and one Saya does not currently measure. Anything stronger
would overstate what is known.

The short id (`ki-a86a…`) is the reference you type:

```
/confirm ki-a86a      keep a pending item — it becomes active
/reject  ki-4f21      dismiss it
```

An ambiguous or unrecognised prefix is refused and changes nothing. Ids are immutable, so a prefix
you read a minute ago still names the same item.

## When Saya disagrees with you

If the SQL Saya generated contradicts an active item, the turn says so:

```
memory overridden · 1 finding
  ki-a86a…  referenced rental_date where you specified return_date
```

It says **referenced**, not *used as the time column*. The check reads the statement's object and
column names; it cannot tell a filter from a projection, so it reports what it can prove.

This reports; it does not block. The answer still returns. **An active item does not compel the
model** — it is strong context, not an enforcement mechanism, and the override notice exists because
that distinction is real.

## Learning

Under `assisted`, Saya extracts proposals after a turn from a bounded record of what happened: what
you asserted, which objects the tools inspected, which the SQL touched, and the answer.

The extractor is offered only the objects the turn actually involved, identified by turn-scoped
references rather than free-text names, so it cannot propose a fact about a table that was never
there. Saya — not the model — assigns the profile, the qualified object, the schema binding, and the
initial state.

A proposal duplicating something already supplied that turn is dropped. Otherwise a fact could
strengthen itself simply by being recalled.

Extraction is best-effort and isolated: if it fails or returns nothing usable, your query and your
answer are unaffected. There is no wall-clock ceiling on the extraction call itself — a slow model is
simply awaited — so it is bounded only by your AI provider's own connection and streaming limits.

It is not silent about it, though. A turn whose extraction failed prints `memory not recorded · …`
beneath the answer, so a fact you stated and expected to stick is never quietly dropped. A turn the
gate declined — most ordinary turns, where there was nothing durable to learn — says nothing, because
a line on every turn would train you to ignore the line that matters.

If a reply comes back cut off at your provider's output limit, or the connection stalls or times out,
that counts as a miss. Two misses in a row — with no success or other kind of failure between them —
disable learning for the rest of the session: Saya tells you once ("learning disabled for this
session — extraction with `<model>` was cut off or stalled `<n>` times in a row. Recall still works;
`/remember` still stores a rule.") and makes no further extraction requests until you start a new
session. Recall and `/remember` keep working regardless — only the automatic post-turn extraction
stops.

If you want to see the boundary itself, `--verbose` (or `SAYA_EXTRACTION_TRACE=1`) reports the gate
decision, how many objects the turn involved, the outcome, and how many facts were recorded. The
same flag also prints the full diagnostics section — per-phase timings and counters, the learning
gate among them — for `ask`, the REPL, and the TUI. In `ask` it lands on stderr after the answer;
in an interactive session it prints after the loop ends, once the terminal is restored. It is
stderr only: nothing is persisted and the exit code is unchanged. Off by default, it never prints
the model's raw response, which can carry your data.

## Shared context: export and import

Confirmed context travels as a file, so a colleague starts from what you already confirmed:

```bash
saya contracts export context.json            # this profile's Active claims
saya contracts import context.json            # lands Pending for review
saya contracts import-dbt manifest.json --select 'stg_orders*'
```

`--profile` is optional on all three (and on `export`'s `--profile` too): it
defaults to the active profile; pass it to target another one.

- **Export** writes the profile's Active claims as one portable `saya.context`
  document — descriptions, aliases, grains, time columns, roles, join rules,
  metrics — with no profile identity, review state, evidence, or credentials.
  An existing file needs `--overwrite`.
- **Import validates everything, then files every mapped item as Pending** for
  your review (`saya contracts queue` shows the queue; `/confirm` and
  `/reject` — or `contracts decide` — decide items). A file's approval claims
  are never authority: an imported claim is never active just because the
  document said so. Conflicts with a different local value are reported, not
  written; an identical re-import is a no-op; credential-shaped items are
  skipped and counted.
- **dbt manifests feed the same import path.** `contracts import-dbt` reads
  manifest schema versions v10–v12 (≤ 32 MiB, ≤ 5,000 selected nodes,
  `--select` globs to narrow) and maps exactly three things: model and source
  descriptions, column descriptions, and the `relationships` generic test —
  stored as a join rule. Nothing is executed: no dbt process, no compiled SQL,
  no Jinja.
- **Objects map case-insensitively**, and a name matching several objects is
  reported rather than guessed. Relationships file as keyed join rules — the
  cardinality a document carries is dropped, nothing in the store keeps it.

## What Saya stores, and what it never stores

Stored: the object's qualified name, the profile identity, the slot, a typed value, who said it
(you, or Saya's inference), its state, and the schema dependency the fact rests on.

Never stored: SQL text, result rows, credentials, connection strings, file paths, or free-form
prose. Structurally recognisable secrets — PEM blocks, credential headers, absolute paths, URLs with
inline credentials — are refused at admission, and a byte scan of the database file and its
write-ahead sidecars asserts they never reach disk.

**What that cannot catch:** a bare token like `hunter2` has no structure distinguishing it from a
legitimate business term like `SHIPPED`. A check that rejected one would reject both. Do not put a
secret in a description and expect it to be caught.

## Privacy

Memory is local. Items are stored in Saya's own SQLite database with `0600` permissions inside a
`0700` directory.

When `allow_data_sharing = false`, no database-derived knowledge reaches a cloud provider,
regardless of memory mode. The privacy gate is independent of the memory setting and wins over it —
a mode is a preference, sharing is a boundary.

## Deletion

`saya contracts forget <id>` stops an item influencing anything immediately: it leaves recall,
listings, and the model's view on the next turn.

Its content is logically erased first. The value and the schema dependency are blanked in the same
transaction that records the deletion. The freed space is then overwritten rather than left in the
page, and the write-ahead log is folded back so the original text does not survive in a sidecar. If
that physical cleanup is unavailable after the commit, the command reports `cleanup pending`
instead of claiming byte erasure; a retry or the next store open recovers it.

**The row itself remains**, carrying no content: its id, its object, its slot, its state and its
timestamps. That keeps "why did Saya stop using that?" answerable, and means re-remembering the same
fact reports it was *previously forgotten* rather than silently resurrecting it.

If you need the row gone rather than emptied, that is not implemented. Deleting the state database
removes everything.

## When your schema changes

An item depends only on what it actually uses:

| Slot | Depends on |
| --- | --- |
| description, alias, grain | the object existing |
| default time column | that column existing, and still being a time column |
| column description, column role | that column existing |
| join rule | the local join keys existing (the table, when the rule has no keys) |
| metric definition | the underlying columns existing (the table, when the metric names none) |

So a colleague adding an unrelated column does **not** disturb a fact that never referred to it. That
matters more than it sounds: a memory feature that flags everything after every migration gets
ignored, and then it is worth nothing.

If the column a fact names disappears, or stops being the kind of column the fact assumed, the item
is invalid and stops reaching the model. It stays visible in `contracts list` and `contracts show` so
you can see what changed, and in `contracts queue` to keep, correct or forget.

**If the database cannot be reached, nothing is marked.** An unreadable schema is not evidence a
column is gone, and treating it as such would destroy knowledge over a network blip.

## Contradictions

Two conflicting values for a single-valued slot cannot both exist — the newer replaces the older when
you state it. There is no queue of disagreements to arbitrate, because the shape of the data prevents
the disagreement from being stored.

For multi-valued slots, several descriptions or aliases coexist by design; they are alternatives, not
rivals.

## If something goes wrong

`saya contracts list` shows every item Saya holds for the active profile with its state and whether
its dependency still holds. `saya contracts queue` shows what is pending review.

If the memory store is unavailable, queries and answers still work — memory degrades answer quality,
never availability. The turn says the store could not be read rather than pretending memory was
empty.

## The knowledge store: `/contracts <verb>`

In an interactive session the knowledge store is **one command, eight verbs**.
Each verb runs exactly the operation the headless `saya contracts` subcommand
of the same name runs — same store call, same output.

| Verb | What it does |
| --- | --- |
| `list` | Print every recalled contract for the active profile (bare `/contracts` is `list`) |
| `show <catalog.schema.object>` | Print one object's contract |
| `queue [limit]` | List the candidate claims awaiting review |
| `confirm <claim-id-prefix>` | Confirm one candidate, by the short `ki-…` prefix `/contracts` shows |
| `reject <claim-id-prefix>` | Reject one candidate |
| `confirm-all [--yes] [limit]` | Approve the whole review queue. Without `--yes` the queue is printed and nothing is approved; each candidate still gets the per-item validation `confirm` applies, so some may be refused and every decision is reported by id. **Knowledge claims only — never job approvals**, which are `/approve <id>` |
| `export <path>` | Write the context for another machine |
| `import <path>` | Read a context written elsewhere |

`/contracts <catalog.schema.object>` — a lone token that is not a verb — is
still a `show`, so the old one-token form keeps working.

Five older spellings keep working for one release as aliases of the same
operations, and each prints a one-line deprecation note naming its
replacement:

| Old spelling | New spelling |
| --- | --- |
| `/contract` | `/contracts` |
| `/queue` | `/contracts queue` |
| `/confirm` | `/contracts confirm` |
| `/reject` | `/contracts reject` |
| `/approve-all` | `/contracts confirm-all` (`/approve-all` was never about job approvals) |

`/remember <table> <kind> <value…>` and `/forget <claim-id>` are unchanged:
they are the store's own short verbs, not deprecated spellings. See
[memory.md](memory.md) for what a claim is and how recall uses it.
