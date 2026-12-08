# saya TUI style guide

saya uses a warm, low-chroma palette, a single accent used sparingly, secondary
content that recedes, and status colours that carry meaning. Its interface has a
project-owned visual system: iris violet is the signature accent, with distinct
colours for user input, supporting text, and status.

## Palette

| Name | Hex | Role |
| --- | --- | --- |
| **Iris (accent)** | `#9d8bf5` | saya's signature — brand mark, **assistant**, input border, focus, scrollbar, selection |
| Blue | `#6eaae6` | **User** turns (a cool secondary, so the accent stays saya's) |
| Text | `#faf9f5` | Primary foreground (assistant body) |
| Neutral gray (secondary) | `#969696` | Tool/step lines, the SQL echo, hints, timestamps, provider/model |
| Green (success) | `#6ec878` | Passing checks, `read-only` approval, `sharing:off` (data stays local) |
| Amber (warning) | `#f0b450` | `ask` approval, the approval-panel border, `sharing:on` (data sent to provider), caution |
| Red (error) | `#f06e78` | Failures, `never` and `bypass` approval |
| Code blue | `#7fb5d6` | Inline `` `code` `` in answers |
| Status/badge bg | `#1c1c1e` | Status-bar strip (a neutral dark grey) |
| Base bg reference | `#141413` | Terminal background it's tuned against |

## Principles

- **One accent, used sparingly.** Iris marks the brand, the assistant, and the active
  input border — not large fills. A little accent goes a long way; overusing it reads
  as an alert.
- **The accent belongs to saya, not you.** The signature colour is the *assistant*;
  the user is a cooler blue so the two turns read as distinct without competing for the
  brand colour.
- **Secondary content recedes.** Tool/step lines, the SQL echo, and hints sit in warm
  gray so the answer is what stands out.
- **Status is coded by meaning, not decoration.** Green = safe/success, amber = needs
  attention, red = error. Approval mode follows this: read-only green, ask amber, never and
  bypass red — a mode that runs every call without asking is the danger its colour says.
- **Re-tintable.** Everything keys off a small set of named constants in
  `ui/theme.rs`; changing saya's signature is a one-line edit to the `ACCENT` constant.

## Mapping to the code (`crates/saya-cli/src/interactive/tui/ui/theme.rs`)

| Element | Colour |
| --- | --- |
| `ACCENT` const → input border, splash title, scrollbar thumb, popup/picker/help borders, profile segment, bullets | Iris `#9d8bf5` |
| Assistant rail | Iris `#9d8bf5` |
| User rail + user text | Blue `#6eaae6` |
| Assistant body text | `#faf9f5` (terminal default light) |
| Tool lines / SQL echo / system lines / hints / provider·model | Neutral gray `#969696` |
| Error lines | Red `#f06e78` |
| Status-bar background | `#1c1c1e` |
| Status: approval read-only / ask / never / bypass | Green `#6ec878` / Amber `#f0b450` / Red `#f06e78` / Red `#f06e78` |
| Status: sharing on / off | Amber `#f0b450` (data sent to provider) / Green `#6ec878` (data stays local) |
| Approval panel border | Amber `#f0b450` |
| Inline `code` in answers | Code blue `#7fb5d6` |
| Selection-mode badge | Iris bg, black text |

Tuned for dark terminals (the common case). A light palette lives beside it
behind the same accessors — selected via `[ui] theme = "light"` or
`--theme light` — with deeper hues that keep the same semantic mapping
(iris accent, blue user, neutral-gray secondary, green/amber/red status) legible
on a light ground. `auto` asks the terminal for its background (OSC 11), then
honours `COLORFGBG`, and falls back to dark. Three more themes sit behind the
same accessors: `ansi` (the terminal's own 16 colours, no RGB), and
`dark-colorblind` / `light-colorblind` (blue and orange instead of green and
red). Chrome is neutral grey, and a diff's added and removed lines paint a
tinted ground behind the whole line.
