# Rust library

| Item | Purpose |
|---|---|
| `fork(&ForkConfig)` | Build a forked `Env` |
| `fork_with_rpc(&ForkConfig, Box<dyn LedgerRpc>)` | Fork from your own ledger source, for tests |
| `ForkConfig::new(url, network)` | Online fork with the default cache directory |
| `ForkConfig::offline(network, cache_dir, ledger)` | Replay a warm cache |
| `Fork` | `env`, `source`, `ledger_info`, `network`, `network_config` |
| `MirrorSnapshotSource` | `stats()`, `warnings()`, `take_error()` |
| `ForkState::new(fork)` | Run host functions with a write overlay: `execute`, `commit`, `simulate`, `read`, `write`, `reset` |
| `invoke::run(&state, &InvokeRequest)` | The `invoke` report as JSON |
| `serve::RpcServer` | `handle(body)` answers one JSON-RPC request without a socket |

`ForkConfig` fields: `rpc_url`, `network`, `cache_dir` (`None` disables the disk cache),
`pin_ledger`, `offline`.

`Fork` and `ForkState` are single-threaded.
