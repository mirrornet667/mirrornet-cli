# Concepts

## A host-level fork

A Stellar node cannot be handed arbitrary ledger state. Mirrornet therefore does not run a node. It
runs the Soroban host, the component that executes contracts, and answers each of its storage reads:

```
contract call -> Soroban host -> local writes -> memory -> disk cache -> RPC getLedgerEntries
```

Writes are kept in memory on top of the fetched state. Nothing is signed or submitted.

## Lazy fetching, with numbers

Calling `decimals` on the native asset contract of mainnet (ledger 66024264) read 11 ledger entries
from RPC: 10 network settings (fees and limits) and the contract instance. Running it again with
`--offline` on the same ledger read all 11 from disk and none from RPC.

| Call on a mainnet fork | Entries from RPC | Entries written | CPU instructions | Resource fee |
|---|---|---|---|---|
| XLM `decimals` | 11 | 0 | 59,125 | 6,126 stroops (0.0006126 XLM) |
| USDC `transfer` of 0.0000001 USDC | 15 | 3 | 378,869 | 548,855 stroops (0.0548855 XLM) |

The figures are simulation estimates from one run. They change with network settings and state.

A supply of 100 USDC (`1000000000` units, 7 decimals) to a Blend pool at ledger 66024262 moved
exactly that amount into the pool and credited `859551859` collateral units (bTokens). One bToken is
worth more than one USDC unit because interest has accrued since the pool opened. The run left 26
entries, 137,468 bytes, in the cache.

## Pinned ledger

A fork records one ledger: its sequence number, protocol version and close time, which contracts see
as "now". The cache lives in `<cache-dir>/<network>/<ledger>/`.

RPC only serves the current state. If an entry changed after the pinned ledger and is fetched
afterwards, the report carries a warning. To get identical state every time, capture it once and
replay it with `--offline`.

## Archived and expired entries

Persistent entries whose time to live has passed are archived. Since Protocol 23 the network restores
them automatically, for a fee. Mirrornet does the same on the fork and warns that a real transaction
would pay to restore the entry. Expired temporary entries are treated as absent.

## Mocked authorization

`--as ADDRESS` lets a call proceed as if that address had authorized it. A call that needs an address
you did not pass fails and names it. This exists only inside the fork.
