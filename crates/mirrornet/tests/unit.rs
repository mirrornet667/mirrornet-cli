//! Behaviour that needs no recorded network state: argument parsing, the cache, the lazy
//! source against an in-memory RPC, and the HTTP client against a local stub.

use mirrornet::cache::{self, CachedEntry, DiskCache};
use mirrornet::invoke::parse_arg;
use mirrornet::rpc::{HttpRpc, LatestLedger, LedgerRpc, RemoteEntry};
use mirrornet::{fork_with_rpc, ForkConfig, MirrorSnapshotSource, Network};
use soroban_sdk::testutils::SnapshotSource;
use soroban_sdk::xdr::{
    ContractDataDurability, ContractDataEntry, ContractId, ExtensionPoint, Hash, LedgerEntry,
    LedgerEntryData, LedgerEntryExt, LedgerKey, LedgerKeyContractData, Limits, ScAddress, ScVal,
    WriteXdr,
};
use std::cell::Cell;
use std::rc::Rc;

const PIN: u32 = 1_000;

fn key(n: u32, durability: ContractDataDurability) -> LedgerKey {
    LedgerKey::ContractData(LedgerKeyContractData {
        contract: ScAddress::Contract(ContractId(Hash([1; 32]))),
        key: ScVal::U32(n),
        durability,
    })
}

/// Answers every key except `U32(0)`, with a TTL and modification ledger of our choosing.
struct FakeRpc {
    calls: Rc<Cell<u32>>,
    live_until: u32,
    last_modified: u32,
    passphrase: &'static str,
    protocol: u32,
}

impl FakeRpc {
    fn new(live_until: u32) -> Self {
        Self {
            calls: Rc::default(),
            live_until,
            last_modified: PIN - 1,
            passphrase: "Test SDF Network ; September 2015",
            protocol: 30,
        }
    }
}

impl LedgerRpc for FakeRpc {
    fn latest_ledger(&self) -> mirrornet::Result<LatestLedger> {
        Ok(LatestLedger {
            sequence: PIN,
            protocol_version: self.protocol,
            close_time: Some(1),
        })
    }
    fn passphrase(&self) -> mirrornet::Result<String> {
        Ok(self.passphrase.into())
    }
    fn ledger_close_time(&self, _: u32) -> Option<u64> {
        Some(1)
    }
    fn ledger_entries(&self, keys: &[LedgerKey]) -> mirrornet::Result<Vec<RemoteEntry>> {
        self.calls.set(self.calls.get() + 1);
        Ok(keys
            .iter()
            .filter_map(|k| {
                let LedgerKey::ContractData(d) = k else {
                    return None;
                };
                (d.key != ScVal::U32(0)).then(|| RemoteEntry {
                    key: k.clone(),
                    entry: LedgerEntry {
                        last_modified_ledger_seq: self.last_modified,
                        data: LedgerEntryData::ContractData(ContractDataEntry {
                            ext: ExtensionPoint::V0,
                            contract: d.contract.clone(),
                            key: d.key.clone(),
                            durability: d.durability,
                            val: ScVal::Bool(true),
                        }),
                        ext: LedgerEntryExt::V0,
                    },
                    live_until: Some(self.live_until),
                })
            })
            .collect())
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mirrornet-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn source_fetches_once_and_replays_from_disk() {
    let dir = temp_dir("replay");
    let rpc = FakeRpc::new(PIN + 10);
    let calls = rpc.calls.clone();
    let cache = Some(DiskCache::new(&dir, "testnet", PIN));
    let source = MirrorSnapshotSource::new(Box::new(rpc), cache, PIN);
    let present = key(1, ContractDataDurability::Persistent);
    let absent = key(0, ContractDataDurability::Persistent);
    source
        .lookup_many(&[present.clone(), absent.clone()])
        .unwrap();
    assert!(source.lookup(&present).unwrap().is_some());
    assert!(source.lookup(&absent).unwrap().is_none());
    assert_eq!(calls.get(), 1, "batched and memoised");

    let rpc = FakeRpc::new(0);
    let calls = rpc.calls.clone();
    let cache = Some(DiskCache::new(&dir, "testnet", PIN));
    let replay = MirrorSnapshotSource::new(Box::new(rpc), cache, PIN);
    assert_eq!(replay.lookup(&present).unwrap().unwrap().1, Some(PIN + 10));
    assert!(replay.lookup(&absent).unwrap().is_none());
    assert_eq!(calls.get(), 0, "absence is cached too");
    assert_eq!(replay.stats().disk_hits, 2);

    let stats = cache::stats(&dir).unwrap();
    assert_eq!((stats.len(), stats[0].entries), (1, 2));
    assert_eq!(cache::clear(&dir).unwrap(), 1);
    assert!(cache::stats(&dir).unwrap().is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn archived_persistent_entries_are_restored_and_expired_temporary_ones_are_gone() {
    let source = MirrorSnapshotSource::new(Box::new(FakeRpc::new(PIN - 5)), None, PIN);
    source.set_restore_ttl(100);
    let persistent = key(1, ContractDataDurability::Persistent);
    let temporary = key(2, ContractDataDurability::Temporary);

    // The network view keeps the real TTL; the Env view presents it as restored.
    assert_eq!(
        source.lookup(&persistent).unwrap().unwrap().1,
        Some(PIN - 5)
    );
    let seen = source.get(&Rc::new(persistent)).unwrap().unwrap();
    assert_eq!(seen.1, Some(PIN + 99));
    assert!(source.lookup(&temporary).unwrap().is_none());
    assert!(source.warnings().iter().any(|w| w.contains("archived")));
}

#[test]
fn warns_when_an_entry_is_newer_than_the_pin() {
    let mut rpc = FakeRpc::new(PIN + 10);
    rpc.last_modified = PIN + 1;
    let source = MirrorSnapshotSource::new(Box::new(rpc), None, PIN);
    source
        .lookup(&key(1, ContractDataDurability::Persistent))
        .unwrap();
    assert!(source.warnings()[0].contains("after the pin"));
}

#[test]
fn corrupt_cache_files_are_treated_as_misses() {
    let dir = temp_dir("corrupt");
    let cache = DiskCache::new(&dir, "testnet", PIN);
    let k = key(1, ContractDataDurability::Persistent);
    let value = CachedEntry {
        key: k.to_xdr_base64(Limits::none()).unwrap(),
        entry: None,
        live_until: None,
    };
    cache.put(&k, &value).unwrap();
    assert_eq!(cache.get(&k).unwrap(), Some(value));
    for file in std::fs::read_dir(cache.dir()).unwrap() {
        std::fs::write(file.unwrap().path(), "{").unwrap();
    }
    assert_eq!(cache.get(&k).unwrap(), None);
    std::fs::remove_dir_all(dir).unwrap();
}

fn fork_error(rpc: FakeRpc, config: ForkConfig) -> String {
    match fork_with_rpc(&config, Box::new(rpc)) {
        Ok(_) => panic!("fork should fail"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn rejects_a_wrong_network_a_newer_protocol_and_a_future_pin() {
    let config = |network| {
        let mut c = ForkConfig::new("unused", network);
        c.cache_dir = None;
        c
    };
    let e = fork_error(FakeRpc::new(0), config(Network::Mainnet));
    assert!(e.contains("endpoint serves"), "{e}");

    let mut rpc = FakeRpc::new(0);
    rpc.protocol = 99;
    let e = fork_error(rpc, config(Network::Testnet));
    assert!(e.contains("protocol 99"), "{e}");

    let mut future = config(Network::Testnet);
    future.pin_ledger = Some(PIN + 1);
    let e = fork_error(FakeRpc::new(0), future);
    assert!(e.contains("cannot pin"), "{e}");
}

#[test]
fn offline_fork_needs_a_cached_ledger() {
    let config = ForkConfig::offline(Network::Mainnet, temp_dir("empty"), 5);
    let e = match mirrornet::fork(&config) {
        Ok(_) => panic!("fork should fail"),
        Err(e) => e.to_string(),
    };
    assert!(e.contains("offline"), "{e}");
}

#[test]
fn argument_shorthand() {
    assert_eq!(parse_arg("true").unwrap(), ScVal::Bool(true));
    assert_eq!(parse_arg(r#"{"u32":5}"#).unwrap(), ScVal::U32(5));
    let contract = r#""CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA""#;
    assert!(matches!(parse_arg(contract).unwrap(), ScVal::Address(_)));
    assert!(matches!(parse_arg(r#""hello""#).unwrap(), ScVal::String(_)));
    assert!(parse_arg("5")
        .unwrap_err()
        .to_string()
        .contains("explicit type"));
    assert!(parse_arg("nope").is_err());
}

#[test]
fn network_names_round_trip() {
    for n in Network::ALL {
        assert_eq!(n.name().parse::<Network>().unwrap(), n);
    }
    assert!("main".parse::<Network>().is_err());
}

#[test]
fn http_client_retries_rate_limits_and_hides_the_url() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let stub = std::thread::spawn(move || {
        let replies = [
            (429, "slow down"),
            (
                200,
                r#"{"result":{"sequence":7,"protocolVersion":30,"closeTime":"9"}}"#,
            ),
            (403, "no"),
        ];
        for (status, body) in replies {
            let request = server.recv().unwrap();
            let response = tiny_http::Response::from_string(body).with_status_code(status);
            request.respond(response).unwrap();
        }
    });
    let rpc = HttpRpc::new(format!("http://127.0.0.1:{port}/secret-api-key"));
    let latest = rpc.latest_ledger().unwrap();
    assert_eq!((latest.sequence, latest.close_time), (7, Some(9)));
    let e = rpc.passphrase().unwrap_err().to_string();
    assert!(e.contains("403") && !e.contains("secret-api-key"), "{e}");
    stub.join().unwrap();
}
