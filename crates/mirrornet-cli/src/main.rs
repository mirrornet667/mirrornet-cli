use clap::{Args, Parser, Subcommand};
use mirrornet::invoke::{parse_arg, InvokeRequest};
use mirrornet::serve::RpcServer;
use mirrornet::{fork, ForkConfig, ForkState, Network};
use std::path::PathBuf;
use std::rc::Rc;

const DEFAULT_CACHE: &str = ".mirrornet/cache";

#[derive(Parser)]
#[command(
    name = "mirrornet",
    version,
    about = "Fork live Stellar state into local Soroban calls"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Args)]
struct ForkArgs {
    /// mainnet, testnet or futurenet
    #[arg(long, default_value = "mainnet")]
    network: Network,
    /// Stellar RPC URL used for read-only fetching (not needed with --offline)
    #[arg(long, env = "MIRRORNET_RPC_URL", hide_env_values = true)]
    rpc_url: Option<String>,
    /// Pin the fork to a ledger sequence
    #[arg(long)]
    pin_ledger: Option<u32>,
    /// Disk cache root
    #[arg(long, default_value = DEFAULT_CACHE)]
    cache_dir: PathBuf,
    /// Use only the disk cache, never the network (needs --pin-ledger)
    #[arg(long, requires = "pin_ledger")]
    offline: bool,
}

impl ForkArgs {
    fn state(self) -> mirrornet::Result<(Rc<ForkState>, Network)> {
        let network = self.network;
        let config = ForkConfig {
            rpc_url: self.rpc_url.unwrap_or_default(),
            network,
            cache_dir: Some(self.cache_dir),
            pin_ledger: self.pin_ledger,
            offline: self.offline,
        };
        Ok((Rc::new(ForkState::new(fork(&config)?)), network))
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Run one contract call on a fork and print result, events, state changes and cost
    Invoke {
        #[command(flatten)]
        fork: ForkArgs,
        /// Contract address (C...)
        #[arg(long)]
        contract: String,
        /// Function name
        #[arg(long = "fn")]
        function: String,
        /// Argument as ScVal JSON, in order (repeatable)
        #[arg(long = "arg")]
        args: Vec<String>,
        /// Impersonate this address with mocked auth, on the fork only (repeatable)
        #[arg(long = "as")]
        as_addresses: Vec<String>,
        /// Compact single-line JSON (default is pretty)
        #[arg(long)]
        json: bool,
    },
    /// Serve a local Stellar-RPC-compatible endpoint backed by a fork
    Serve {
        #[command(flatten)]
        fork: ForkArgs,
        /// Port on 127.0.0.1; 0 picks a free one
        #[arg(long, default_value_t = 8787)]
        port: u16,
    },
    /// Inspect or delete the disk cache
    Cache {
        #[command(subcommand)]
        action: CacheCmd,
        /// Disk cache root
        #[arg(long, default_value = DEFAULT_CACHE, global = true)]
        cache_dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum CacheCmd {
    /// List cached ledgers with entry counts and sizes
    Stats,
    /// Delete all cached ledgers
    Clear,
}

fn main() {
    if let Err(e) = real_main() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().command {
        Cmd::Invoke {
            fork,
            contract,
            function,
            args,
            as_addresses,
            json,
        } => {
            let args = args
                .iter()
                .map(|a| parse_arg(a))
                .collect::<Result<Vec<_>, _>>()?;
            let (state, _) = fork.state()?;
            let request = InvokeRequest {
                contract,
                function,
                args,
                as_addresses,
            };
            let out = mirrornet::invoke::run(&state, &request)?;
            if json {
                println!("{out}");
            } else {
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
        }
        Cmd::Serve { fork, port } => {
            let (state, network) = fork.state()?;
            let http = tiny_http::Server::http(("127.0.0.1", port))
                .map_err(|e| format!("cannot listen on port {port}: {e}"))?;
            let port = http.server_addr().to_ip().map_or(port, |a| a.port());
            eprintln!(
                "mirrornet: forking {} at ledger {}",
                network.name(),
                state.ledger_info().sequence_number
            );
            // The JS helpers read this line to learn the port.
            println!("mirrornet: listening on http://127.0.0.1:{port}");
            let rpc = RpcServer::new(state, network.passphrase());
            mirrornet::serve::serve(&rpc, &http, None)?;
        }
        Cmd::Cache { action, cache_dir } => match action {
            CacheCmd::Stats => println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::to_value(mirrornet::cache::stats(
                    &cache_dir
                )?)?)?
            ),
            CacheCmd::Clear => println!(
                "removed {} cached ledger(s) from {}",
                mirrornet::cache::clear(&cache_dir)?,
                cache_dir.display()
            ),
        },
    }
    Ok(())
}
