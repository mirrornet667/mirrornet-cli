//! Mutable fork state: the lazy network view plus an in-memory overlay of local writes, and
//! execution of host functions against it using the same code Stellar RPC uses to simulate.

use crate::error::{Error, Result};
use crate::fork::Fork;
use crate::source::{MirrorSnapshotSource, Resolved};
use soroban_env_host::budget::Budget;
use soroban_env_host::e2e_invoke::{
    invoke_host_function_in_recording_mode, LedgerEntryChange, RecordingInvocationAuthMode,
};
use soroban_env_host::LedgerInfo;
use soroban_sdk::testutils::{HostError, SnapshotSource};
use soroban_sdk::xdr::{
    AccountId, ContractEvent, DiagnosticEvent, HostFunction, LedgerEntry, LedgerKey, Limits,
    ReadXdr, ScVal, SorobanAuthorizationEntry,
};
use soroban_simulation::simulation::{
    simulate_invoke_host_function_op, InvokeHostFunctionSimulationResult,
    SimulationAdjustmentConfig,
};
use soroban_simulation::NetworkConfig;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// One ledger entry whose contents changed.
#[derive(Clone, Debug)]
pub struct StateChange {
    pub key: LedgerKey,
    pub before: Option<LedgerEntry>,
    pub after: Option<LedgerEntry>,
}

impl StateChange {
    pub fn kind(&self) -> &'static str {
        match (&self.before, &self.after) {
            (None, _) => "created",
            (_, None) => "deleted",
            _ => "updated",
        }
    }
}

/// Outcome of running a host function on the fork.
#[derive(Debug)]
pub struct Execution {
    pub result: std::result::Result<ScVal, String>,
    /// Authorization the call asked for (or the enforced entries).
    pub auth: Vec<SorobanAuthorizationEntry>,
    pub events: Vec<ContractEvent>,
    pub diagnostic_events: Vec<DiagnosticEvent>,
    pub changes: Vec<StateChange>,
    /// Pending writes, applied by [`ForkState::commit`].
    writes: Vec<(LedgerKey, Resolved)>,
}

pub struct ForkState {
    source: Rc<MirrorSnapshotSource>,
    overlay: RefCell<BTreeMap<LedgerKey, Resolved>>,
    ledger_info: LedgerInfo,
    network_config: NetworkConfig,
}

impl ForkState {
    pub fn new(fork: Fork) -> Self {
        Self {
            source: fork.source,
            overlay: RefCell::default(),
            ledger_info: fork.ledger_info,
            network_config: fork.network_config,
        }
    }

    pub fn ledger_info(&self) -> &LedgerInfo {
        &self.ledger_info
    }

    pub fn source(&self) -> &MirrorSnapshotSource {
        &self.source
    }

    /// The current value of a key: local writes first, then the network.
    pub fn read(&self, key: &LedgerKey) -> Result<Resolved> {
        match self.overlay.borrow().get(key) {
            Some(local) => Ok(local.clone()),
            None => self.source.lookup(key),
        }
    }

    /// Batch the network reads for keys that are about to be read one by one.
    pub fn prefetch(&self, keys: &[LedgerKey]) -> Result<()> {
        self.source.lookup_many(keys)
    }

    /// Overwrite an entry locally.
    pub fn write(&self, key: LedgerKey, value: Resolved) {
        self.overlay.borrow_mut().insert(key, value);
    }

    /// Drop every local write, returning to the forked network state.
    pub fn reset(&self) {
        self.overlay.borrow_mut().clear();
    }

    /// Simulate as Stellar RPC `simulateTransaction` does: footprint, resources and fee.
    /// Nothing is written.
    pub fn simulate(
        self: &Rc<Self>,
        host_fn: HostFunction,
        auth: RecordingInvocationAuthMode,
        source_account: &AccountId,
    ) -> Result<InvokeHostFunctionSimulationResult> {
        self.source.take_error();
        let sim = simulate_invoke_host_function_op(
            self.clone() as Rc<dyn SnapshotSource>,
            &self.network_config,
            &SimulationAdjustmentConfig::default_adjustment(),
            &self.ledger_info,
            host_fn,
            auth,
            source_account,
            [0; 32],
            true,
        );
        match self.source.take_error() {
            Some(e) => Err(Error::Rpc(e)),
            None => sim.map_err(|e| Error::Host(format!("{e:#}"))),
        }
    }

    /// Run a host function. Writes are collected in the result but not applied.
    pub fn execute(
        self: &Rc<Self>,
        host_fn: &HostFunction,
        auth: RecordingInvocationAuthMode,
        source_account: &AccountId,
    ) -> Result<Execution> {
        self.source.take_error();
        let budget = self.budget()?;
        let mut diagnostic_events = Vec::new();
        let run = invoke_host_function_in_recording_mode(
            &budget,
            true,
            host_fn,
            source_account,
            auth,
            self.ledger_info.clone(),
            self.clone() as Rc<dyn SnapshotSource>,
            [0; 32],
            &mut diagnostic_events,
        );
        if let Some(e) = self.source.take_error() {
            return Err(Error::Rpc(e));
        }
        let mut execution = Execution {
            result: Err(String::new()),
            auth: Vec::new(),
            events: Vec::new(),
            diagnostic_events,
            changes: Vec::new(),
            writes: Vec::new(),
        };
        match run {
            Err(e) => execution.result = Err(describe(&e)),
            Ok(r) => match r.invoke_result {
                Err(e) => execution.result = Err(describe(&e)),
                Ok(value) => {
                    execution.result = Ok(value);
                    execution.auth = r.auth;
                    execution.events = r.contract_events;
                    for change in &r.ledger_changes {
                        self.collect(change, &mut execution)?;
                    }
                }
            },
        }
        Ok(execution)
    }

    /// Apply the writes of a successful execution to the fork.
    pub fn commit(&self, execution: &Execution) {
        let mut overlay = self.overlay.borrow_mut();
        for (key, value) in &execution.writes {
            overlay.insert(key.clone(), value.clone());
        }
    }

    // Same limits the network gives a single transaction.
    fn budget(&self) -> Result<Budget> {
        Budget::try_from_configs(
            self.network_config.tx_max_instructions as u64,
            u64::from(self.network_config.tx_memory_limit),
            self.network_config.cpu_cost_params.clone(),
            self.network_config.memory_cost_params.clone(),
        )
        .map_err(|e| Error::Host(describe(&e)))
    }

    fn collect(&self, change: &LedgerEntryChange, execution: &mut Execution) -> Result<()> {
        let key = LedgerKey::from_xdr(change.encoded_key.as_slice(), Limits::none())?;
        let current = self.read(&key)?;
        let live_until = change
            .ttl_change
            .as_ref()
            .map(|t| t.new_live_until_ledger)
            .or_else(|| current.as_ref().and_then(|c| c.1));
        if change.read_only {
            // Read-only entries can still have their TTL extended.
            if let Some((entry, old)) = current {
                if live_until != old {
                    execution.writes.push((key, Some((entry, live_until))));
                }
            }
            return Ok(());
        }
        let before = current.map(|(entry, _)| (*entry).clone());
        let after = match &change.encoded_new_value {
            Some(bytes) => {
                let mut entry = LedgerEntry::from_xdr(bytes.as_slice(), Limits::none())?;
                if before.as_ref().map(|b| &b.data) != Some(&entry.data) {
                    entry.last_modified_ledger_seq = self.ledger_info.sequence_number;
                }
                Some(entry)
            }
            None => None,
        };
        let stored = after.clone().map(|e| (Rc::new(e), live_until));
        execution.writes.push((key.clone(), stored));
        if before.as_ref().map(|b| &b.data) != after.as_ref().map(|a| &a.data) {
            execution.changes.push(StateChange { key, before, after });
        }
        Ok(())
    }
}

/// First line of a host error, e.g. `HostError: Error(Contract, #10)`. The event log is
/// reported separately as diagnostic events.
pub(crate) fn describe(e: &HostError) -> String {
    format!("{e:?}")
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

impl SnapshotSource for ForkState {
    fn get(&self, key: &Rc<LedgerKey>) -> std::result::Result<Resolved, HostError> {
        self.read(key).map_err(|e| self.source.host_error(e))
    }
}
