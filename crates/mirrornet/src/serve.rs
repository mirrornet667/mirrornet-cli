//! A local JSON-RPC server that mimics the subset of Stellar RPC a JS SDK needs to simulate
//! and submit contract calls, backed by a fork.
//!
//! Differences from a real network, all deliberate: authorization and signatures of submitted
//! transactions are not checked (any account can be impersonated), no fees are charged and the
//! ledger does not advance.

use crate::error::{Error, Result};
use crate::state::{Execution, ForkState};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use soroban_env_host::e2e_invoke::RecordingInvocationAuthMode;
use soroban_sdk::xdr::{
    AccountEntry, AccountEntryExt, AccountEntryExtensionV1Ext, AccountId, ContractEvent,
    ExtensionPoint, Hash, InvokeHostFunctionOp, InvokeHostFunctionResult,
    InvokeHostFunctionSuccessPreImage, LedgerEntry, LedgerEntryData, LedgerEntryExt, LedgerKey,
    LedgerKeyAccount, Limits, MuxedAccount, OperationBody, OperationMetaV2, OperationResult,
    OperationResultTr, PublicKey, ReadXdr, ScVal, SequenceNumber, SorobanTransactionMetaExt,
    SorobanTransactionMetaV2, String32, Thresholds, Transaction, TransactionEnvelope,
    TransactionMeta, TransactionMetaV4, TransactionResult, TransactionResultExt,
    TransactionResultResult, TransactionSignaturePayload,
    TransactionSignaturePayloadTaggedTransaction, WriteXdr,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::str::FromStr;

/// Largest accepted request body.
const MAX_BODY: u64 = 1024 * 1024;

/// Default balance for `mirrornet_fundAccount`: 10,000 XLM in stroops.
const DEFAULT_FUNDING: i64 = 10_000 * 10_000_000;

struct RpcError {
    code: i32,
    message: String,
}

impl From<Error> for RpcError {
    fn from(e: Error) -> Self {
        let code = match e {
            Error::InvalidArg(_) | Error::Xdr(_) => -32602,
            _ => -32603,
        };
        RpcError {
            code,
            message: e.to_string(),
        }
    }
}

impl From<soroban_sdk::xdr::Error> for RpcError {
    fn from(e: soroban_sdk::xdr::Error) -> Self {
        Error::from(e).into()
    }
}

type Handled = std::result::Result<Value, RpcError>;

fn b64<T: WriteXdr>(v: &T) -> std::result::Result<String, soroban_sdk::xdr::Error> {
    v.to_xdr_base64(Limits::none())
}

fn b64_all<T: WriteXdr>(v: &[T]) -> std::result::Result<Vec<String>, soroban_sdk::xdr::Error> {
    v.iter().map(b64).collect()
}

fn invalid(msg: impl Into<String>) -> RpcError {
    Error::InvalidArg(msg.into()).into()
}

/// The single `InvokeHostFunction` operation of a transaction and its source account.
struct Call {
    tx: Transaction,
    op: InvokeHostFunctionOp,
    source: AccountId,
}

fn muxed_id(account: &MuxedAccount) -> AccountId {
    let key = match account {
        MuxedAccount::Ed25519(k) => k.clone(),
        MuxedAccount::MuxedEd25519(m) => m.ed25519.clone(),
    };
    AccountId(PublicKey::PublicKeyTypeEd25519(key))
}

fn parse_call(params: &Value) -> std::result::Result<Call, RpcError> {
    let raw = params["transaction"]
        .as_str()
        .ok_or_else(|| invalid("params.transaction must be a base64 transaction envelope"))?;
    let limits = Limits {
        depth: 500,
        len: MAX_BODY as usize,
    };
    let TransactionEnvelope::Tx(envelope) = TransactionEnvelope::from_xdr_base64(raw, limits)?
    else {
        return Err(invalid("only v1 transaction envelopes are supported"));
    };
    let tx = envelope.tx;
    let [operation] = tx.operations.as_slice() else {
        return Err(invalid("the transaction must have exactly one operation"));
    };
    let OperationBody::InvokeHostFunction(op) = operation.body.clone() else {
        return Err(invalid(
            "only InvokeHostFunction operations are supported by mirrornet",
        ));
    };
    let source = muxed_id(
        operation
            .source_account
            .as_ref()
            .unwrap_or(&tx.source_account),
    );
    Ok(Call { tx, op, source })
}

struct Applied {
    success: bool,
    envelope: String,
    result: String,
    meta: String,
}

/// RPC request handling over a [`ForkState`].
pub struct RpcServer {
    state: Rc<ForkState>,
    passphrase: String,
    transactions: RefCell<HashMap<String, Applied>>,
}

impl RpcServer {
    pub fn new(state: Rc<ForkState>, passphrase: impl Into<String>) -> Self {
        Self {
            state,
            passphrase: passphrase.into(),
            transactions: RefCell::default(),
        }
    }

    /// Handle one JSON-RPC request body and return the response body.
    pub fn handle(&self, body: &str) -> Value {
        let req: Value = match serde_json::from_str(body) {
            Ok(v) => v,
            Err(e) => {
                return json!({"jsonrpc": "2.0", "id": null,
                    "error": {"code": -32700, "message": format!("parse error: {e}")}})
            }
        };
        let params = &req["params"];
        let result = match req["method"].as_str().unwrap_or_default() {
            "getHealth" => Ok(self.health()),
            "getNetwork" => Ok(json!({
                "passphrase": self.passphrase,
                "protocolVersion": self.state.ledger_info().protocol_version,
            })),
            "getLatestLedger" => Ok(self.latest_ledger()),
            "getLedgerEntries" => self.ledger_entries(params),
            "simulateTransaction" => self.simulate(params),
            "sendTransaction" => self.send(params),
            "getTransaction" => self.get_transaction(params),
            "mirrornet_fundAccount" => self.fund(params),
            "mirrornet_reset" => {
                self.state.reset();
                self.transactions.borrow_mut().clear();
                Ok(json!({"status": "reset"}))
            }
            m => Err(RpcError {
                code: -32601,
                message: format!("method not supported by mirrornet: {m}"),
            }),
        };
        match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": req["id"], "result": result}),
            Err(e) => json!({"jsonrpc": "2.0", "id": req["id"],
                "error": {"code": e.code, "message": e.message}}),
        }
    }

    fn sequence(&self) -> u32 {
        self.state.ledger_info().sequence_number
    }

    fn close_time(&self) -> String {
        self.state.ledger_info().timestamp.to_string()
    }

    fn health(&self) -> Value {
        json!({"status": "healthy", "latestLedger": self.sequence(),
               "oldestLedger": self.sequence(), "ledgerRetentionWindow": 1})
    }

    fn latest_ledger(&self) -> Value {
        let id: String = Sha256::digest(self.sequence().to_be_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        json!({"id": id, "protocolVersion": self.state.ledger_info().protocol_version,
               "sequence": self.sequence(), "closeTime": self.close_time()})
    }

    fn ledger_entries(&self, params: &Value) -> Handled {
        let raw = params["keys"]
            .as_array()
            .ok_or_else(|| invalid("params.keys must be an array"))?;
        if raw.len() > crate::rpc::MAX_KEYS_PER_CALL {
            return Err(invalid("too many keys"));
        }
        let mut keys = Vec::with_capacity(raw.len());
        for text in raw {
            let text = text.as_str().unwrap_or_default();
            keys.push((text, LedgerKey::from_xdr_base64(text, Limits::none())?));
        }
        let wanted: Vec<LedgerKey> = keys.iter().map(|(_, k)| k.clone()).collect();
        self.state.prefetch(&wanted)?;
        let mut entries = Vec::new();
        for (text, key) in &keys {
            let Some((entry, live_until)) = self.state.read(key)? else {
                continue;
            };
            let mut e = json!({
                "key": text,
                "xdr": b64(&entry.data)?,
                "lastModifiedLedgerSeq": entry.last_modified_ledger_seq,
            });
            if entry.ext != LedgerEntryExt::V0 {
                e["extXdr"] = json!(b64(&entry.ext)?);
            }
            if let Some(l) = live_until {
                e["liveUntilLedgerSeq"] = json!(l);
            }
            entries.push(e);
        }
        Ok(json!({"entries": entries, "latestLedger": self.sequence()}))
    }

    fn simulate(&self, params: &Value) -> Handled {
        let call = parse_call(params)?;
        let auth = call.op.auth.to_vec();
        // Same defaults as Stellar RPC.
        let mode = match params["authMode"].as_str().unwrap_or_default() {
            "" if auth.is_empty() => RecordingInvocationAuthMode::recording(true, false),
            "" | "enforce" => RecordingInvocationAuthMode::Enforcing(auth),
            "record" => RecordingInvocationAuthMode::recording(true, false),
            "record_allow_nonroot" => RecordingInvocationAuthMode::recording(false, false),
            other => return Err(invalid(format!("unknown authMode {other:?}"))),
        };
        let sim = self
            .state
            .simulate(call.op.host_function, mode, &call.source)?;
        let events = b64_all(&sim.diagnostic_events)?;
        let value = match &sim.invoke_result {
            Ok(value) => value,
            Err(e) => {
                return Ok(json!({"error": crate::state::describe(e), "events": events,
                                 "latestLedger": self.sequence()}))
            }
        };
        let data = sim.transaction_data.as_ref().ok_or_else(|| {
            RpcError::from(Error::Host("simulation produced no resources".into()))
        })?;
        let mut changes = Vec::new();
        for diff in &sim.modified_entries {
            let (before, after) = (diff.state_before.as_ref(), diff.state_after.as_ref());
            let Some(entry) = after.or(before) else {
                continue;
            };
            if before.map(|e| &e.data) == after.map(|e| &e.data) {
                continue;
            }
            let kind = match (before, after) {
                (None, _) => "created",
                (_, None) => "deleted",
                _ => "updated",
            };
            changes.push(json!({
                "type": kind,
                "key": b64(&entry.to_key())?,
                "before": before.map(b64).transpose()?,
                "after": after.map(b64).transpose()?,
            }));
        }
        Ok(json!({
            "latestLedger": self.sequence(),
            "minResourceFee": data.resource_fee.to_string(),
            "transactionData": b64(data)?,
            "results": [{"xdr": b64(value)?, "auth": b64_all(&sim.auth)?}],
            "events": events,
            "stateChanges": changes,
        }))
    }

    fn tx_hash(&self, tx: &Transaction) -> std::result::Result<String, RpcError> {
        let payload = TransactionSignaturePayload {
            network_id: Hash(crate::network::passphrase_id(&self.passphrase)),
            tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(tx.clone()),
        };
        Ok(Sha256::digest(payload.to_xdr(Limits::none())?)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    }

    fn send(&self, params: &Value) -> Handled {
        let call = parse_call(params)?;
        let hash = self.tx_hash(&call.tx)?;
        let reply = |status: &str| {
            json!({"status": status, "hash": hash, "latestLedger": self.sequence(),
                   "latestLedgerCloseTime": self.close_time()})
        };
        if self.transactions.borrow().contains_key(&hash) {
            return Ok(reply("DUPLICATE"));
        }
        let rejected = |result: TransactionResultResult| -> Handled {
            let mut out = reply("ERROR");
            out["errorResultXdr"] = json!(b64(&TransactionResult {
                fee_charged: 0,
                result,
                ext: TransactionResultExt::V0,
            })?);
            Ok(out)
        };

        // The account and sequence number rules of the network still apply.
        let account_key = LedgerKey::Account(LedgerKeyAccount {
            account_id: muxed_id(&call.tx.source_account),
        });
        let Some((account_entry, _)) = self.state.read(&account_key)? else {
            return rejected(TransactionResultResult::TxNoAccount);
        };
        let mut account_entry: LedgerEntry = (*account_entry).clone();
        let LedgerEntryData::Account(account) = &mut account_entry.data else {
            return Err(Error::Xdr("account key resolved to another entry type".into()).into());
        };
        if account.seq_num.0.checked_add(1) != Some(call.tx.seq_num.0) {
            return rejected(TransactionResultResult::TxBadSeq);
        }
        account.seq_num = call.tx.seq_num.clone();
        account_entry.last_modified_ledger_seq = self.sequence();
        let previous = self.state.read(&account_key)?;
        // Like the network, the sequence number is consumed even if the call fails.
        self.state
            .write(account_key.clone(), Some((Rc::new(account_entry), None)));

        let execution = match self.state.execute(
            &call.op.host_function,
            RecordingInvocationAuthMode::recording(false, false),
            &call.source,
        ) {
            Ok(execution) => execution,
            Err(e) => {
                // The call never ran (e.g. RPC was unreachable): do not consume the sequence.
                self.state.write(account_key, previous);
                return Err(e.into());
            }
        };
        self.state.commit(&execution);
        let applied = Applied {
            success: execution.result.is_ok(),
            envelope: params["transaction"].as_str().unwrap_or_default().into(),
            result: b64(&transaction_result(&execution)?)?,
            meta: b64(&transaction_meta(execution)?)?,
        };
        self.transactions.borrow_mut().insert(hash.clone(), applied);
        Ok(reply("PENDING"))
    }

    fn get_transaction(&self, params: &Value) -> Handled {
        let hash = params["hash"]
            .as_str()
            .ok_or_else(|| invalid("params.hash is required"))?;
        let ledger = self.sequence();
        let time = self.close_time();
        let mut out = json!({
            "status": "NOT_FOUND", "txHash": hash,
            "latestLedger": ledger, "latestLedgerCloseTime": time,
            "oldestLedger": ledger, "oldestLedgerCloseTime": time,
        });
        if let Some(tx) = self.transactions.borrow().get(hash) {
            out["status"] = json!(if tx.success { "SUCCESS" } else { "FAILED" });
            out["ledger"] = json!(ledger);
            out["createdAt"] = json!(time);
            out["applicationOrder"] = json!(1);
            out["feeBump"] = json!(false);
            out["envelopeXdr"] = json!(tx.envelope);
            out["resultXdr"] = json!(tx.result);
            out["resultMetaXdr"] = json!(tx.meta);
        }
        Ok(out)
    }

    /// Create an account, or set the native balance of an existing one, on the fork only.
    fn fund(&self, params: &Value) -> Handled {
        let address = params["address"].as_str().unwrap_or_default();
        let account_id = AccountId::from_str(address)
            .map_err(|_| invalid(format!("{address:?} is not a G... account address")))?;
        let balance: i64 = match &params["balance"] {
            Value::Null => DEFAULT_FUNDING,
            Value::String(s) => s.parse().map_err(|_| invalid("balance must be stroops"))?,
            v => v
                .as_i64()
                .ok_or_else(|| invalid("balance must be stroops"))?,
        };
        if balance < 0 {
            return Err(invalid("balance must not be negative"));
        }
        let key = LedgerKey::Account(LedgerKeyAccount {
            account_id: account_id.clone(),
        });
        let mut entry = match self.state.read(&key)? {
            Some((entry, _)) => (*entry).clone(),
            None => LedgerEntry {
                last_modified_ledger_seq: self.sequence(),
                data: LedgerEntryData::Account(AccountEntry {
                    account_id,
                    balance: 0,
                    // New accounts start at (creation ledger) << 32.
                    seq_num: SequenceNumber(i64::from(self.sequence()) << 32),
                    num_sub_entries: 0,
                    inflation_dest: None,
                    flags: 0,
                    home_domain: String32::default(),
                    thresholds: Thresholds([1, 0, 0, 0]),
                    signers: Default::default(),
                    ext: AccountEntryExt::V0,
                }),
                ext: LedgerEntryExt::V0,
            },
        };
        let LedgerEntryData::Account(account) = &mut entry.data else {
            return Err(Error::Xdr("account key resolved to another entry type".into()).into());
        };
        let minimum = min_balance(account, self.state.ledger_info().base_reserve);
        if i128::from(balance) < minimum {
            return Err(invalid(format!(
                "balance {balance} is below the minimum balance of this account, {minimum} stroops (reserve and selling liabilities)"
            )));
        }
        account.balance = balance;
        entry.last_modified_ledger_seq = self.sequence();
        self.state.write(key, Some((Rc::new(entry), None)));
        Ok(json!({"address": address, "balance": balance.to_string()}))
    }
}

/// The smallest native balance the network allows `account` to hold, in stroops:
/// `(2 + subentries + sponsoring - sponsored) * base reserve + selling liabilities`.
fn min_balance(account: &AccountEntry, base_reserve: u32) -> i128 {
    let (mut sponsoring, mut sponsored, mut selling) = (0, 0, 0);
    if let AccountEntryExt::V1(v1) = &account.ext {
        selling = v1.liabilities.selling;
        if let AccountEntryExtensionV1Ext::V2(v2) = &v1.ext {
            sponsoring = v2.num_sponsoring;
            sponsored = v2.num_sponsored;
        }
    }
    let entries =
        2 + i128::from(account.num_sub_entries) + i128::from(sponsoring) - i128::from(sponsored);
    entries * i128::from(base_reserve) + i128::from(selling)
}

fn return_value_hash(
    value: &ScVal,
    events: &[ContractEvent],
) -> std::result::Result<Hash, RpcError> {
    let preimage = InvokeHostFunctionSuccessPreImage {
        return_value: value.clone(),
        events: events.to_vec().try_into()?,
    };
    Ok(Hash(
        Sha256::digest(preimage.to_xdr(Limits::none())?).into(),
    ))
}

fn transaction_result(execution: &Execution) -> std::result::Result<TransactionResult, RpcError> {
    let invoked = match &execution.result {
        Ok(value) => {
            InvokeHostFunctionResult::Success(return_value_hash(value, &execution.events)?)
        }
        Err(_) => InvokeHostFunctionResult::Trapped,
    };
    let operations = vec![OperationResult::OpInner(
        OperationResultTr::InvokeHostFunction(invoked),
    )]
    .try_into()?;
    Ok(TransactionResult {
        fee_charged: 0,
        result: if execution.result.is_ok() {
            TransactionResultResult::TxSuccess(operations)
        } else {
            TransactionResultResult::TxFailed(operations)
        },
        ext: TransactionResultExt::V0,
    })
}

fn transaction_meta(execution: Execution) -> std::result::Result<TransactionMeta, RpcError> {
    Ok(TransactionMeta::V4(TransactionMetaV4 {
        ext: ExtensionPoint::V0,
        tx_changes_before: Default::default(),
        operations: vec![OperationMetaV2 {
            ext: ExtensionPoint::V0,
            changes: Default::default(),
            events: execution.events.try_into()?,
        }]
        .try_into()?,
        tx_changes_after: Default::default(),
        soroban_meta: Some(SorobanTransactionMetaV2 {
            ext: SorobanTransactionMetaExt::V0,
            return_value: execution.result.ok(),
        }),
        events: Default::default(),
        diagnostic_events: execution.diagnostic_events.try_into()?,
    }))
}

/// Serve requests one at a time on `http`. Stops after `max_requests` if given.
pub fn serve(rpc: &RpcServer, http: &tiny_http::Server, max_requests: Option<usize>) -> Result<()> {
    let json_type = tiny_http::Header::from_bytes("Content-Type", "application/json")
        .map_err(|()| Error::Fork("invalid header".into()))?;
    for (served, mut request) in http.incoming_requests().enumerate() {
        let (status, body) = if request.method() != &tiny_http::Method::Post {
            (405, "POST only".to_string())
        } else {
            let mut body = String::new();
            let mut reader = std::io::Read::take(request.as_reader(), MAX_BODY + 1);
            match std::io::Read::read_to_string(&mut reader, &mut body) {
                Ok(n) if n as u64 <= MAX_BODY => (200, rpc.handle(&body).to_string()),
                Ok(_) => (413, "request too large".to_string()),
                Err(_) => (400, "bad request".to_string()),
            }
        };
        let mut response = tiny_http::Response::from_string(body).with_status_code(status);
        if status == 200 {
            response.add_header(json_type.clone());
        }
        if let Err(e) = request.respond(response) {
            eprintln!("mirrornet: connection error: {e}");
        }
        if max_requests.is_some_and(|max| served + 1 >= max) {
            break;
        }
    }
    Ok(())
}
