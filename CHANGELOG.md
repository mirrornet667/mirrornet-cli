# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/) and the project uses semantic versioning.

## [Unreleased]

### Added
- `mirrornet` crate: lazy `MirrorSnapshotSource` (RPC fetch with disk cache and ledger pin), `fork()`
  returning a soroban `Env`, `invoke` and a JSON-RPC server subset.
- `mirrornet` binary with `invoke`, `serve` and `cache stats|clear`.
- Offline replay tests on captured mainnet state: a Blend supply and a native asset transfer.
- Documentation under `docs/`, including the Wave issue list and `scripts/create-issues.sh`.

### Fixed
- The forked ledger uses a base reserve of 0.5 XLM, so native transfers respect account reserves.
- `mirrornet_fundAccount` rejects a balance below the account's minimum balance, which the network
  would not allow.
