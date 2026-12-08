#!/usr/bin/env python3
"""Speed up marked spans of an asciicast (v3) so slow model waits fit a short clip.

usage: retime.py <in.cast> <marks-file> <out.cast> [factor]

The marks file holds lines "<ms> begin" / "<ms> end" written by lib.exp
(`fast_begin` / `fast_end`), in milliseconds since the program was spawned.
Events inside a span are replayed `factor` times faster (default 5).
"""
import json
import sys


def read_spans(path):
    spans, start = [], None
    try:
        lines = open(path).read().split("\n")
    except FileNotFoundError:
        return spans
    for line in lines:
        if not line.strip():
            continue
        ms, kind = line.split()
        t = int(ms) / 1000.0
        if kind == "begin":
            start = t
        elif kind == "end" and start is not None:
            spans.append((start, t))
            start = None
    if start is not None:
        spans.append((start, float("inf")))
    return spans


def warp(t, spans, factor):
    out, shift = t, 0.0
    for a, b in spans:
        if t <= a:
            break
        inside = min(t, b) - a
        shift += inside * (1 - 1 / factor)
    return out - shift


def main():
    src, marks, dst = sys.argv[1:4]
    factor = float(sys.argv[4]) if len(sys.argv) > 4 else 5.0
    spans = read_spans(marks)
    with open(src) as f:
        header = f.readline()
        events = [json.loads(line) for line in f if line.strip()]
    absolute, t = [], 0.0
    for e in events:
        t += e[0]
        absolute.append([t] + e[1:])
    # The cast clock starts a little before the program does; the first output
    # event is the program's start.
    offset = absolute[0][0] if absolute else 0.0
    spans = [(a + offset, b + offset) for a, b in spans]
    prev, out = 0.0, []
    for e in absolute:
        nt = warp(e[0], spans, factor)
        out.append([round(max(nt - prev, 0.0), 4)] + e[1:])
        prev = max(nt, prev)
    with open(dst, "w") as f:
        f.write(header)
        for e in out:
            f.write(json.dumps(e, ensure_ascii=False) + "\n")


main()
