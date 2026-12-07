# Analysis work

Analysis in Saya is a question asked in plain language and answered from your data: a database through the [database capability](../capabilities/databases.md), or data files through a job. This page is the workflow; the linked pages hold the detail.

## Ask a database

Select a connection profile (`saya --profile <name>`, or `/connect <profile>` in a session), then ask. Saya inspects the schema, then runs bounded, read-only SQL. Every result carries an evidence line that names the connection, the row count and an execution id, so an answer can be traced to the query that produced it. See [databases](../capabilities/databases.md) for the read-only layers, the bounds and provenance, and [database connections](../capabilities/databases-connections.md) for setting up profiles.

To query several databases in one session, add read-only connections with `--include-profile <name>` at launch or `/include <profile>` in a session. Saya inspects each connection separately and combines the findings in its answer.

You can also run SQL yourself:

```text
/sql SELECT status, COUNT(*) FROM customers GROUP BY status
```

## Files: CSV, Parquet and more

Data files are analysed by a job rather than a connection. When the workspace holds data files and the `duckdb` CLI is on `PATH`, Saya analyses them with DuckDB through its `shell` tool, read-only. The routing, the supported file types and what happens without `duckdb` are described under [Files (CSV, Parquet)](../capabilities/databases.md#files-csv-parquet). Jobs are covered in [helpers and jobs](../capabilities/helpers-and-jobs.md).

## Charts and exports

`/chart` re-runs the last query and renders the fresh result as an HTML chart (see [slash commands](../reference/slash-commands.md#charting-a-query-chart)). `/export` writes the last query's result to a CSV, JSON or Markdown file; a `.md` path writes a Markdown report.

## Saved investigations

A saved investigation is a named question you can re-run, with parameters, and export. See [saved investigations](investigations.md).

## What Saya remembers

Saya can learn facts about your database that are not in its schema, and recall them on later questions. See [memory](../capabilities/memory.md).
