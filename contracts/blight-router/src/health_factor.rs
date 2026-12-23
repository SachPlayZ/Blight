//! Blend v2's health factor calculation, with the same rounding.
//!
//! Ported from `pool/src/pool/health_factor.rs` and `reserve.rs` in
//! <https://github.com/blend-capital/blend-contracts-v2>. See THIRD_PARTY.md for its MIT notice.

use blend_contract_sdk::pool;
use soroban_fixed_point_math::SorobanFixedPoint;
use soroban_sdk::{contractclient, contracttype, panic_with_error, Address, Env, Symbol};

use crate::RouterError;

const SCALAR_7: i128 = 1_0000000;
const SCALAR_12: i128 = 1_000_000_000_000;
const MAX_PRICE_AGE: u64 = 24 * 60 * 60;

/// SEP-40 asset.
#[contracttype]
#[derive(Clone)]
#[allow(dead_code)]
pub enum Asset {
    Stellar(Address),
    Other(Symbol),
}

/// SEP-40 price.
#[contracttype]
#[derive(Clone)]
pub struct PriceData {
    pub price: i128,
    pub timestamp: u64,
}

#[contractclient(name = "OracleClient")]
#[allow(dead_code)]
trait Oracle {
    fn decimals(e: Env) -> u32;
    fn lastprice(e: Env, asset: Asset) -> Option<PriceData>;
}

/// A health factor in the oracle's decimals, as Blend computes it.
pub struct HealthFactor {
    value: i128,
    scalar: i128,
}

impl HealthFactor {
    /// Calculate a borrower's current health factor, or `None` without debt.
    pub fn load(e: &Env, pool: &pool::Client, borrower: &Address) -> Option<Self> {
        let positions = pool.get_positions(borrower);
        if positions.liabilities.is_empty() {
            return None;
        }

        let oracle = OracleClient::new(e, &pool.get_config().oracle);
        let scalar = 10i128.pow(oracle.decimals());
        let mut collateral_base = 0;
        let mut liability_base = 0;
        for (i, asset) in pool.get_reserve_list().iter().enumerate() {
            let b_tokens = positions.collateral.get(i as u32).unwrap_or(0);
            let d_tokens = positions.liabilities.get(i as u32).unwrap_or(0);
            if b_tokens == 0 && d_tokens == 0 {
                continue;
            }
            let reserve = pool.get_reserve(&asset);
            let price = load_price(e, &oracle, asset);

            if b_tokens > 0 {
                let effective = b_tokens
                    .fixed_mul_floor(e, &reserve.data.b_rate, &SCALAR_12)
                    .fixed_mul_floor(e, &(reserve.config.c_factor as i128), &SCALAR_7);
                collateral_base += price.fixed_mul_floor(e, &effective, &reserve.scalar);
            }
            if d_tokens > 0 {
                let effective = d_tokens
                    .fixed_mul_ceil(e, &reserve.data.d_rate, &SCALAR_12)
                    .fixed_div_ceil(e, &(reserve.config.l_factor as i128), &SCALAR_7);
                liability_base += price.fixed_mul_ceil(e, &effective, &reserve.scalar);
            }
        }
        if liability_base == 0 {
            return None;
        }
        Some(Self {
            value: collateral_base.fixed_div_floor(e, &liability_base, &scalar),
            scalar,
        })
    }

    /// Whether this is below `min`, which has 7 decimals.
    pub fn is_below(&self, e: &Env, min: i128) -> bool {
        self.value < self.scalar.fixed_mul_floor(e, &min, &SCALAR_7)
    }

    /// This health factor with 7 decimals.
    pub fn to_7_decimals(&self, e: &Env) -> i128 {
        self.value.fixed_mul_floor(e, &SCALAR_7, &self.scalar)
    }
}

fn load_price(e: &Env, oracle: &OracleClient, asset: Address) -> i128 {
    match oracle.lastprice(&Asset::Stellar(asset)) {
        Some(PriceData { price, timestamp })
            if price > 0 && timestamp + MAX_PRICE_AGE >= e.ledger().timestamp() =>
        {
            price
        }
        _ => panic_with_error!(e, RouterError::InvalidPrice),
    }
}
