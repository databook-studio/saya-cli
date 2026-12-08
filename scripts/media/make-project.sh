#!/usr/bin/env bash
# Build the throwaway project the coding clips work in: a tiny Python CLI with
# one failing test. Usage: make-project.sh <dir>
set -euo pipefail
dir="$1"
rm -rf "$dir"
mkdir -p "$dir/weather" "$dir/tests"
cd "$dir"

cat > weather/__init__.py <<'PY'
"""Tiny weather helpers."""
PY

cat > weather/convert.py <<'PY'
def c_to_f(celsius):
    """Convert degrees Celsius to degrees Fahrenheit."""
    return celsius * 9 / 5 - 32


def f_to_c(fahrenheit):
    """Convert degrees Fahrenheit to degrees Celsius."""
    return (fahrenheit - 32) * 5 / 9
PY

cat > weather/cli.py <<'PY'
import sys

from weather.convert import c_to_f


def main(argv):
    celsius = float(argv[1])
    print(f"{celsius:g} C = {c_to_f(celsius):g} F")


if __name__ == "__main__":
    main(sys.argv)
PY

cat > tests/test_convert.py <<'PY'
import unittest

from weather.convert import c_to_f, f_to_c


class ConvertTests(unittest.TestCase):
    def test_boiling_point(self):
        self.assertEqual(c_to_f(100), 212)

    def test_freezing_point(self):
        self.assertEqual(c_to_f(0), 32)

    def test_round_trip(self):
        self.assertAlmostEqual(f_to_c(c_to_f(21)), 21)


if __name__ == "__main__":
    unittest.main()
PY

touch tests/__init__.py
printf "__pycache__/\n" > .gitignore

cat > README.md <<'MD'
# weather-cli

Convert temperatures. Run the tests with `python3 -m unittest`.
MD

git init -q .
git config user.email demo@example.invalid
git config user.name demo
git add -A
git commit -q -m "Initial commit"
