//! Read-only Stellar RPC access. Only `getLatestLedger`, `getNetwork`, `getLedgers` and
//! `getLedgerEntries` are ever called.

use crate::error::{Error, Result};
use serde_json::{json, Value};
use soroban_sdk::xdr::{
    LedgerEntry, LedgerEntryData, LedgerEntryExt, LedgerKey, Limits, ReadXdr, WriteXdr,
};
use std::time::Duration;

/// Documented maximum number of keys per `getLedgerEntries` call.
pub const MAX_KEYS_PER_CALL: usize = 200;

/// Retries for rate limiting (429) and transient server errors.
const MAX_RETRIES: u32 = 4;

#[derive(Clone, Debug)]
pub struct LatestLedger {
    pub sequence: u32,
    pub protocol_version: u32,
    /// Unix seconds, when the endpoint reports it.
    pub close_time: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct RemoteEntry {
    pub key: LedgerKey,
    pub entry: LedgerEntry,
    pub live_until: Option<u32>,
}

/// Source of live ledger state. [`HttpRpc`] is the real one; tests use in-memory fakes.
pub trait LedgerRpc {
    fn latest_ledger(&self) -> Result<LatestLedger>;
    /// The network passphrase.
    fn passphrase(&self) -> Result<String>;
    /// Close time (unix seconds) of a ledger, if the endpoint still retains it.
    fn ledger_close_time(&self, sequence: u32) -> Option<u64>;
    /// Entries that exist; missing keys are simply absent from the result.
    fn ledger_entries(&self, keys: &[LedgerKey]) -> Result<Vec<RemoteEntry>>;
}

pub struct HttpRpc {
    url: String,
    agent: ureq::Agent,
}

impl HttpRpc {
    pub fn new(url: impl Into<String>) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        Self {
            url: url.into(),
            agent,
        }
    }

    // The URL is left out of error messages because it may carry an API key.
    fn call(&self, method: &str, params: Value) -> Result<Value> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        let mut attempt = 0;
        let mut resp = loop {
            match self.agent.post(&self.url).send_json(&body) {
                Ok(resp) => break resp,
                Err(ureq::Error::StatusCode(code))
                    if (code == 429 || code >= 500) && attempt < MAX_RETRIES =>
                {
                    std::thread::sleep(Duration::from_millis(500 << attempt));
                    attempt += 1;
                }
                Err(ureq::Error::StatusCode(code)) => {
                    return Err(Error::Rpc(format!("{method}: HTTP status {code}")))
                }
                Err(e) => return Err(Error::Rpc(format!("{method}: request failed: {e}"))),
            }
        };
        let v: Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| Error::Rpc(format!("{method}: bad response: {e}")))?;
        if let Some(err) = v.get("error") {
            return Err(Error::Rpc(format!("{method}: {err}")));
        }
        v.get("result")
            .cloned()
            .ok_or_else(|| Error::Rpc(format!("{method}: missing result")))
    }
}

fn as_u64(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn as_u32(v: &Value) -> Option<u32> {
    as_u64(v).and_then(|n| u32::try_from(n).ok())
}

/// Decode one element of a `getLedgerEntries` response.
fn decode_entry(e: &Value) -> Result<RemoteEntry> {
    let field = |name: &str| {
        e[name]
            .as_str()
            .ok_or_else(|| Error::Rpc(format!("getLedgerEntries: entry without {name:?}")))
    };
    let key = LedgerKey::from_xdr_base64(field("key")?, Limits::none())?;
    let data = LedgerEntryData::from_xdr_base64(field("xdr")?, Limits::none())?;
    let ext = match e["extXdr"].as_str() {
        Some(x) => LedgerEntryExt::from_xdr_base64(x, Limits::none())?,
        None => LedgerEntryExt::V0,
    };
    Ok(RemoteEntry {
        key,
        entry: LedgerEntry {
            last_modified_ledger_seq: as_u32(&e["lastModifiedLedgerSeq"]).unwrap_or(0),
            data,
            ext,
        },
        live_until: as_u32(&e["liveUntilLedgerSeq"]),
    })
}

impl LedgerRpc for HttpRpc {
    fn latest_ledger(&self) -> Result<LatestLedger> {
        let r = self.call("getLatestLedger", json!({}))?;
        Ok(LatestLedger {
            sequence: as_u32(&r["sequence"])
                .ok_or_else(|| Error::Rpc("getLatestLedger: no sequence".into()))?,
            protocol_version: as_u32(&r["protocolVersion"])
                .ok_or_else(|| Error::Rpc("getLatestLedger: no protocolVersion".into()))?,
            close_time: as_u64(&r["closeTime"]),
        })
    }

    fn passphrase(&self) -> Result<String> {
        let r = self.call("getNetwork", json!({}))?;
        r["passphrase"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| Error::Rpc("getNetwork: no passphrase".into()))
    }

    fn ledger_close_time(&self, sequence: u32) -> Option<u64> {
        let r = self
            .call(
                "getLedgers",
                json!({"startLedger": sequence, "pagination": {"limit": 1}}),
            )
            .ok()?;
        as_u64(&r["ledgers"][0]["ledgerCloseTime"])
    }

    fn ledger_entries(&self, keys: &[LedgerKey]) -> Result<Vec<RemoteEntry>> {
        let mut out = Vec::new();
        for chunk in keys.chunks(MAX_KEYS_PER_CALL) {
            let b64: Vec<String> = chunk
                .iter()
                .map(|k| k.to_xdr_base64(Limits::none()).map_err(Error::from))
                .collect::<Result<_>>()?;
            let r = self.call("getLedgerEntries", json!({"keys": b64}))?;
            for e in r["entries"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
            {
                out.push(decode_entry(e)?);
            }
        }
        Ok(out)
    }
}

/// Used for offline forks: every call fails, so a cache miss is reported instead of fetched.
pub struct OfflineRpc;

fn offline<T>(what: &str) -> Result<T> {
    Err(Error::Rpc(format!(
        "offline fork: {what} is not in the cache (warm it by running once without offline mode)"
    )))
}

impl LedgerRpc for OfflineRpc {
    fn latest_ledger(&self) -> Result<LatestLedger> {
        offline("the latest ledger")
    }

    fn passphrase(&self) -> Result<String> {
        offline("the network passphrase")
    }

    fn ledger_close_time(&self, _: u32) -> Option<u64> {
        None
    }

    fn ledger_entries(&self, keys: &[LedgerKey]) -> Result<Vec<RemoteEntry>> {
        let key = keys
            .first()
            .map(|k| k.to_xdr_base64(Limits::none()))
            .transpose()?
            .unwrap_or_default();
        offline(&format!("ledger key {key}"))
    }
}
