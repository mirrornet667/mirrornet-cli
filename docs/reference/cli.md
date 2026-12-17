# Command line

## Global fork options

Used by `invoke` and `serve`.

| Flag / env | Meaning | Default |
|---|---|---|
| `--network` | `mainnet`, `testnet`, `futurenet` | `mainnet` |
| `--rpc-url` / `MIRRORNET_RPC_URL` | RPC endpoint, read-only | required unless `--offline` |
| `--pin-ledger <n>` | Ledger header and cache directory | latest |
| `--cache-dir <path>` | Disk cache root | `.mirrornet/cache` |
| `--offline` | Cache only; requires `--pin-ledger` | off |

## `invoke`

| Flag | Meaning |
|---|---|
| `--contract <C...>` | Contract to call |
| `--fn <name>` | Function |
| `--arg <json>` | One argument, repeatable, in order |
| `--as <G... or C...>` | Mock this address's authorization, repeatable |
| `--json` | One-line JSON instead of pretty JSON |

Arguments are JSON. An object is ScVal JSON, as the Stellar CLI writes it: `{"u32":5}`,
`{"i128":"5"}`, `{"symbol":"Balance"}`. `true`, `false` and strings are accepted as shorthand; a
string that is a `G...` or `C...` address becomes an address.

```sh
mirrornet invoke --contract CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75 \
  --fn transfer \
  --arg '"CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA"' \
  --arg '"CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75"' \
  --arg '{"i128":"1"}' \
  --as CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA
```

### Report

| Field | Content |
|---|---|
| `contract`, `function` | The call |
| `result` | Return value as ScVal JSON |
| `events` | Contract events |
| `state_changes` | Entries created, updated or deleted, with `key` and `key_xdr` |
| `cost` | `cpu_instructions`, `memory_bytes`, `disk_read_bytes`, `write_bytes`, `read_only_entries`, `read_write_entries`, `resource_fee_stroops` |
| `ledger` | `sequence`, `protocol_version` |
| `source` | `rpc_fetches`, `disk_hits` |
| `warnings` | Archived entries read, entries newer than the pin |

Exit code 0 on success, 1 when the call or fork fails, 2 for invalid command line usage.

## `serve`

`--port <n>` (default 8787, `0` picks a free port). Listens on `127.0.0.1` and prints
`mirrornet: listening on http://127.0.0.1:<port>` when ready. Writes live until the process exits.

## `cache`

`cache stats` lists ledger directories with entry counts and sizes. `cache clear` removes them. Both
take `--cache-dir`.
