#!/usr/bin/env python3
"""Tests for the no-database dependency check."""

import subprocess
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import check_no_database_deps as check

TREE = """saya-cli v0.5.9 (/work/crates/saya-cli)
saya-store v0.5.9 (/work/crates/saya-store)
sqlx v0.8.6
sqlx-sqlite v0.8.6
libsqlite3-sys v0.30.1
"""


class ForbiddenTests(unittest.TestCase):
    def test_package_names_take_the_first_field(self):
        self.assertEqual(
            check.package_names(TREE),
            {"saya-cli", "saya-store", "sqlx", "sqlx-sqlite", "libsqlite3-sys"},
        )

    def test_the_local_state_store_sqlite_is_allowed(self):
        self.assertEqual(check.forbidden(check.package_names(TREE)), [])

    def test_connectors_and_drivers_are_forbidden(self):
        names = {"saya-connectors", "sqlx-postgres", "sqlx-mysql", "duckdb", "snowflake-api"}
        self.assertEqual(check.forbidden(names), sorted(names))

    def test_unrelated_packages_are_allowed(self):
        self.assertEqual(check.forbidden({"reqwest", "tokio", "ratatui"}), [])


class NoDatabaseBuildTests(unittest.TestCase):
    def test_the_no_database_build_links_no_database_support(self):
        result = subprocess.run(
            [sys.executable, str(SCRIPTS / "check_no_database_deps.py")],
            capture_output=True,
            text=True,
            cwd=SCRIPTS.parent,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
