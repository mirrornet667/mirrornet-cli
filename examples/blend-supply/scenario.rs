//! Supply USDC to the live Blend "Fixed V2" pool on a mainnet fork. Shared by the example and
//! the offline replay test.
//!
//! Contract addresses: <https://github.com/blend-capital/blend-utils/blob/main/mainnet.contracts.json>

use soroban_sdk::testutils::Address as _;
use soroban_sdk::{contracttype, token, vec, Address, Env, IntoVal, Map, String, Symbol, Val};

pub const POOL: &str = "CAJJZSGMMM3PD7N33TAPHGBUGTB43OC73HVIK2L2G6BNGGGYOSSYBXBD";
pub const USDC: &str = "CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75";
/// 100 USDC (7 decimals).
pub const AMOUNT: i128 = 100 * 10_000_000;

/// Blend pool request type for supplying collateral.
const SUPPLY_COLLATERAL: u32 = 2;

#[contracttype]
#[derive(Clone)]
pub struct Request {
    pub address: Address,
    pub amount: i128,
    pub request_type: u32,
}

#[contracttype]
#[derive(Clone)]
pub struct Positions {
    pub collateral: Map<u32, i128>,
    pub liabilities: Map<u32, i128>,
    pub supply: Map<u32, i128>,
}

#[derive(Debug)]
#[allow(dead_code)] // inspected by callers / printed in the example main
pub struct Outcome {
    pub user_balance_after: i128,
    pub pool_balance_change: i128,
    /// bTokens credited to the user as collateral.
    pub collateral_tokens: i128,
}

pub fn supply(env: &Env) -> Outcome {
    // Authorization is mocked: this only exists inside the fork.
    env.mock_all_auths();
    let address = |s: &str| Address::from_string(&String::from_str(env, s));
    let (pool, usdc) = (address(POOL), address(USDC));
    let user = Address::generate(env);

    // Impersonate the USDC admin to give a brand new user real mainnet USDC to work with.
    token::StellarAssetClient::new(env, &usdc).mint(&user, &AMOUNT);
    let token = token::TokenClient::new(env, &usdc);
    let pool_before = token.balance(&pool);

    let requests = vec![
        env,
        Request {
            address: usdc.clone(),
            amount: AMOUNT,
            request_type: SUPPLY_COLLATERAL,
        },
    ];
    let args: soroban_sdk::Vec<Val> = vec![
        env,
        user.into_val(env),
        user.into_val(env),
        user.into_val(env),
        requests.into_val(env),
    ];
    let positions: Positions = env.invoke_contract(&pool, &Symbol::new(env, "submit"), args);

    Outcome {
        user_balance_after: token.balance(&user),
        pool_balance_change: token.balance(&pool) - pool_before,
        collateral_tokens: positions.collateral.values().iter().sum(),
    }
}
