# Contributing

Open tasks are in [docs/wave-issues.md](docs/wave-issues.md). Comment on an issue before starting so
work is not duplicated.

Use stable Rust and run these before opening a pull request:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Include a regression test when changing cache, ledger decoding or fork behaviour. Behaviour that
depends on real network state belongs in `crates/mirrornet/tests/replay.rs` with a captured fixture.

In the pull request, write `Closes #<issue>` and describe any change to cache layout or network
reads. Report network and ledger without private endpoints or API keys. See
[SECURITY.md](SECURITY.md) for sensitive reports.
