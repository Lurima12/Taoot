#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""C2 gate: every long option in the bundled scrcpy help must have a matrix row.

Usage:
    python3 scripts/check_option_matrix.py [help-file]

The default help snapshot is docs/scrcpy-help-5.0.txt. Refresh it with the
command in docs/OPTION-MATRIX.md whenever scrcpy is upgraded.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def long_options(text: str) -> set[str]:
    return set(re.findall(r"--[a-z0-9][a-z0-9-]*", text))


def main() -> int:
    help_path = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "docs" / "scrcpy-help-5.0.txt"
    matrix_path = ROOT / "docs" / "OPTION-MATRIX.md"

    help_options = long_options(help_path.read_text())
    rows = []
    for line in matrix_path.read_text().splitlines():
        match = re.match(r"\| `(--[a-z0-9-]+)` \|", line)
        if match:
            rows.append(match.group(1))

    listed = set(rows)
    missing = sorted(help_options - listed)
    stale = sorted(listed - help_options)
    duplicates = sorted({option for option in rows if rows.count(option) > 1})
    problems = False

    if missing:
        problems = True
        print("Missing from docs/OPTION-MATRIX.md:")
        for option in missing:
            print(f"  {option}")
    if stale:
        problems = True
        print("Listed but not in the help snapshot (stale):")
        for option in stale:
            print(f"  {option}")
    if duplicates:
        problems = True
        print("Duplicate rows:")
        for option in duplicates:
            print(f"  {option}")

    if problems:
        return 1

    print(f"OK: {len(listed)} long options covered")
    return 0


if __name__ == "__main__":
    sys.exit(main())
