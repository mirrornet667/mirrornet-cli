# Wave issue backlog: mirrornet-cli

Copy each section into a GitHub issue. PRs should say `Closes #<n>`. Complexity maps to Drips Wave points: Trivial 100 · Medium 150 · High 200.

Every issue starts from the same setup and must keep CI green:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

---

## High · Harden `serve` simulate/send against real SDK clients

**Context:** `mirrornet serve` already exposes a loopback JSON-RPC subset for the TypeScript helpers. Integrators using `@stellar/stellar-sdk` still hit gaps (auth, footprint encoding, error shapes) that make JS tests brittle.

**Scope:**

- Align `simulateTransaction` / `sendTransaction` / `getLedgerEntries` / `getLatestLedger` / `getHealth` / `getNetwork` response shapes with current Stellar RPC.
- Keep binding to `127.0.0.1` only; document the supported method list in README.
- Add fixture-driven unit tests for each method (no live network).

**Acceptance criteria:**

- [ ] A recorded SDK `simulateTransaction` request against a warm fork returns a parseable simulation result.
- [ ] Unsupported methods return a clear JSON-RPC error (not a panic).
- [ ] README lists supported methods and known gaps.

**Test:** `cargo test --locked --workspace`

---

## High · Prefetch command for offline CI

**Context:** CI often cannot call public RPC. Teams want to warm `.mirrornet/cache/<network>/<ledger>/` once and replay with `--offline`.

**Scope:**

- Add `mirrornet prefetch --network … --rpc-url … --contract C… --keys keys.yaml [--pin-ledger N]`.
- Resolve keys from YAML (instance + code + listed contract-data keys), fetch via batched `getLedgerEntries`, write disk cache + meta.
- Document YAML key shapes; reuse the CLI’s existing cache layout.

**Acceptance criteria:**

- [ ] After prefetch, `mirrornet invoke … --pin-ledger N --offline` succeeds for a read-only call covered by the keys file.
- [ ] Unit test with a fake `LedgerRpc` and a fixture YAML.
- [ ] README section + CHANGELOG entry.

**Test:** `cargo test --locked --workspace`

---

## Medium · Time travel (advance ledger / timestamp on the fork)

**Context:** Some contracts gate behaviour on ledger sequence or timestamp. Today the fork pin is fixed for the process.

**Scope:**

- Add `Fork::advance_ledger(n)` / CLI `mirrornet invoke --advance-ledgers N` (or a dedicated subcommand) that bumps sequence and timestamp without contacting RPC.
- Warn when advancing past TTLs of cached temporary entries.
- Document that advanced state is local-only.

**Acceptance criteria:**

- [ ] Unit test: after advance, `env.ledger().sequence()` reflects the bump.
- [ ] Temporary entries past TTL are treated as absent on next read.
- [ ] README notes the semantics.

**Test:** `cargo test --locked -p mirrornet --test unit`

---

## Medium · Impersonation UX for multi-signer auth trees

**Context:** `--as` mocks auth for listed addresses. Nested contract-to-contract auth still surprises users when a required signer is missing from the list.

**Scope:**

- Surface a clear error listing recorded auth addresses vs `--as` when invocation fails for auth.
- Optionally add `--as-all-recorded` for tests that want full mock auth after a dry recording pass.
- Document limitations (no real signatures; local fork only).

**Acceptance criteria:**

- [ ] Failure message names missing impersonated addresses.
- [ ] Unit/fixture coverage for a two-address auth tree.
- [ ] SECURITY.md / README updated.

**Test:** `cargo test --locked --workspace`

---

## Medium · Staleness warnings and cache stats polish

**Context:** Entries fetched after the pin can be newer than the pin (`lastModifiedLedgerSeq`). Cache stats exist but are easy to miss in CI logs.

**Scope:**

- Promote pin-staleness warnings into the `invoke` JSON report consistently.
- Extend `mirrornet cache stats` with total bytes, entry counts per durability, and oldest/newest `lastModified`.
- Optional `--fail-on-stale` for CI.

**Acceptance criteria:**

- [ ] Fixture where `lastModified > pin` appears in report warnings.
- [ ] `cache stats` JSON schema documented in README.
- [ ] `--fail-on-stale` exits non-zero when warnings are present.

**Test:** `cargo test --locked -p mirrornet --test unit`

---

## Trivial · Document CLI exit codes and JSON report schema

**Context:** CI parsers need a stable contract for `mirrornet invoke --json` and process exit codes.

**Scope:**

- Add a README section listing exit codes and each top-level JSON field from `invoke`.
- Add a golden/snapshot unit test locking the shape for a fixture call.

**Acceptance criteria:**

- [ ] README section present.
- [ ] Snapshot/golden test fails if a field is renamed without updating the test.

**Test:** `cargo test --locked -p mirrornet`

---

## Trivial · Example: testnet SAC decimals via `mirrornet invoke`

**Context:** The mainnet `read_mainnet` example is opt-in. A short testnet README snippet lowers the bar for first-time users.

**Scope:**

- Document a testnet Friendbot-free read-only `decimals` invoke against a well-known SAC.
- Add an ignored live test parallel to `tests/live.rs` for testnet.

**Acceptance criteria:**

- [ ] README quick-start includes the testnet command.
- [ ] `cargo test --locked -p mirrornet --test live -- --ignored` documents both networks.

**Test:** docs review + ignored test compiles
