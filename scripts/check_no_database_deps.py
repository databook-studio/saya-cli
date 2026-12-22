#!/usr/bin/env python3
"""Fail when the no-database build of `saya-cli` links any database support.

`saya-cli --no-default-features` is the everyday-agent build. Its normal
dependency graph must contain no connector crate and no database driver. The
local state store (sessions, audit, preferences) keeps SQLite through `sqlx`,
so `sqlx`, `sqlx-sqlite`, and `libsqlite3-sys` are allowed; every other driver
is not.
"""

import subprocess
import sys

PACKAGE = "saya-cli"

# Exact package names that must be absent.
FORBIDDEN_EXACT = frozenset(
    {
        "saya-connectors",
        "sqlparser",
        "sqlx-postgres",
        "sqlx-mysql",
        "postgres",
        "postgres-protocol",
        "postgres-types",
        "tokio-postgres",
        "mysql",
        "mysql_async",
        "mysql_common",
        "rusqlite",
        "duckdb",
        "libduckdb-sys",
        "snowflake-api",
        "clickhouse",
        "gcp-bigquery-client",
    }
)

# Name prefixes that must be absent.
FORBIDDEN_PREFIXES = ("snowflake", "clickhouse", "bigquery", "duckdb")


def package_names(tree_output: str) -> set[str]:
    """Package names from `cargo tree --prefix none -f '{p}'` output."""
    names = set()
    for line in tree_output.splitlines():
        fields = line.split()
        if fields:
            names.add(fields[0])
    return names


def forbidden(names) -> list[str]:
    """The names in `names` that are database support, sorted."""
    return sorted(
        name
        for name in names
        if name in FORBIDDEN_EXACT or name.startswith(FORBIDDEN_PREFIXES)
    )


def tree_command(package: str = PACKAGE) -> list[str]:
    return [
        "cargo", "tree", "-p", package, "--no-default-features",
        "-e", "normal", "--prefix", "none", "--locked", "-f", "{p}",
    ]


def main() -> int:
    result = subprocess.run(tree_command(), capture_output=True, text=True)
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        return 2
    names = package_names(result.stdout)
    found = forbidden(names)
    if found:
        print("database support in the no-database build:")
        for name in found:
            print(f"  {name}")
        return 1
    print(f"ok: {len(names)} packages, no database support")
    return 0


if __name__ == "__main__":
    sys.exit(main())
