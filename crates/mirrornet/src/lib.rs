//! Mirrornet: lazily fork live Stellar/Soroban ledger state into local tests.
//!
//! stellar-core cannot inject arbitrary state into a running node, so Mirrornet forks at the
//! Soroban host level: a [`MirrorSnapshotSource`] answers the host's storage reads by fetching
//! missing entries from a Stellar RPC `getLedgerEntries` endpoint and caching them on disk.
//! All writes stay local; nothing is ever sent to the network.
//!
//! ```no_run
//! use mirrornet::{fork, ForkConfig, Network};
//! use soroban_sdk::{token, Address, String};
//!
//! let f = fork(&ForkConfig::new("https://your-rpc.example", Network::Mainnet)).unwrap();
//! let xlm = Address::from_string(&String::from_str(
//!     &f.env,
//!     "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA",
//! ));
//! assert_eq!(token::TokenClient::new(&f.env, &xlm).decimals(), 7);
//! ```

pub mod cache;
pub mod error;
pub mod fork;
pub mod invoke;
pub mod network;
pub mod rpc;
pub mod serve;
pub mod source;
pub mod state;

pub use error::{Error, Result};
pub use fork::{fork, fork_with_rpc, Fork, ForkConfig};
pub use network::Network;
pub use source::MirrorSnapshotSource;
pub use state::ForkState;
