## What

## Why

## Tests

<!-- The failing test you added first, and what it covers. -->

## Checklist

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo nextest run --workspace --locked` (or `cargo test --workspace --locked`)
- [ ] `cargo test --workspace --doc --locked`
- [ ] `cargo audit --deny warnings` (when dependencies changed)
- [ ] No secrets, session data, or raw database rows in the diff
