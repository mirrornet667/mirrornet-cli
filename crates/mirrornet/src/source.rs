//! The lazy fork: a [`SnapshotSource`] that fetches missing entries from RPC and caches them.

use crate::cache::{CachedEntry, DiskCache};
use crate::error::{Error, Result};
use crate::rpc::{LedgerRpc, RemoteEntry};
use soroban_sdk::testutils::{HostError, SnapshotSource};
use soroban_sdk::xdr::{
    ContractDataDurability, LedgerEntry, LedgerKey, Limits, ReadXdr, ScErrorCode, ScErrorType,
    WriteXdr,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Counters describing where entries came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceStats {
    pub disk_hits: u64,
    /// Keys requested from RPC.
    pub rpc_fetches: u64,
    pub absent: u64,
}

/// A ledger entry and, for contract data and code, the ledger it lives until.
pub type Resolved = Option<(Rc<LedgerEntry>, Option<u32>)>;

pub struct MirrorSnapshotSource {
    rpc: Box<dyn LedgerRpc>,
    cache: Option<DiskCache>,
    pin: u32,
    restore_ttl: Cell<u32>,
    resolved: RefCell<BTreeMap<LedgerKey, Resolved>>,
    stats: RefCell<SourceStats>,
    warnings: RefCell<Vec<String>>,
    last_error: RefCell<Option<String>>,
}

/// Durability of keys that carry a TTL.
fn durability(key: &LedgerKey) -> Option<ContractDataDurability> {
    match key {
        LedgerKey::ContractData(d) => Some(d.durability),
        LedgerKey::ContractCode(_) => Some(ContractDataDurability::Persistent),
        _ => None,
    }
}

impl MirrorSnapshotSource {
    /// `pin` is the ledger the fork is pinned to.
    pub fn new(rpc: Box<dyn LedgerRpc>, cache: Option<DiskCache>, pin: u32) -> Self {
        Self {
            rpc,
            cache,
            pin,
            restore_ttl: Cell::new(1),
            resolved: RefCell::default(),
            stats: RefCell::default(),
            warnings: RefCell::default(),
            last_error: RefCell::default(),
        }
    }

    /// Live-for length given to archived entries restored for the [`soroban_sdk::Env`].
    pub fn set_restore_ttl(&self, ledgers: u32) {
        self.restore_ttl.set(ledgers.max(1));
    }

    pub fn stats(&self) -> SourceStats {
        self.stats.borrow().clone()
    }

    pub fn warnings(&self) -> Vec<String> {
        self.warnings.borrow().clone()
    }

    /// The reason the last host read failed. The host only reports a generic storage error.
    pub fn take_error(&self) -> Option<String> {
        self.last_error.borrow_mut().take()
    }

    fn warn(&self, msg: String) {
        let mut w = self.warnings.borrow_mut();
        if !w.contains(&msg) {
            w.push(msg);
        }
    }

    /// Resolve a key as the network has it: memory, then disk cache, then RPC. Archived
    /// persistent entries keep their past `live_until`; expired temporary entries are gone.
    pub fn lookup(&self, key: &LedgerKey) -> Result<Resolved> {
        self.lookup_many(std::slice::from_ref(key))?;
        Ok(self.resolved.borrow().get(key).cloned().flatten())
    }

    /// Resolve several keys, batching whatever has to come from RPC.
    pub fn lookup_many(&self, keys: &[LedgerKey]) -> Result<()> {
        let mut missing = Vec::new();
        for key in keys {
            if self.resolved.borrow().contains_key(key) || missing.contains(key) {
                continue;
            }
            let cached = self.cache.as_ref().map(|c| c.get(key)).transpose()?;
            match cached.flatten() {
                Some(cached) => {
                    self.stats.borrow_mut().disk_hits += 1;
                    self.remember(key, decode(&cached)?);
                }
                None => missing.push(key.clone()),
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let mut found: BTreeMap<LedgerKey, RemoteEntry> = self
            .rpc
            .ledger_entries(&missing)?
            .into_iter()
            .map(|e| (e.key.clone(), e))
            .collect();
        self.stats.borrow_mut().rpc_fetches += missing.len() as u64;
        for key in &missing {
            let remote = found.remove(key);
            if let Some(cache) = &self.cache {
                let cached = CachedEntry {
                    key: key.to_xdr_base64(Limits::none())?,
                    entry: remote
                        .as_ref()
                        .map(|r| r.entry.to_xdr_base64(Limits::none()))
                        .transpose()?,
                    live_until: remote.as_ref().and_then(|r| r.live_until),
                };
                cache.put(key, &cached)?;
            }
            self.remember(key, remote.map(|r| (Rc::new(r.entry), r.live_until)));
        }
        Ok(())
    }

    fn remember(&self, key: &LedgerKey, mut value: Resolved) {
        if let Some((entry, live_until)) = &value {
            if entry.last_modified_ledger_seq > self.pin {
                self.warn(format!(
                    "an entry was modified at ledger {}, after the pin {}; this fork is not an exact snapshot of the pin",
                    entry.last_modified_ledger_seq, self.pin
                ));
            }
            if live_until.is_some_and(|l| l < self.pin) {
                match durability(key) {
                    Some(ContractDataDurability::Temporary) => value = None,
                    _ => self.warn(
                        "an archived persistent entry was read; on the real network a transaction pays to restore it"
                            .to_string(),
                    ),
                }
            }
        }
        if value.is_none() {
            self.stats.borrow_mut().absent += 1;
        }
        self.resolved.borrow_mut().insert(key.clone(), value);
    }

    pub(crate) fn host_error(&self, e: Error) -> HostError {
        // Callers wrap this in `Error::Rpc` again, so keep only the message of an RPC error.
        *self.last_error.borrow_mut() = Some(match e {
            Error::Rpc(message) => message,
            other => other.to_string(),
        });
        HostError::from(soroban_sdk::Error::from_type_and_code(
            ScErrorType::Storage,
            ScErrorCode::InternalError,
        ))
    }
}

fn decode(c: &CachedEntry) -> Result<Resolved> {
    let Some(b64) = &c.entry else { return Ok(None) };
    let entry = LedgerEntry::from_xdr_base64(b64, Limits::none())?;
    Ok(Some((Rc::new(entry), c.live_until)))
}

/// The view used by [`soroban_sdk::Env`], which cannot auto-restore: archived persistent
/// entries are presented as already restored.
impl SnapshotSource for MirrorSnapshotSource {
    fn get(&self, key: &Rc<LedgerKey>) -> std::result::Result<Resolved, HostError> {
        let found = self.lookup(key).map_err(|e| {
            eprintln!("mirrornet: {e}");
            self.host_error(e)
        })?;
        Ok(found.map(|(entry, live_until)| {
            let live_until = live_until.map(|l| {
                if l < self.pin {
                    self.pin.saturating_add(self.restore_ttl.get() - 1)
                } else {
                    l
                }
            });
            (entry, live_until)
        }))
    }
}
