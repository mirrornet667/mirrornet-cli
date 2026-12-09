//! Read-only calls against real mainnet contracts, run on a local fork.
//!
//! ```text
//! MIRRORNET_RPC_URL=<mainnet rpc> cargo run -p mirrornet --example read_mainnet
//! ```

use mirrornet::{fork, ForkConfig, Network};
use soroban_sdk::{token, Address, String};

/// Stellar Asset Contract of native XLM on mainnet.
const XLM: &str = "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA";
/// Stellar Asset Contract of Circle USDC on mainnet.
const USDC: &str = "CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rpc_url =
        std::env::var("MIRRORNET_RPC_URL").map_err(|_| "set MIRRORNET_RPC_URL to a mainnet RPC")?;
    let f = fork(&ForkConfig::new(rpc_url, Network::Mainnet))?;
    println!("forked mainnet at ledger {}", f.ledger_info.sequence_number);
    for id in [XLM, USDC] {
        let address = Address::from_string(&String::from_str(&f.env, id));
        let token = token::TokenClient::new(&f.env, &address);
        println!(
            "{id}: symbol={} decimals={}",
            token.symbol().to_string(),
            token.decimals()
        );
    }
    Ok(())
}
