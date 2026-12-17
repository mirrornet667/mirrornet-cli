# Mirrornet

Mirrornet runs Soroban calls against live Stellar state on your own machine. Contracts, accounts and
storage are fetched from a Stellar RPC endpoint when a call first touches them, cached on disk, and
then modified only locally.

Use it to:

- test a contract or client against a deployed protocol without redeploying it;
- see what a call would return, change and cost today;
- act as any address, to set up a scenario that would otherwise need that address's keys;
- freeze the state a test needs and replay it in CI with no network.

Pick a guide: [Rust contract developers](guides/rust-contract-developers.md),
[JavaScript developers](guides/javascript-developers.md) or
[CI maintainers](guides/ci-maintainers.md). Read [Concepts](concepts.md) first if forking is new to
you.

## Repositories

| Repository | Contents |
|---|---|
| [mirrornet-cli](https://github.com/mirrornet667/mirrornet-cli) | Rust library and `mirrornet` binary |
| [mirrornet-helpers](https://github.com/mirrornet667/mirrornet-helpers) | TypeScript helpers for Vitest suites |

## Related projects

`stellar snapshot create` (part of the Stellar CLI) exports entries of chosen contracts from history
archives. [soroban-fork](https://github.com/lobotomoe/soroban-fork) is another lazy-loading fork
library, and [Kanatoko](https://github.com/roman-karpovich/kanatoko) captures state for offline
replay.
