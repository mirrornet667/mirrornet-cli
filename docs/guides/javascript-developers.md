# Guide: JavaScript developers

`mirrornet serve` answers the Stellar RPC methods that `@stellar/stellar-sdk` uses to prepare, send
and poll a contract call. [mirrornet-helpers](https://github.com/mirrornet667/mirrornet-helpers)
starts and stops it for your tests.

## Install

```sh
cargo install --locked --git https://github.com/mirrornet667/mirrornet-cli mirrornet-cli
npm install --save-dev github:mirrornet667/mirrornet-helpers @stellar/stellar-sdk vitest
```

## Write a test

```ts
import { fundAccount } from "@mirrornet/helpers";
import { useMirrornet } from "@mirrornet/helpers/vitest";
import { Keypair } from "@stellar/stellar-sdk";
import { expect, it } from "vitest";

const fork = useMirrornet({ rpcUrl: process.env.MIRRORNET_RPC_URL!, readyTimeoutMs: 60_000 });

it("funds an account on the fork", async () => {
  const user = Keypair.random().publicKey();
  await fundAccount(fork.server.url, user);
  expect((await fork.client.getAccount(user)).accountId()).toBe(user);
});
```

Build transactions with `Networks.PUBLIC` when forking mainnet, then use `prepareTransaction`,
`sendTransaction` and `pollTransaction` as against a real endpoint. The
[native transfer example](https://github.com/mirrornet667/mirrornet-helpers/blob/main/examples/native-transfer.example.ts)
does exactly that.

## Differences from a real network

Signatures are not checked, no fee is charged, the ledger does not advance and a transaction is final
immediately. See [RPC methods](../reference/rpc-methods.md).
