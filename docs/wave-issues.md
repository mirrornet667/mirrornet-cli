# Wave issues

Open tasks for contributors, each sized to fit one Wave sprint. Complexity maps to Drips Wave
points: Trivial 100, Medium 150, High 200. A pull request should say `Closes #<issue number>`.

Every change must keep these green:

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Maintainers create the issues with `scripts/create-issues.sh` (`--dry-run` to preview).

---

## feat(cli): add a prefetch command that warms the cache from a keys file

- Complexity: High (200)
- Type: feature

### Summary

CI jobs often should not call a public RPC. Today the cache is warmed only by running the calls
you want to replay. A `prefetch` command would capture contract instances, code and listed data
keys ahead of time: `mirrornet prefetch --contract C... --keys keys.yaml [--pin-ledger N]`.

Affected files: `crates/mirrornet-cli/src/main.rs`, a new `crates/mirrornet/src/prefetch.rs`,
`crates/mirrornet/src/source.rs` (`lookup_many` already batches), `README.md`.

### Acceptance Criteria

- [ ] The keys file format is documented and covers instance, code and contract data keys (ScVal JSON, durability).
- [ ] `--contract` alone fetches the instance and the Wasm it points to.
- [ ] After `prefetch`, `invoke --offline --pin-ledger N` succeeds for a call covered by the keys.
- [ ] Tests use an in-memory `LedgerRpc` and need no network.

### Tech Stack

Rust, clap, stellar-xdr. Test: `cargo test --locked --workspace`.

---

## feat(serve): support ExtendFootprintTtl and RestoreFootprint operations

- Complexity: High (200)
- Type: feature

### Summary

`simulateTransaction` and `sendTransaction` accept only `InvokeHostFunction`. Tests that exercise
archival cannot extend or restore entries on the fork. `soroban-simulation` provides simulation
for both operations.

Affected files: `crates/mirrornet/src/serve.rs` (`parse_call`), `crates/mirrornet/src/state.rs`.

### Acceptance Criteria

- [ ] Both operations can be simulated and return `transactionData` and `minResourceFee`.
- [ ] Sending them updates `liveUntilLedgerSeq` as reported by `getLedgerEntries`.
- [ ] Offline tests cover an extend and a restore.

### Tech Stack

Rust, soroban-simulation 30, stellar-xdr. Test: `cargo test --locked --workspace`.

---

## feat(serve): add getEvents for events of applied transactions

- Complexity: High (200)
- Type: feature

### Summary

Indexers and front ends read contract events through `getEvents`, which `serve` does not offer.
The events of each applied transaction are already produced by `ForkState::execute`; they need to
be stored and returned with Stellar RPC's filtering and response shape.

Affected files: `crates/mirrornet/src/serve.rs`, `README.md`, `docs/reference/rpc-methods.md`.

### Acceptance Criteria

- [ ] Events of successful `sendTransaction` calls are returned, filtered by contract id and topics.
- [ ] `mirrornet_reset` clears them.
- [ ] A response is parsed by `rpc.Server.getEvents` from `@stellar/stellar-sdk` 17 (recorded as a test fixture).

### Tech Stack

Rust, JSON-RPC. Test: `cargo test --locked --workspace`.

---

## feat(fork): advance the ledger sequence and timestamp on a fork

- Complexity: Medium (150)
- Type: feature

### Summary

Contracts that gate on time or ledger number cannot be tested past the pinned ledger through
`invoke` or `serve`. Add a local-only advance that moves both values without contacting RPC.

Affected files: `crates/mirrornet/src/state.rs` (`ForkState::ledger_info`), `serve.rs`
(a `mirrornet_advanceLedger` method), `crates/mirrornet-cli/src/main.rs` (`--advance-ledgers`).

### Acceptance Criteria

- [ ] After an advance, simulation and execution see the new sequence and timestamp.
- [ ] Temporary entries whose TTL has passed read as absent.
- [ ] `mirrornet_reset` returns to the pinned ledger.

### Tech Stack

Rust, soroban-env-host `LedgerInfo`. Test: `cargo test --locked --workspace`.

---

## feat(serve): add mirrornet_setTrustline to hold classic assets locally

- Complexity: Medium (150)
- Type: feature

### Summary

A freshly funded account on the fork cannot receive USDC or any other classic asset, because
`changeTrust` is a classic operation that `serve` does not apply. A fork-only method that creates
or updates a trustline with a chosen balance makes token tests possible from JavaScript.

Affected files: `crates/mirrornet/src/serve.rs` (next to `fund`).

### Acceptance Criteria

- [ ] `mirrornet_setTrustline` accepts an account, asset code, issuer and balance.
- [ ] The asset contract's `balance` and `transfer` work for that account afterwards.
- [ ] The account's subentry count and reserve are updated.
- [ ] An offline test covers it with a committed fixture.

### Tech Stack

Rust, stellar-xdr `TrustLineEntry`. Test: `cargo test --locked -p mirrornet --test replay`.

---

## feat(serve): report ledger entry changes in transaction meta

- Complexity: Medium (150)
- Type: feature

### Summary

`getTransaction` returns `resultMetaXdr` with the return value, events and diagnostics, but the
ledger entry change lists are empty. Clients that derive balance or storage changes from meta see
nothing. `Execution::changes` already holds the before and after entries.

Affected files: `crates/mirrornet/src/serve.rs` (`transaction_meta`).

### Acceptance Criteria

- [ ] Created, updated and removed entries appear as `LedgerEntryChange` values in operation meta.
- [ ] A test decodes the meta of a native transfer and finds both account updates.

### Tech Stack

Rust, stellar-xdr `TransactionMetaV4`. Test: `cargo test --locked -p mirrornet --test replay`.

---

## ci: publish prebuilt mirrornet binaries for tagged releases

- Complexity: Medium (150)
- Type: ci

### Summary

Installing needs a full Rust build of the Soroban host, which is slow in CI. A release workflow
that uploads binaries for Linux, macOS and Windows lets JavaScript projects download one instead.

Affected files: a new `.github/workflows/release.yml`, `README.md`.

### Acceptance Criteria

- [ ] Pushing a `v*` tag builds and attaches archives with SHA-256 checksums.
- [ ] README documents installing from a release and verifying the checksum.

### Tech Stack

GitHub Actions, cargo. Test: run the workflow on a fork with a pre-release tag.

---

## fix(rpc): retry transport errors and honour Retry-After

- Complexity: Trivial (100)
- Type: fix

### Summary

`HttpRpc::call` retries HTTP 429 and 5xx with a fixed backoff, but a dropped connection or a
timeout fails at once, and a `Retry-After` header is ignored.

Affected files: `crates/mirrornet/src/rpc.rs`, `crates/mirrornet/tests/unit.rs`.

### Acceptance Criteria

- [ ] Connection errors and timeouts are retried with the same attempt limit.
- [ ] `Retry-After` in seconds is used when present, with an upper bound.
- [ ] The RPC URL still never appears in error messages.
- [ ] A local stub server test covers both.

### Tech Stack

Rust, ureq 3, tiny_http. Test: `cargo test --locked -p mirrornet --test unit`.

---

## fix(invoke): list every address that still needs --as

- Complexity: Trivial (100)
- Type: fix

### Summary

When a call needs authorization from several addresses, `invoke` reports only the first missing
one, so users add `--as` flags one run at a time.

Affected files: `crates/mirrornet/src/invoke.rs` (`run`).

### Acceptance Criteria

- [ ] The error names all missing addresses once each, with the matching `--as` flags.
- [ ] A test covers a call that needs two signers.

### Tech Stack

Rust. Test: `cargo test --locked --workspace`.

---

## feat(cli): add --fail-on-warnings to invoke

- Complexity: Trivial (100)
- Type: feature

### Summary

The report lists warnings (entries newer than the pin, archived entries that were read), but a CI
job has to parse JSON to act on them.

Affected files: `crates/mirrornet-cli/src/main.rs`, `README.md`.

### Acceptance Criteria

- [ ] With the flag, the report is still printed and the exit code is non-zero if `warnings` is not empty.
- [ ] Exit codes are documented.

### Tech Stack

Rust, clap. Test: `cargo test --locked --workspace`.
