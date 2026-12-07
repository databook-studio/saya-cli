# Recording the docs media

`record.sh` rebuilds the README and docs clips from scratch, with a scripted
terminal driving the real `saya` TUI.

```bash
MEDIA_SAYA_BIN=/path/to/saya scripts/media/record.sh all     # or: hero, clip-coding, ...
```

For each clip it builds an isolated home, a throwaway Python project with one
failing test, and the synthetic demo database (`build-env.sh`); records the
session with `asciinema` driven by an `expect` script (`<clip>.exp`, helpers in
`lib.exp`); speeds up the model waits (`retime.py`); renders the GIF with `agg`;
and prints the size and duration. Six review frames per clip land in
`target/tmp-media/frames/<clip>/` (not committed).

Needs `asciinema`, `agg`, `ffmpeg`, `expect`, `python3`, and an OpenRouter key.
The key is read only inside the recording command, from
`~/.saya-orchestration/openrouter-env.sh` (override with `MEDIA_ENV_FILE`); it is
never written to a script, cast or GIF. Variables: `MEDIA_MODEL` (default
`openai/gpt-4.1-mini`), `MEDIA_BASE`, `MEDIA_OUT`.

Real model calls make takes differ; re-run a clip if a take looks wrong.
