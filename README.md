# Mirrornet

Seeds local Soroban tests with live mainnet/testnet ledger state: lazy RPC fetch, disk cache, and a local-only fork. Writes never leave your machine.

[![CI](https://github.com/mirrornet667/mirrornet-cli/actions/workflows/ci.yml/badge.svg)](https://github.com/mirrornet667/mirrornet-cli/actions/workflows/ci.yml)

## Why it matters for Stellar

Ethereum teams use `anvil --fork-url` / Hardhat forking to test against real protocol state. Soroban teams usually redeploy and mock Blend, Soroswap, oracles and SACs, which hides real-world bugs. `stellar snapshot create` can export entries, but it is not lazy and reflects a checkpoint rather than tip.

Mirrornet forks at the **Soroban host** level: missing ledger keys are fetched with Stellar RPC `getLedgerEntries`, cached under `.mirrornet/cache/`, and served to a local `Env`. Integrators bring their own RPC URL.

## Install

```sh
cargo install --locked --path crates/mirrornet-cli
# or: cargo run -p mirrornet-cli -- <command>
```

Requires Rust stable (≥ 1.91) and a Stellar RPC endpoint for the chosen network.

## 5-minute quick start

```sh
export MIRRORNET_RPC_URL=https://soroban-rpc.mainnet.stellar.gateway.fm
mirrornet invoke --network mainnet \
  --contract CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA \
  --fn decimals --json
cargo run --locked -p mirrornet --example read_mainnet
```

The native asset SAC returns `7` decimals. The `read_mainnet` example also reads Circle USDC. Use `--rpc-url` instead of the env var if you prefer. For testnet, pass `--network testnet` and a testnet RPC URL.

## CLI reference

```
mirrornet invoke  --network mainnet|testnet|futurenet --rpc-url URL
                  --contract C... --fn <name> [--arg <json>]... [--as G...|C...]
                  [--pin-ledger N] [--cache-dir PATH] [--offline] [--json]
mirrornet serve   --network ... --rpc-url URL [--port 8787]
                  [--pin-ledger N] [--cache-dir PATH] [--offline]
mirrornet cache stats [--cache-dir PATH]
mirrornet cache clear [--cache-dir PATH]
```

| Flag / env | Meaning | Default |
|---|---|---|
| `--network` | `mainnet`, `testnet`, or `futurenet` | `mainnet` |
| `--rpc-url` / `MIRRORNET_RPC_URL` | Stellar RPC for read-only fetches | required unless `--offline` |
| `--pin-ledger` | Ledger sequence for local context + cache namespace | latest |
| `--cache-dir` | Disk cache root | `.mirrornet/cache` |
| `--offline` | Never call RPC; requires `--pin-ledger` and a warm cache | off |
| `--as` | Mock auth for an address on the local fork only | none |
| `--json` | Compact single-line JSON from `invoke` | pretty JSON |

`--as` impersonation and `serve` use mocked authorization. Nothing is signed or submitted to the network.

## Rust library

```rust
use mirrornet::{fork, ForkConfig, Network};
use soroban_sdk::{token, Address, String};

let f = fork(&ForkConfig::new(std::env::var("MIRRORNET_RPC_URL")?, Network::Mainnet))?;
let xlm = Address::from_string(&String::from_str(
    &f.env,
    "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA",
));
assert_eq!(token::TokenClient::new(&f.env, &xlm).decimals(), 7);
```

`ForkConfig::offline(network, cache_dir, pin)` replays a warm cache with no network access. Keep one `Fork` (or `ForkState`) across calls that must observe prior local writes.

## Loopback RPC (`serve`)

`mirrornet serve --network mainnet --port 8787` binds **only** to `127.0.0.1` and exposes a subset of Stellar RPC for [mirrornet-helpers](https://github.com/mirrornet667/mirrornet-helpers) (`getHealth`, `getNetwork`, `getLatestLedger`, `getLedgerEntries`, `simulateTransaction`, `sendTransaction` applied to the fork). It is for local tests, not production consensus or authorization.

## Compatibility

| Component | Version / note |
|---|---|
| Protocol / host | Protocol 30 (`soroban-sdk` 30.0.0, `soroban-env-host` 30.0.1) |
| Rust | 1.91+ |
| RPC | `getLatestLedger`, `getNetwork`, `getLedgerEntries`, optional ledger close time |

Host version must match the network protocol; Mirrornet refuses to fork if the endpoint reports a newer protocol than the embedded host.

## Testing and limitations

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --locked -p mirrornet --test live -- --ignored   # opt-in live mainnet
```

Unit tests use deterministic RPC fixtures. Live mainnet reads are ignored by default. Not finished for Wave backlog: richer `prefetch`, time travel, multi-signer impersonation UX. See [docs/ISSUES.md](docs/ISSUES.md).

## Security

See [SECURITY.md](SECURITY.md). Use trusted RPC endpoints; keep API credentials out of the repo. Mainnet use is read-only.

## Contributing and license

[CONTRIBUTING.md](CONTRIBUTING.md), starter backlog in [docs/ISSUES.md](docs/ISSUES.md). Licensed under [Apache-2.0](LICENSE).
