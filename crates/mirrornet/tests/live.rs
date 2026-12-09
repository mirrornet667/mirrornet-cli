use mirrornet::{fork, ForkConfig, Network};
use soroban_sdk::{token, Address, String};

#[test]
#[ignore = "reads the public Stellar mainnet RPC"]
fn reads_native_asset_decimals() -> Result<(), Box<dyn std::error::Error>> {
    let rpc_url = std::env::var("MIRRORNET_RPC_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| "https://soroban-rpc.mainnet.stellar.gateway.fm".to_owned());
    let fork = fork(&ForkConfig::new(rpc_url, Network::Mainnet))?;
    let contract = Address::from_string(&String::from_str(
        &fork.env,
        "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA",
    ));
    assert_eq!(token::TokenClient::new(&fork.env, &contract).decimals(), 7);
    Ok(())
}
