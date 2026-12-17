# RPC methods of `mirrornet serve`

| Method | Behaviour |
|---|---|
| `getHealth`, `getNetwork`, `getLatestLedger` | Describe the pinned ledger |
| `getLedgerEntries` | Local writes first, then the network; up to 200 keys |
| `simulateTransaction` | Footprint, resource fee, result, auth, events and state changes; `authMode` is supported |
| `sendTransaction` | Applies one `InvokeHostFunction` operation to the fork. Account existence and sequence number are checked |
| `getTransaction` | Status, result and meta of a transaction sent in this process |
| `mirrornet_fundAccount` | `{address, balance?}`: create an account or set its XLM balance in stroops (default 10,000 XLM); a balance below the account's minimum balance (base reserves plus selling liabilities) is rejected |
| `mirrornet_reset` | Drop local writes and recorded transactions |

Other methods return JSON-RPC error `-32601`.

Signatures are not verified, fees are not charged and the ledger does not advance. Request bodies are
limited to 1 MiB.
