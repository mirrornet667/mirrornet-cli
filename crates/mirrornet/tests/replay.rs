//! Real mainnet contracts and state, replayed offline from the entry cache committed under
//! `tests/fixtures/`. No network access is needed.
//!
//! To capture the fixtures again from the current ledger:
//!
//! ```text
//! MIRRORNET_RECORD=1 MIRRORNET_RPC_URL=<mainnet rpc> cargo test -p mirrornet --test replay
//! ```

#[path = "../../../examples/blend-supply/scenario.rs"]
mod scenario;

use mirrornet::serve::RpcServer;
use mirrornet::{cache, fork, Fork, ForkConfig, ForkState, Network};
use serde_json::{json, Value};
use soroban_sdk::xdr::{
    AccountId, HostFunction, InvokeContractArgs, InvokeHostFunctionOp, LedgerEntryData, LedgerKey,
    LedgerKeyAccount, Limits, Memo, MuxedAccount, Operation, OperationBody, Preconditions,
    PublicKey, ReadXdr, ScAddress, ScSymbol, ScVal, SequenceNumber, Transaction,
    TransactionEnvelope, TransactionExt, TransactionV1Envelope, Uint256, WriteXdr,
};
use std::path::PathBuf;
use std::rc::Rc;
use std::str::FromStr;

/// Stellar Asset Contract of native XLM on mainnet.
const XLM: &str = "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA";
const XLM_UNIT: i64 = 10_000_000;

/// Fork from the committed fixture `name`, or capture it again when `MIRRORNET_RECORD` is set.
fn fixture_fork(name: &str) -> Fork {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let config = if std::env::var_os("MIRRORNET_RECORD").is_some() {
        let url = std::env::var("MIRRORNET_RPC_URL").expect("recording needs MIRRORNET_RPC_URL");
        let _ = std::fs::remove_dir_all(&root);
        let mut config = ForkConfig::new(url, Network::Mainnet);
        config.cache_dir = Some(root);
        config
    } else {
        let cached = cache::stats(&root).unwrap();
        assert_eq!(cached.len(), 1, "expected one captured ledger in {root:?}");
        ForkConfig::offline(Network::Mainnet, root, cached[0].ledger)
    };
    fork(&config).unwrap()
}

#[test]
fn supplies_to_the_captured_blend_pool() {
    let f = fixture_fork("blend-supply");
    let outcome = scenario::supply(&f.env);
    assert_eq!(outcome.user_balance_after, 0);
    assert_eq!(outcome.pool_balance_change, scenario::AMOUNT);
    // bTokens are worth at least one underlying unit each, so fewer are minted than supplied.
    assert!(
        outcome.collateral_tokens > 0 && outcome.collateral_tokens <= scenario::AMOUNT,
        "{outcome:?}"
    );
}

fn account(seed: u8) -> AccountId {
    AccountId(PublicKey::PublicKeyTypeEd25519(Uint256([seed; 32])))
}

/// An unsigned envelope calling `transfer` on the native asset contract.
fn transfer(from: u8, to: u8, amount: i64, seq: i64) -> String {
    let address = |seed| ScVal::Address(ScAddress::Account(account(seed)));
    let host_function = HostFunction::InvokeContract(InvokeContractArgs {
        contract_address: ScAddress::from_str(XLM).unwrap(),
        function_name: ScSymbol("transfer".try_into().unwrap()),
        args: vec![address(from), address(to), ScVal::from(i128::from(amount))]
            .try_into()
            .unwrap(),
    });
    let tx = Transaction {
        source_account: MuxedAccount::Ed25519(Uint256([from; 32])),
        fee: 100,
        seq_num: SequenceNumber(seq),
        cond: Preconditions::None,
        memo: Memo::None,
        operations: vec![Operation {
            source_account: None,
            body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
                host_function,
                auth: Default::default(),
            }),
        }]
        .try_into()
        .unwrap(),
        ext: TransactionExt::V0,
    };
    TransactionEnvelope::Tx(TransactionV1Envelope {
        tx,
        signatures: Default::default(),
    })
    .to_xdr_base64(Limits::none())
    .unwrap()
}

fn call_error(rpc: &RpcServer, method: &str, params: Value) -> String {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let reply = rpc.handle(&body.to_string());
    reply["error"]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("{method} should fail: {reply}"))
        .to_string()
}

fn call(rpc: &RpcServer, method: &str, params: Value) -> Value {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    let reply = rpc.handle(&body.to_string());
    assert!(reply.get("error").is_none(), "{method}: {reply}");
    reply["result"].clone()
}

/// Native balance and sequence number as `getLedgerEntries` reports them.
fn balance_and_seq(rpc: &RpcServer, seed: u8) -> (i64, i64) {
    let key = LedgerKey::Account(LedgerKeyAccount {
        account_id: account(seed),
    })
    .to_xdr_base64(Limits::none())
    .unwrap();
    let result = call(rpc, "getLedgerEntries", json!({"keys": [key]}));
    let xdr = result["entries"][0]["xdr"].as_str().unwrap();
    match LedgerEntryData::from_xdr_base64(xdr, Limits::none()).unwrap() {
        LedgerEntryData::Account(a) => (a.balance, a.seq_num.0),
        other => panic!("not an account: {other:?}"),
    }
}

#[test]
fn rpc_applies_a_native_transfer_to_the_fork() {
    const FROM: u8 = 1;
    const TO: u8 = 2;
    let state = Rc::new(ForkState::new(fixture_fork("native-transfer")));
    let rpc = RpcServer::new(state, Network::Mainnet.passphrase());
    // A new account must hold at least two base reserves (1 XLM), as on the network.
    let too_low = json!({"address": account(FROM).to_string(), "balance": XLM_UNIT - 1});
    let error = call_error(&rpc, "mirrornet_fundAccount", too_low);
    assert!(error.contains("minimum balance"), "{error}");
    let minimum = json!({"address": account(FROM).to_string(), "balance": XLM_UNIT});
    call(&rpc, "mirrornet_fundAccount", minimum);
    for seed in [FROM, TO] {
        let address = account(seed).to_string();
        call(&rpc, "mirrornet_fundAccount", json!({ "address": address }));
    }
    let (start, seq) = balance_and_seq(&rpc, FROM);
    assert_eq!(start, 10_000 * XLM_UNIT);

    // The account reserve still applies: the whole balance cannot leave.
    let drain = transfer(FROM, TO, start, seq + 1);
    let simulated = call(&rpc, "simulateTransaction", json!({"transaction": drain}));
    assert!(simulated["error"].is_string(), "{simulated}");

    let envelope = transfer(FROM, TO, 25 * XLM_UNIT, seq + 1);
    let simulated = call(
        &rpc,
        "simulateTransaction",
        json!({ "transaction": envelope }),
    );
    let fee: i64 = simulated["minResourceFee"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(fee > 0);
    assert_eq!(
        balance_and_seq(&rpc, FROM),
        (start, seq),
        "simulate writes nothing"
    );

    let sent = call(&rpc, "sendTransaction", json!({ "transaction": envelope }));
    assert_eq!(sent["status"], "PENDING", "{sent}");
    let hash = sent["hash"].clone();
    let found = call(&rpc, "getTransaction", json!({ "hash": hash }));
    assert_eq!(found["status"], "SUCCESS", "{found}");
    assert_eq!(
        balance_and_seq(&rpc, FROM),
        (start - 25 * XLM_UNIT, seq + 1)
    );
    assert_eq!(balance_and_seq(&rpc, TO).0, start + 25 * XLM_UNIT);

    let again = call(&rpc, "sendTransaction", json!({ "transaction": envelope }));
    assert_eq!(again["status"], "DUPLICATE");
    let stale = transfer(FROM, TO, XLM_UNIT, seq + 1);
    let rejected = call(&rpc, "sendTransaction", json!({ "transaction": stale }));
    assert_eq!(rejected["status"], "ERROR", "{rejected}");

    // A call that traps still consumes the sequence number, but writes nothing else.
    let (balance, seq) = balance_and_seq(&rpc, FROM);
    let trapped = transfer(FROM, TO, balance, seq + 1);
    let sent = call(&rpc, "sendTransaction", json!({ "transaction": trapped }));
    assert_eq!(sent["status"], "PENDING", "{sent}");
    let found = call(&rpc, "getTransaction", json!({ "hash": sent["hash"] }));
    assert_eq!(found["status"], "FAILED", "{found}");
    assert_eq!(balance_and_seq(&rpc, FROM), (balance, seq + 1));

    call(&rpc, "mirrornet_reset", json!({}));
    let found = call(&rpc, "getTransaction", json!({ "hash": hash }));
    assert_eq!(found["status"], "NOT_FOUND");
}
