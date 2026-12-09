//! On-disk entry cache laid out as `<root>/<network>/<ledger>/<sha256(key)>.json`, plus a
//! `ledger.json` describing the pinned ledger so a warm cache can be replayed offline.

use crate::error::{Error, Result};
use crate::network::Network;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use soroban_sdk::xdr::{LedgerKey, Limits, WriteXdr};
use std::path::{Path, PathBuf};

/// A cached lookup. `entry` is `None` when the key was absent on the network.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CachedEntry {
    /// Base64 `LedgerKey` XDR.
    pub key: String,
    /// Base64 `LedgerEntry` XDR.
    pub entry: Option<String>,
    pub live_until: Option<u32>,
}

/// Header information of the pinned ledger.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LedgerMeta {
    pub sequence: u32,
    pub protocol_version: u32,
    /// Close time in unix seconds.
    pub timestamp: u64,
    pub passphrase: String,
}

pub struct DiskCache {
    dir: PathBuf,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match std::fs::read_to_string(path) {
        // A truncated or hand-edited file is treated as a miss and fetched again.
        Ok(s) => Ok(serde_json::from_str(&s).ok()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl DiskCache {
    pub fn new(root: impl Into<PathBuf>, network: &str, ledger: u32) -> Self {
        Self {
            dir: root.into().join(network).join(ledger.to_string()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, key: &LedgerKey) -> Result<PathBuf> {
        let bytes = key.to_xdr(Limits::none())?;
        let name: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(self.dir.join(format!("{name}.json")))
    }

    pub fn get(&self, key: &LedgerKey) -> Result<Option<CachedEntry>> {
        read_json(&self.path(key)?)
    }

    pub fn put(&self, key: &LedgerKey, value: &CachedEntry) -> Result<()> {
        self.write(&self.path(key)?, value)
    }

    pub fn meta(&self) -> Result<Option<LedgerMeta>> {
        read_json(&self.dir.join("ledger.json"))
    }

    pub fn put_meta(&self, meta: &LedgerMeta) -> Result<()> {
        self.write(&self.dir.join("ledger.json"), meta)
    }

    fn write<T: Serialize>(&self, path: &Path, value: &T) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        let bytes = serde_json::to_vec(value).map_err(|e| Error::Xdr(e.to_string()))?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }
}

/// Size of one cached ledger directory.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct LedgerStats {
    pub network: String,
    pub ledger: u32,
    pub entries: u64,
    pub bytes: u64,
}

fn ledger_dirs(root: &Path) -> Result<Vec<(String, u32, PathBuf)>> {
    let mut out = Vec::new();
    for network in Network::ALL {
        let dir = root.join(network.name());
        if !dir.is_dir() {
            continue;
        }
        for item in std::fs::read_dir(dir)? {
            let item = item?;
            let ledger = item.file_name().to_str().and_then(|n| n.parse().ok());
            if let (Some(ledger), true) = (ledger, item.path().is_dir()) {
                out.push((network.name().to_string(), ledger, item.path()));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Describe every cached ledger under `root`.
pub fn stats(root: &Path) -> Result<Vec<LedgerStats>> {
    ledger_dirs(root)?
        .into_iter()
        .map(|(network, ledger, dir)| {
            let (mut entries, mut bytes) = (0, 0);
            for file in std::fs::read_dir(dir)? {
                let file = file?;
                bytes += file.metadata()?.len();
                if file.file_name() != "ledger.json" {
                    entries += 1;
                }
            }
            Ok(LedgerStats {
                network,
                ledger,
                entries,
                bytes,
            })
        })
        .collect()
}

/// Remove every cached ledger directory under `root` and return how many were removed.
/// Only `<root>/<known network>/<number>` directories are touched.
pub fn clear(root: &Path) -> Result<usize> {
    let dirs = ledger_dirs(root)?;
    for (_, _, dir) in &dirs {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(dirs.len())
}
