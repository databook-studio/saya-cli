"""The glibc floor check reads an ELF file's needs and refuses what is too new."""

import importlib.util
import struct
import tempfile
import unittest
from pathlib import Path

PATH = Path(__file__).resolve().parents[1] / "check_glibc_floor.py"
SPEC = importlib.util.spec_from_file_location("check_glibc_floor", PATH)
floor = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(floor)


def elf(versions):
    """A file with only what the check reads: `versions` is (name, weak) pairs."""
    names, offsets = b"\0", []
    for name, _ in versions:
        offsets.append(len(names))
        names += name.encode() + b"\0"
    needs = struct.pack("<HHIII", 1, len(versions), 0, 16, 0)
    for i, (_, weak) in enumerate(versions):
        step = 16 if i + 1 < len(versions) else 0
        needs += struct.pack("<IHHII", 0, 2 if weak else 0, i + 2, offsets[i], step)
    titles = b"\0.dynstr\0.gnu.version_r\0.shstrtab\0"
    body, sections = b"", [(0, 0)]
    for part in (names, needs, titles):
        sections.append((64 + len(body), len(part)))
        body += part
    title = [0, 1, 9, 24]
    header = b"\x7fELF\x02\x01".ljust(40, b"\0") + struct.pack("<Q", 64 + len(body))
    header = header.ljust(58, b"\0") + struct.pack("<HHH", 64, 4, 3)
    table = b"".join(
        struct.pack("<IIQQQQIIQQ", title[i], 0, 0, 0, at, size, 0, 0, 0, 0)
        for i, (at, size) in enumerate(sections)
    )
    return header + body + table


class GlibcFloor(unittest.TestCase):
    def test_a_required_version_above_the_floor_is_refused(self):
        data = elf([("GLIBC_2.34", False), ("GLIBC_2.43", False)])
        self.assertEqual(floor.too_new(floor.required(data)), ["2.43"])

    def test_a_weak_version_and_other_libraries_do_not_count(self):
        data = elf([("GLIBC_2.35", False), ("GLIBC_2.39", True), ("GCC_4.2.0", False)])
        self.assertEqual(floor.required(data), {"2.35"})
        self.assertEqual(floor.too_new(floor.required(data)), [])

    def test_versions_compare_as_numbers(self):
        self.assertEqual(floor.too_new({"2.4", "2.17", "2.100"}), ["2.100"])

    def test_the_command_fails_on_a_binary_that_is_too_new(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "saya"
            path.write_bytes(elf([("GLIBC_2.43", False)]))
            self.assertEqual(floor.main([str(path)]), 1)
            self.assertEqual(floor.main([str(path), "2.43"]), 0)

    def test_another_kind_of_file_is_an_error(self):
        with self.assertRaises(ValueError):
            floor.required(b"MZ" + bytes(100))


if __name__ == "__main__":
    unittest.main()
