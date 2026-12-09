# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/) and the project uses semantic versioning.

## [Unreleased]

### Added
- `mirrornet` crate: lazy `MirrorSnapshotSource` (RPC fetch with disk cache and ledger pin), `fork()` API
  returning a soroban `Env`, `invoke` and a minimal `serve` JSON-RPC.
- `mirrornet` binary with `invoke`, `serve`, and `cache stats|clear` subcommands.
- Wave packaging: README quick start, `docs/ISSUES.md` backlog, CI, SECURITY, CONTRIBUTING.
