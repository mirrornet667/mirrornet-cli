# Developer guide

## Setup

Install Rust (1.91 or later) with `rustfmt` and `clippy`. For the helpers repository install
Node.js 22.12 or later.

```sh
git clone https://github.com/mirrornet667/mirrornet-cli
cd mirrornet-cli
cargo test --locked --workspace
```

The first build compiles the Soroban host and takes several minutes. Unit and replay tests need no
network.

## Environment variables

| Name | Used by | Meaning |
|---|---|---|
| `MIRRORNET_RPC_URL` | CLI, examples, live test, recording | Stellar RPC endpoint, read-only |
| `MIRRORNET_PIN_LEDGER` | `blend_supply` example | Ledger to pin |
| `MIRRORNET_CACHE_DIR` | `blend_supply` example | Cache directory |
| `MIRRORNET_RECORD` | `tests/replay.rs` | Set to re-capture the fixtures from mainnet |
| `MIRRORNET_BIN` | helpers | Path to the `mirrornet` binary |

`.env.example` lists names only; nothing loads it automatically.

## Layout

| Path | Contents |
|---|---|
| `crates/mirrornet/src/source.rs` | Lazy snapshot source and caching |
| `crates/mirrornet/src/fork.rs` | Ledger header, network settings, `Env` |
| `crates/mirrornet/src/state.rs` | Write overlay, execution, simulation |
| `crates/mirrornet/src/invoke.rs` | The `invoke` report |
| `crates/mirrornet/src/serve.rs` | JSON-RPC server |
| `crates/mirrornet/src/rpc.rs` | Read-only RPC client |
| `crates/mirrornet-cli` | Command line |
| `examples/` | Live examples |
| `crates/mirrornet/tests/` | Unit, replay and live tests |

## Checks

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

## Re-capturing fixtures

```sh
MIRRORNET_RECORD=1 MIRRORNET_RPC_URL=<mainnet rpc> cargo test -p mirrornet --test replay
```

## Upgrading the protocol

Move `soroban-sdk`, `soroban-env-host` and `soroban-simulation` together in `Cargo.toml`, then
re-capture the fixtures and run the live test.
