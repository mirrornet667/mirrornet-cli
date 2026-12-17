# Mirrornet

Test Soroban code against live Stellar state: contracts and accounts are fetched from RPC only when
touched, cached on disk, and every write stays on your machine.

[![CI](https://github.com/mirrornet667/mirrornet-cli/actions/workflows/ci.yml/badge.svg)](https://github.com/mirrornet667/mirrornet-cli/actions/workflows/ci.yml)

## Why it matters for Stellar

Integrating with a protocol such as Blend, or with a Stellar Asset Contract, usually means deploying
copies and mocking state on a fresh network. Mirrornet lets a test call the deployed contract with
the state it has today. You do not need to list the contracts in advance.

Mirrornet forks at the **Soroban host** level. A missing ledger key is read with the Stellar RPC
method `getLedgerEntries`, cached under `.mirrornet/cache/`, and served to a local host. No node is
run and nothing is signed or submitted.

It provides:

- `mirrornet::fork()`, a `soroban_sdk::Env` for Rust tests;
- `mirrornet invoke`, one contract call with result, events, state changes and estimated cost;
- `mirrornet serve`, a local subset of Stellar RPC for JavaScript SDKs, used by
  [mirrornet-helpers](https://github.com/mirrornet667/mirrornet-helpers);
- offline replay of a captured cache, for CI.

## Install

```sh
cargo install --locked --git https://github.com/mirrornet667/mirrornet-cli mirrornet-cli
# or, from a clone:
cargo install --locked --path crates/mirrornet-cli
```

Requires Rust 1.91 or later and a Stellar RPC endpoint for the network you fork.

## Quick start

```sh
export MIRRORNET_RPC_URL=https://soroban-rpc.mainnet.stellar.gateway.fm

# Call the native asset contract on a mainnet fork.
mirrornet invoke --contract CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA --fn decimals
```

The report contains `"result": {"u32": 7}`, the estimated resources and the ledger used. From a
clone, two examples go further:

```sh
cargo run --locked -p mirrornet --example read_mainnet   # symbol and decimals of XLM and USDC
cargo run --locked -p mirrornet --example blend_supply   # supply 100 USDC to a Blend pool
```

The URL above is a public endpoint; use your own provider for regular work.

## Rust tests

```toml
[dev-dependencies]
mirrornet = { git = "https://github.com/mirrornet667/mirrornet-cli" }
soroban-sdk = { version = "=30.0.0", features = ["testutils"] }
```

```rust
use mirrornet::{fork, ForkConfig, Network};
use soroban_sdk::{token, Address, String};

let url = std::env::var("MIRRORNET_RPC_URL")?;
let f = fork(&ForkConfig::new(url, Network::Mainnet))?;
let xlm = Address::from_string(&String::from_str(
    &f.env,
    "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA",
));
assert_eq!(token::TokenClient::new(&f.env, &xlm).decimals(), 7);
```

## Command line

```
mirrornet invoke --contract C... --fn <name> [--arg <json>]... [--as G...|C...]... [--json]
mirrornet serve  [--port 8787]
mirrornet cache  stats | clear
```

| Flag / env | Meaning | Default |
|---|---|---|
| `--network` | `mainnet`, `testnet` or `futurenet` | `mainnet` |
| `--rpc-url` / `MIRRORNET_RPC_URL` | Stellar RPC used for read-only fetches | required unless `--offline` |
| `--pin-ledger` | Ledger used for sequence, time and cache directory | latest |
| `--cache-dir` | Disk cache root | `.mirrornet/cache` |
| `--offline` | Never call RPC; needs `--pin-ledger` and a warm cache | off |

See the [CLI reference](docs/reference/cli.md) and [RPC methods](docs/reference/rpc-methods.md).

## Compatibility

| Component | Version |
|---|---|
| Stellar protocol | 30 (`soroban-sdk` 30.0.0, `soroban-env-host` and `soroban-simulation` 30.0.1) |
| Rust | 1.91 or later (developed with 1.97.1) |
| RPC methods used | `getLatestLedger`, `getNetwork`, `getLedgers`, `getLedgerEntries` |

A network on a newer protocol than the embedded host is rejected with an error.

## Tested workflow

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --locked -p mirrornet --test live -- --ignored   # opt-in, reads mainnet
```

`tests/replay.rs` runs offline on mainnet state captured at ledger 66024241: a supply to a Blend
pool, and a native XLM transfer sent through the RPC server.

## Current limitations

- RPC serves current state only. `--pin-ledger` fixes the ledger header and the cache directory; an
  entry fetched later can be newer than the pin, and is reported as a warning. Exact replay comes from
  a warm cache with `--offline`.
- `serve` accepts transactions with a single `InvokeHostFunction` operation. Classic operations,
  `getEvents`, `ExtendFootprintTtl` and `RestoreFootprint` are not implemented.
- Signatures are not checked, no fees are charged and the ledger does not advance.
- `getTransaction` meta carries the return value and events, not ledger entry changes.
- Costs are simulation estimates.
- The base reserve is fixed at 0.5 XLM.
- Not published to crates.io.

Planned work is listed in [docs/wave-issues.md](docs/wave-issues.md).

## Related projects

- [`stellar snapshot create`](https://developers.stellar.org/docs/tools/cli/stellar-cli) builds a
  snapshot file from history archives for chosen addresses or Wasm hashes.
- [soroban-fork](https://github.com/lobotomoe/soroban-fork) is another lazy-loading fork library with
  an RPC server mode.
- [Kanatoko](https://github.com/roman-karpovich/kanatoko) captures the state a scenario touches and
  replays it offline.

## Security

`--as` and `serve` use mocked authorization that exists only in the local fork. `serve` listens on
`127.0.0.1` only. Keep private RPC URLs out of the repository; see [SECURITY.md](SECURITY.md).

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under [Apache-2.0](LICENSE).

## Maintainer

[@mirrornet667](https://github.com/mirrornet667)

[![Contributors](https://contrib.rocks/image?repo=mirrornet667/mirrornet-cli)](https://github.com/mirrornet667/mirrornet-cli/graphs/contributors)
