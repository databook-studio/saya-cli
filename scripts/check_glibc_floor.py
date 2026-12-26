#!/usr/bin/env python3
"""Refuse a Linux binary that needs a newer glibc than Saya supports.

A binary built on a new runner image can bind to symbol versions only that image's glibc
has, and then does not start anywhere older. Weak versions are fine: the program copes
without them. usage: check_glibc_floor.py BINARY [FLOOR]
"""

import struct
import sys
from pathlib import Path

FLOOR = "2.35"
WEAK = 0x2


def number(version):
    return tuple(int(part) for part in version.split("."))


def text(data, offset):
    return data[offset : data.index(b"\0", offset)].decode()


def required(data):
    """The glibc versions a 64-bit little-endian ELF file cannot start without."""
    if data[:6] != b"\x7fELF\x02\x01":
        raise ValueError("not a 64-bit little-endian ELF file")
    (table,) = struct.unpack_from("<Q", data, 40)
    size, count, names = struct.unpack_from("<HHH", data, 58)
    sections = [struct.unpack_from("<IIQQQQIIQQ", data, table + i * size) for i in range(count)]
    by_name = {text(data, sections[names][4] + s[0]): s for s in sections}
    needs = by_name.get(".gnu.version_r")
    if needs is None:
        return set()
    strings = by_name[".dynstr"][4]
    found, entry, more = set(), needs[4], 1
    while more:
        _, total, _, first, more = struct.unpack_from("<HHIII", data, entry)
        at = entry + first
        for _ in range(total):
            _, flags, _, name, step = struct.unpack_from("<IHHII", data, at)
            version = text(data, strings + name)
            if version.startswith("GLIBC_") and version[6:7].isdigit() and not flags & WEAK:
                found.add(version[6:])
            at += step
        entry += more
    return found


def too_new(versions, floor=FLOOR):
    return sorted((v for v in versions if number(v) > number(floor)), key=number)


def main(arguments):
    path, floor = arguments[0], arguments[1] if len(arguments) > 1 else FLOOR
    versions = required(Path(path).read_bytes())
    bad = too_new(versions, floor)
    if bad:
        print(f"{path} needs glibc {bad[-1]}; the newest allowed is {floor}", file=sys.stderr)
        return 1
    print(f"{path}: needs glibc {max(versions, key=number, default='none')}, allowed {floor}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
