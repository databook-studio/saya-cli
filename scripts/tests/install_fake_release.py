#!/usr/bin/env python3
"""Build a local fake release for the install-script tests.

The layout mirrors what the release workflow publishes: one archive per
platform named saya-<version>-<target triple>.(tar.gz|zip), each holding a
saya-<version>-<triple>/ directory, plus a SHA256SUMS manifest. The binary is a
stub; nothing is downloaded and nothing real is shipped.
"""
import argparse
import hashlib
import io
import tarfile
import zipfile
from pathlib import Path

UNIX_TRIPLES = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
]
WINDOWS_TRIPLES = ["x86_64-pc-windows-msvc"]


def add_tar(tar, name, data, mode=0o644):
    info = tarfile.TarInfo(name)
    info.size = len(data)
    info.mode = mode
    tar.addfile(info, io.BytesIO(data))


def build_tar(path, stage, version, traversal, symlink=False):
    stub = f"#!/bin/sh\necho 'saya fake {version}'\n".encode()
    with tarfile.open(path, "w:gz") as tar:
        if symlink:
            link = tarfile.TarInfo(f"{stage}/saya")
            link.type = tarfile.SYMTYPE
            link.linkname = "/bin/sh"
            tar.addfile(link)
        else:
            add_tar(tar, f"{stage}/saya", stub, 0o755)
        for doc in ("README.md", "LICENSE", "SECURITY.md"):
            add_tar(tar, f"{stage}/{doc}", b"doc\n")
        if traversal:
            add_tar(tar, "../escaped-by-archive", b"bad\n")


def build_zip(path, stage, version, traversal):
    with zipfile.ZipFile(path, "w") as zf:
        zf.writestr(f"{stage}/saya.exe", f"MZ fake {version}\n")
        for doc in ("README.md", "LICENSE", "SECURITY.md"):
            zf.writestr(f"{stage}/{doc}", "doc\n")
        if traversal:
            zf.writestr("../escaped-by-archive", "bad\n")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out")
    parser.add_argument("--version", default="0.9.9")
    parser.add_argument("--tamper", action="store_true",
                        help="alter every archive after SHA256SUMS is written")
    parser.add_argument("--traversal", action="store_true",
                        help="add an entry that escapes the extraction directory")
    parser.add_argument("--no-sums-entries", action="store_true",
                        help="write SHA256SUMS without any archive line")
    parser.add_argument("--symlink", action="store_true",
                        help="make the unix archives' saya entry a symlink")
    args = parser.parse_args()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    lines = []
    archives = []
    for triple in UNIX_TRIPLES + WINDOWS_TRIPLES:
        stage = f"saya-{args.version}-{triple}"
        windows = triple in WINDOWS_TRIPLES
        path = out / (stage + (".zip" if windows else ".tar.gz"))
        if windows:
            build_zip(path, stage, args.version, args.traversal)
        else:
            build_tar(path, stage, args.version, args.traversal, args.symlink)
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        lines.append(f"{digest}  {path.name}\n")
        archives.append(path)
    if args.no_sums_entries:
        lines = []
    (out / "SHA256SUMS").write_text("".join(lines), encoding="utf-8", newline="\n")
    if args.tamper:
        for path in archives:
            with path.open("ab") as handle:
                handle.write(b"tampered")


if __name__ == "__main__":
    main()
