# Guide: Rust contract developers

## Add the dependency

```toml
[dev-dependencies]
mirrornet = { git = "https://github.com/mirrornet667/mirrornet-cli" }
soroban-sdk = { version = "=30.0.0", features = ["testutils"] }
```

Mirrornet pins the SDK and host versions so that they match the network protocol; your crate has to
use the same `soroban-sdk` version.

## Fork and call

`fork()` returns a value that dereferences to `soroban_sdk::Env`. Register your own contract in it
and call deployed contracts the usual way.

```rust
use mirrornet::{fork, ForkConfig, Network};

let url = std::env::var("MIRRORNET_RPC_URL")?;
let f = fork(&ForkConfig::new(url, Network::Mainnet))?;
f.env.mock_all_auths();
// let my_contract = f.env.register(MyContract, ());
```

## A complete scenario

[`examples/blend-supply/scenario.rs`](https://github.com/mirrornet667/mirrornet-cli/blob/main/examples/blend-supply/scenario.rs)
creates a user, mints mainnet USDC to it by mocking the token admin, supplies it to a Blend pool and
checks balances and positions.

## When a call fails

The host reports a failed fetch only as a storage error. `f.source.take_error()` returns the cause,
and `f.source.warnings()` lists entries that were archived or newer than the pin.
