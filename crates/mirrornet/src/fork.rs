use crate::cache::{DiskCache, LedgerMeta};
use crate::error::{Error, Result};
use crate::network::{passphrase_id, Network};
use crate::rpc::{HttpRpc, LedgerRpc, OfflineRpc};
use crate::source::MirrorSnapshotSource;
use soroban_sdk::testutils::{EnvTestConfig, LedgerInfo, SnapshotSource, SnapshotSourceInput};
use soroban_sdk::xdr::{ConfigSettingId, LedgerKey, LedgerKeyConfigSetting};
use soroban_sdk::Env;
use soroban_simulation::NetworkConfig;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct ForkConfig {
    pub rpc_url: String,
    pub network: Network,
    /// Disk cache root (e.g. `.mirrornet/cache`). `None` disables the disk cache.
    pub cache_dir: Option<PathBuf>,
    /// Pin to this ledger instead of the latest. RPC only serves current state, so entries
    /// first fetched after the pin may be newer than it (reported as a warning).
    pub pin_ledger: Option<u32>,
    /// Never call RPC; read everything from the cache. Needs `pin_ledger` and a warm cache.
    pub offline: bool,
}

impl ForkConfig {
    pub fn new(rpc_url: impl Into<String>, network: Network) -> Self {
        Self {
            rpc_url: rpc_url.into(),
            network,
            cache_dir: Some(PathBuf::from(".mirrornet/cache")),
            pin_ledger: None,
            offline: false,
        }
    }

    /// Replay a warm cache without any network access.
    pub fn offline(network: Network, cache_dir: impl Into<PathBuf>, pin_ledger: u32) -> Self {
        Self {
            rpc_url: String::new(),
            network,
            cache_dir: Some(cache_dir.into()),
            pin_ledger: Some(pin_ledger),
            offline: true,
        }
    }
}

/// A forked environment. Dereferences to the [`Env`].
pub struct Fork {
    pub env: Env,
    pub source: Rc<MirrorSnapshotSource>,
    pub ledger_info: LedgerInfo,
    pub network: Network,
    /// Fee and resource settings read from the forked network.
    pub network_config: NetworkConfig,
}

impl std::ops::Deref for Fork {
    type Target = Env;
    fn deref(&self) -> &Env {
        &self.env
    }
}

/// Fork live state over HTTP RPC (or from the cache alone when `cfg.offline` is set).
pub fn fork(cfg: &ForkConfig) -> Result<Fork> {
    if cfg.offline {
        fork_with_rpc(cfg, Box::new(OfflineRpc))
    } else if cfg.rpc_url.is_empty() {
        Err(Error::InvalidArg("an RPC URL is required".into()))
    } else {
        fork_with_rpc(cfg, Box::new(HttpRpc::new(cfg.rpc_url.clone())))
    }
}

/// Fork from any [`LedgerRpc`] implementation.
pub fn fork_with_rpc(cfg: &ForkConfig, rpc: Box<dyn LedgerRpc>) -> Result<Fork> {
    let meta = ledger_meta(cfg, rpc.as_ref())?;
    let host_protocol = soroban_env_host::meta::INTERFACE_VERSION.protocol;
    if meta.protocol_version > host_protocol {
        return Err(Error::Fork(format!(
            "the network is on protocol {}, but this build embeds a protocol {host_protocol} host; upgrade mirrornet",
            meta.protocol_version
        )));
    }

    // Inlined from soroban-sdk's private `default_ledger_info` (pub(crate) in 30.0.0).
    let mut info = LedgerInfo {
        protocol_version: meta.protocol_version,
        sequence_number: meta.sequence,
        timestamp: meta.timestamp,
        network_id: passphrase_id(&meta.passphrase),
        // 0.5 XLM, the base reserve of mainnet and testnet. It is a ledger header field, not
        // a config setting, so it is not part of `NetworkConfig`.
        base_reserve: 5_000_000,
        min_persistent_entry_ttl: 4096,
        min_temp_entry_ttl: 16,
        max_entry_ttl: 6_312_000,
    };

    let cache = cache_for(cfg, meta.sequence);
    let source = Rc::new(MirrorSnapshotSource::new(rpc, cache, meta.sequence));
    let network_config = load_network_config(&source)?;
    network_config.fill_config_fields_in_ledger_info(&mut info);
    source.set_restore_ttl(info.min_persistent_entry_ttl);

    let mut env = Env::from_ledger_snapshot(SnapshotSourceInput {
        source: source.clone() as Rc<dyn SnapshotSource>,
        ledger_info: Some(info.clone()),
        snapshot: None,
    });
    env.set_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    Ok(Fork {
        env,
        source,
        ledger_info: info,
        network: cfg.network,
        network_config,
    })
}

fn cache_for(cfg: &ForkConfig, ledger: u32) -> Option<DiskCache> {
    cfg.cache_dir
        .as_ref()
        .map(|d| DiskCache::new(d, cfg.network.name(), ledger))
}

/// Header of the ledger to fork at. A pinned ledger that is already cached is reused as is,
/// so the fork keeps the same timestamp after RPC has forgotten that ledger.
fn ledger_meta(cfg: &ForkConfig, rpc: &dyn LedgerRpc) -> Result<LedgerMeta> {
    if let Some(pin) = cfg.pin_ledger {
        if let Some(meta) = cache_for(cfg, pin).map(|c| c.meta()).transpose()?.flatten() {
            return check_passphrase(cfg, meta);
        }
    }
    if cfg.offline {
        return Err(Error::Fork(
            "offline mode needs a pinned ledger that is already in the cache".into(),
        ));
    }
    let latest = rpc.latest_ledger()?;
    let sequence = cfg.pin_ledger.unwrap_or(latest.sequence);
    if sequence > latest.sequence {
        return Err(Error::InvalidArg(format!(
            "cannot pin ledger {sequence}: the network is at {}",
            latest.sequence
        )));
    }
    let close_time = latest.close_time.filter(|_| sequence == latest.sequence);
    let timestamp = close_time
        .or_else(|| rpc.ledger_close_time(sequence))
        .ok_or_else(|| {
            Error::Fork(format!(
                "RPC does not report the close time of ledger {sequence}; pin a ledger it still retains"
            ))
        })?;
    let meta = check_passphrase(
        cfg,
        LedgerMeta {
            sequence,
            protocol_version: latest.protocol_version,
            timestamp,
            passphrase: rpc.passphrase()?,
        },
    )?;
    if let Some(cache) = cache_for(cfg, sequence) {
        cache.put_meta(&meta)?;
    }
    Ok(meta)
}

fn check_passphrase(cfg: &ForkConfig, meta: LedgerMeta) -> Result<LedgerMeta> {
    if meta.passphrase != cfg.network.passphrase() {
        return Err(Error::InvalidArg(format!(
            "network {} was requested, but the endpoint serves {:?}",
            cfg.network.name(),
            meta.passphrase
        )));
    }
    Ok(meta)
}

fn load_network_config(source: &MirrorSnapshotSource) -> Result<NetworkConfig> {
    let keys: Vec<LedgerKey> = [
        ConfigSettingId::ContractComputeV0,
        ConfigSettingId::ContractLedgerCostV0,
        ConfigSettingId::ContractLedgerCostExtV0,
        ConfigSettingId::ContractHistoricalDataV0,
        ConfigSettingId::ContractEventsV0,
        ConfigSettingId::ContractBandwidthV0,
        ConfigSettingId::StateArchival,
        ConfigSettingId::ContractCostParamsCpuInstructions,
        ConfigSettingId::ContractCostParamsMemoryBytes,
        ConfigSettingId::LiveSorobanStateSizeWindow,
    ]
    .into_iter()
    .map(|config_setting_id| LedgerKey::ConfigSetting(LedgerKeyConfigSetting { config_setting_id }))
    .collect();
    source.lookup_many(&keys)?;
    NetworkConfig::load_from_snapshot(source)
        .map_err(|e| Error::Fork(format!("cannot load network settings: {e:#}")))
}
