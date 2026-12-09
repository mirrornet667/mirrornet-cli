//! Supply to a real Blend pool on a mainnet fork. Nothing is sent to the network.
//!
//! ```text
//! MIRRORNET_RPC_URL=<mainnet rpc> cargo run -p mirrornet --example blend_supply
//! ```

mod scenario;

use mirrornet::{fork, ForkConfig, Network};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rpc_url =
        std::env::var("MIRRORNET_RPC_URL").map_err(|_| "set MIRRORNET_RPC_URL to a mainnet RPC")?;
    let mut config = ForkConfig::new(rpc_url, Network::Mainnet);
    if let Ok(pin) = std::env::var("MIRRORNET_PIN_LEDGER") {
        config.pin_ledger = Some(pin.parse()?);
    }
    if let Ok(dir) = std::env::var("MIRRORNET_CACHE_DIR") {
        config.cache_dir = Some(dir.into());
    }
    let f = fork(&config)?;
    println!("forked mainnet at ledger {}", f.ledger_info.sequence_number);
    println!("{:?}", scenario::supply(&f.env));
    for warning in f.source.warnings() {
        println!("warning: {warning}");
    }
    Ok(())
}
