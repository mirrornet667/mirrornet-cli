# JavaScript helpers

Package `@mirrornet/helpers` from
[mirrornet-helpers](https://github.com/mirrornet667/mirrornet-helpers).

| Export | Purpose |
|---|---|
| `startForkServer(options)` | Start `mirrornet serve`; resolves to `{ url, port, stop }` |
| `useMirrornet(options)` from `/vitest` | Start before a suite, stop after it; `.server`, `.client` |
| `forkClient(url)` | `rpc.Server` for the fork |
| `fundAccount(url, address, stroops?)` | Create or fund an account on the fork |
| `resetFork(url)` | Drop local writes |
| `invoke(options)` | Run `mirrornet invoke` and parse the report |
| `impersonateArgs`, `isImpersonatable` | Build and check `--as` flags |

| Option | Meaning | Default |
|---|---|---|
| `rpcUrl` | RPC endpoint for reads, passed as `MIRRORNET_RPC_URL` | required unless `offline` |
| `network` | `mainnet`, `testnet`, `futurenet` | `mainnet` |
| `pinLedger` | Pinned ledger | latest |
| `offline` | Cache only; needs `pinLedger` | `false` |
| `cacheDir` | Disk cache root | CLI default |
| `binary` or `MIRRORNET_BIN` | Path to the CLI | `mirrornet` on `PATH` |
| `port` | Loopback port for the server | `0` (free port) |
| `readyTimeoutMs` | Start timeout | 30000 |
| `stopTimeoutMs` | Wait after SIGTERM before SIGKILL | 5000 |
