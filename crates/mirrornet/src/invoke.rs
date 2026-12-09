//! One-shot contract calls on a fork, as printed by `mirrornet invoke`.

use crate::error::{Error, Result};
use crate::state::ForkState;
use serde_json::{json, Value};
use soroban_env_host::e2e_invoke::RecordingInvocationAuthMode;
use soroban_sdk::xdr::{
    AccountId, ContractEventType, HostFunction, InvokeContractArgs, Limits, PublicKey, ScAddress,
    ScString, ScSymbol, ScVal, SorobanAuthorizationEntry, SorobanCredentials, Uint256, WriteXdr,
};
use std::rc::Rc;
use std::str::FromStr;

pub struct InvokeRequest {
    pub contract: String,
    pub function: String,
    pub args: Vec<ScVal>,
    /// Addresses whose authorization is mocked locally (`G...` or `C...`). The first `G...`
    /// is also used as the transaction source account.
    pub as_addresses: Vec<String>,
}

/// Parse one `--arg`. A JSON object is canonical ScVal JSON (the stellar-cli format, e.g.
/// `{"u32":5}`). Shorthand: `true`/`false`, address strings (`G...`/`C...`) and other strings.
pub fn parse_arg(raw: &str) -> Result<ScVal> {
    let v: Value = serde_json::from_str(raw)
        .map_err(|e| Error::InvalidArg(format!("{raw}: not JSON ({e})")))?;
    match v {
        Value::Object(_) => {
            serde_json::from_value(v).map_err(|e| Error::InvalidArg(format!("{raw}: {e}")))
        }
        Value::Bool(b) => Ok(ScVal::Bool(b)),
        Value::String(s) => match ScAddress::from_str(&s) {
            Ok(a) => Ok(ScVal::Address(a)),
            Err(_) => Ok(ScVal::String(ScString(
                s.as_str()
                    .try_into()
                    .map_err(|e| Error::InvalidArg(format!("{raw}: {e}")))?,
            ))),
        },
        _ => Err(Error::InvalidArg(format!(
            "{raw}: numbers need an explicit type, e.g. {{\"u32\":5}} or {{\"i128\":\"5\"}}"
        ))),
    }
}

fn address(what: &str, s: &str) -> Result<ScAddress> {
    match ScAddress::from_str(s) {
        Ok(a @ (ScAddress::Account(_) | ScAddress::Contract(_))) => Ok(a),
        _ => Err(Error::InvalidArg(format!(
            "{what}: {s:?} is not a G... or C... address"
        ))),
    }
}

/// The address that has to authorize an entry recorded for `source`.
fn signer(entry: &SorobanAuthorizationEntry, source: &AccountId) -> ScAddress {
    match &entry.credentials {
        SorobanCredentials::SourceAccount => ScAddress::Account(source.clone()),
        SorobanCredentials::Address(c) | SorobanCredentials::AddressV2(c) => c.address.clone(),
        SorobanCredentials::AddressWithDelegates(c) => c.address_credentials.address.clone(),
    }
}

/// Execute the request and report result, events, state changes and cost.
pub fn run(state: &Rc<ForkState>, req: &InvokeRequest) -> Result<Value> {
    let impersonated = req
        .as_addresses
        .iter()
        .map(|a| address("--as", a))
        .collect::<Result<Vec<_>>>()?;
    let source = impersonated
        .iter()
        .find_map(|a| match a {
            ScAddress::Account(id) => Some(id.clone()),
            _ => None,
        })
        .unwrap_or_else(|| AccountId(PublicKey::PublicKeyTypeEd25519(Uint256([0; 32]))));
    let host_fn = HostFunction::InvokeContract(InvokeContractArgs {
        contract_address: address("--contract", &req.contract)?,
        function_name: ScSymbol(
            req.function
                .as_str()
                .try_into()
                .map_err(|_| Error::InvalidArg("function name is longer than 32".into()))?,
        ),
        args: req
            .args
            .clone()
            .try_into()
            .map_err(|_| Error::InvalidArg("too many arguments".into()))?,
    });
    // Recording mode accepts any signer; the signers are checked against `--as` below.
    let auth = || RecordingInvocationAuthMode::recording(false, false);
    let execution = state.execute(&host_fn, auth(), &source)?;
    let result = execution.result.as_ref().map_err(|e| {
        let events = &execution.diagnostic_events;
        let log: Vec<String> = events[events.len().saturating_sub(5)..]
            .iter()
            .map(|d| serde_json::to_string(&d.event.body).unwrap_or_default())
            .collect();
        Error::Host(format!("{e}\nlast diagnostic events:\n{}", log.join("\n")))
    })?;
    for entry in &execution.auth {
        let needed = signer(entry, &source);
        if !impersonated.contains(&needed) {
            return Err(Error::Host(format!(
                "this call needs authorization from {needed}; pass --as {needed} to impersonate it locally"
            )));
        }
    }
    let simulation = state.simulate(host_fn, auth(), &source)?;

    let events = execution
        .events
        .iter()
        .filter(|e| e.type_ == ContractEventType::Contract)
        .map(to_json)
        .collect::<Result<Vec<_>>>()?;
    let changes = execution
        .changes
        .iter()
        .map(|c| {
            Ok(json!({
                "type": c.kind(),
                "key": to_json(&c.key)?,
                "key_xdr": c.key.to_xdr_base64(Limits::none())?,
            }))
        })
        .collect::<Result<Vec<_>>>()?;
    let data = simulation.transaction_data.as_ref();
    let info = state.ledger_info();
    let stats = state.source().stats();
    Ok(json!({
        "contract": req.contract,
        "function": req.function,
        "result": to_json(result)?,
        "events": events,
        "state_changes": changes,
        "cost": {
            "cpu_instructions": simulation.simulated_instructions,
            "memory_bytes": simulation.simulated_memory,
            "disk_read_bytes": data.map(|d| d.resources.disk_read_bytes),
            "write_bytes": data.map(|d| d.resources.write_bytes),
            "read_only_entries": data.map(|d| d.resources.footprint.read_only.len()),
            "read_write_entries": data.map(|d| d.resources.footprint.read_write.len()),
            "resource_fee_stroops": data.map(|d| d.resource_fee),
        },
        "ledger": {"sequence": info.sequence_number, "protocol_version": info.protocol_version},
        "source": {"rpc_fetches": stats.rpc_fetches, "disk_hits": stats.disk_hits},
        "warnings": state.source().warnings(),
    }))
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| Error::Xdr(e.to_string()))
}
