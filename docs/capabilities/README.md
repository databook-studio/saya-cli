# Capabilities

Saya is a general terminal agent. Its core harness runs the loop: it takes a request, calls a model, asks for your approval when a call needs it, and records the session. What it can *do* comes from capabilities the harness loads. Databases are the first and deepest of them.

A capability can contribute tools the model may call, the context those tools need, and the policy that governs them. In the code this is the run plugin contract: a plugin supplies tool definitions, an executor, untrusted context and turn policy to a run. The database capability is built that way today. Tools are advertised on demand, when the request or configuration gives evidence for them, so a capability that is not needed adds nothing to a request.

| Capability | What it adds | Page |
| --- | --- | --- |
| Databases | read-only SQL over PostgreSQL, MySQL, SQLite, Snowflake, ClickHouse and BigQuery, with schema discovery, bounds and provenance | [databases.md](databases.md), [connections](databases-connections.md) |
| Files and shell | read, search and edit files; run commands, with approvals | [files-and-shell.md](files-and-shell.md) |
| Web | fetch a page; search the web through a configured backend | [web.md](web.md) |
| MCP | tools from MCP servers, and Saya's own tools served over MCP | [mcp.md](mcp.md) |
| Editors | Saya as the agent inside an editor, over the Agent Client Protocol | [editors.md](editors.md) |
| Hooks | your own commands at points in an agent's life | [hooks.md](hooks.md) |
| Helpers and jobs | tracked units of work and bounded helper agents | [helpers-and-jobs.md](helpers-and-jobs.md), [job lifecycle](jobs-lifecycle.md) |
| Skills | folders of instructions the model loads only when needed | [skills.md](skills.md) |
| Memory | facts Saya learns about your data and recalls later | [memory.md](memory.md) |

Which tools a session offers is yours to narrow: see `[tools] allow` in [tools and permissions](../reference/config-tools.md). How a call is approved is covered in [approvals and modes](../using/approvals-and-modes.md).
