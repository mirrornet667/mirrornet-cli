# Guide: CI maintainers

Public RPC endpoints are rate limited and state changes between runs. Capture the state once, commit
it, and replay it offline.

## Capture

```sh
mirrornet invoke --contract C... --fn <name> --cache-dir fixtures/forks
ls fixtures/forks/mainnet        # the ledger number to pin
```

## Replay

```sh
mirrornet invoke --contract C... --fn <name> --cache-dir fixtures/forks \
  --pin-ledger <ledger> --offline
```

A read that was not captured fails with the missing ledger key; nothing is fetched. Capture and replay
must use the same calls and arguments, because different arguments can read different entries.

Rust tests use `ForkConfig::offline(network, cache_dir, ledger)`. This repository's
[`tests/replay.rs`](https://github.com/mirrornet667/mirrornet-cli/blob/main/crates/mirrornet/tests/replay.rs)
shows the pattern, including an environment variable that re-captures the fixtures.

## Notes

- Cache files hold public ledger data as base64 XDR. They never contain your RPC URL.
- `mirrornet cache stats` shows entry counts and sizes. The Blend supply fixture is about 180 KB.
- Capture again after a protocol upgrade.
