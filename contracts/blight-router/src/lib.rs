#![no_std]
//! The contract a borrower calls to change a Blend position in one transaction.
//!
//! Each action flash-borrows the asset being sold as debt on the borrower's own position, lets the
//! Receiver swap it, and settles the position with the output. There is no admin key, no upgrade
//! path, no fee, and no balance held between transactions.

mod health_factor;

use blend_contract_sdk::pool::{self, FlashLoan, Request};
use blight_types::{OperationRecord, ReceiverClient};
use health_factor::HealthFactor;
use soroban_fixed_point_math::SorobanFixedPoint;
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token::TokenClient, vec,
    Address, BytesN, Env, Vec,
};

/// Numbered from 2001 so a code identifies the contract that raised it. See `ReceiverError`.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum RouterError {
    /// The amount or the minimum output is zero or negative.
    InvalidAmount = 2001,
    /// The asset sold and the asset bought are the same.
    SameAsset = 2002,
    /// The minimum health factor is below Blend's own floor.
    MinHealthFactorTooLow = 2003,
    /// The deadline ledger has passed.
    DeadlinePassed = 2004,
    /// The allowance expiry is later than the deadline ledger.
    AllowanceOutlivesDeadline = 2005,
    /// The final health factor is below the borrower's minimum.
    HealthFactorBelowMinimum = 2006,
    /// The pool's oracle has no price, or one Blend would reject.
    InvalidPrice = 2007,
}

/// The borrower's safety limits for one action.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Limits {
    /// The least the swap may return.
    pub min_out: i128,
    /// The lowest final health factor accepted, with 7 decimals.
    pub min_health_factor: i128,
    /// The last ledger in which the action may run.
    pub deadline_ledger: u32,
    /// The last ledger in which the pool may use the allowances. At most `deadline_ledger`.
    pub allowance_expiry: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionResult {
    pub amount_in: i128,
    pub amount_out: i128,
    /// The final health factor with 7 decimals, or `None` if the position has no debt.
    pub health_factor: Option<i128>,
}

#[contractevent]
pub struct CollateralSwap {
    #[topic]
    pub borrower: Address,
    #[topic]
    pub from: Address,
    #[topic]
    pub to: Address,
    pub amount_in: i128,
    pub amount_out: i128,
    pub health_factor: Option<i128>,
}

#[contracttype]
#[derive(Clone)]
struct Config {
    pool: Address,
    receiver: Address,
}

#[contracttype]
enum DataKey {
    Config,
}

/// Blend rejects a health factor below this, with 7 decimals.
const BLEND_MIN_HEALTH_FACTOR: i128 = 1_0000100;
const SCALAR_12: i128 = 1_000_000_000_000;
/// Blend caps a withdrawal at the balance, so this withdraws everything. It is far above any real
/// balance and small enough for Blend's fixed-point math.
const WITHDRAW_ALL: i128 = i64::MAX as i128;
const SECONDS_PER_LEDGER: u64 = 5;
const LEDGERS_PER_DAY: u32 = 17280;

const REQUEST_SUPPLY_COLLATERAL: u32 = 2;
const REQUEST_WITHDRAW_COLLATERAL: u32 = 3;
const REQUEST_REPAY: u32 = 5;

#[contract]
pub struct BlightRouter;

#[contractimpl]
impl BlightRouter {
    /// Fix the pool and deploy the Receiver that serves only this Router and pool.
    pub fn __constructor(
        e: Env,
        pool: Address,
        soroswap_router: Address,
        receiver_wasm_hash: BytesN<32>,
    ) {
        let receiver = e
            .deployer()
            .with_current_contract(BytesN::from_array(&e, &[0; 32]))
            .deploy_v2(
                receiver_wasm_hash,
                (e.current_contract_address(), pool.clone(), soroswap_router),
            );
        e.storage()
            .instance()
            .set(&DataKey::Config, &Config { pool, receiver });
    }

    pub fn pool(e: Env) -> Address {
        config(&e).pool
    }

    pub fn receiver(e: Env) -> Address {
        config(&e).receiver
    }

    /// The borrower's current health factor with 7 decimals, or `None` without debt.
    pub fn health_factor(e: Env, borrower: Address) -> Option<i128> {
        let pool = pool::Client::new(&e, &config(&e).pool);
        HealthFactor::load(&e, &pool, &borrower).map(|hf| hf.to_7_decimals(&e))
    }

    /// Replace `amount` of the collateral `from` with at least `limits.min_out` of `to`.
    ///
    /// With `all`, every remaining unit of `from` is withdrawn. Pass the full collateral balance
    /// as `amount`: interest accrued since then goes to the borrower's wallet.
    ///
    /// The position gains exactly `limits.min_out` of `to`. Any output above it stays in the
    /// borrower's wallet. The borrower's wallet pays the rounding buffer, a few stroops of `from`.
    pub fn swap_collateral(
        e: Env,
        borrower: Address,
        from: Address,
        to: Address,
        amount: i128,
        all: bool,
        limits: Limits,
    ) -> Result<ActionResult, RouterError> {
        borrower.require_auth();
        check(&e, &from, &to, amount, &limits)?;

        let config = config(&e);
        let pool = pool::Client::new(&e, &config.pool);
        let buffer = rounding_buffer(&e, &pool, &from);
        // The flash debt is repaid before the withdrawal because Blend checks the pool's
        // utilization on each withdrawal.
        let requests = vec![
            &e,
            Request {
                request_type: REQUEST_SUPPLY_COLLATERAL,
                address: to.clone(),
                amount: limits.min_out,
            },
            Request {
                request_type: REQUEST_REPAY,
                address: from.clone(),
                amount: amount + buffer,
            },
            Request {
                request_type: REQUEST_WITHDRAW_COLLATERAL,
                address: from.clone(),
                amount: if all { WITHDRAW_ALL } else { amount },
            },
        ];
        let allowances = [(&to, limits.min_out), (&from, buffer)];
        for (asset, allowance) in allowances {
            TokenClient::new(&e, asset).approve(
                &borrower,
                &config.pool,
                &allowance,
                &limits.allowance_expiry,
            );
        }

        let result = run(
            &e, &config, &pool, &borrower, &from, &to, amount, requests, &limits,
        )?;
        CollateralSwap {
            borrower,
            from,
            to,
            amount_in: result.amount_in,
            amount_out: result.amount_out,
            health_factor: result.health_factor,
        }
        .publish(&e);
        Ok(result)
    }
}

fn config(e: &Env) -> Config {
    e.storage().instance().get(&DataKey::Config).unwrap()
}

fn check(
    e: &Env,
    sold: &Address,
    bought: &Address,
    amount: i128,
    limits: &Limits,
) -> Result<(), RouterError> {
    if amount <= 0 || limits.min_out <= 0 {
        return Err(RouterError::InvalidAmount);
    }
    if sold == bought {
        return Err(RouterError::SameAsset);
    }
    if limits.min_health_factor < BLEND_MIN_HEALTH_FACTOR {
        return Err(RouterError::MinHealthFactorTooLow);
    }
    if limits.deadline_ledger < e.ledger().sequence() {
        return Err(RouterError::DeadlinePassed);
    }
    if limits.allowance_expiry > limits.deadline_ledger {
        return Err(RouterError::AllowanceOutlivesDeadline);
    }
    Ok(())
}

/// The extra amount that always clears a flash debt: Blend rounds minted debt tokens up and burned
/// ones down, so repaying exactly the loan can leave one behind. Blend refunds what is not needed.
///
/// The borrower signs this value as part of the nested Blend call, so it must not change from one
/// ledger to the next. It only moves when the debt rate passes a whole number.
fn rounding_buffer(e: &Env, pool: &pool::Client, asset: &Address) -> i128 {
    let d_rate = pool.get_reserve(asset).data.d_rate;
    d_rate.fixed_mul_ceil(e, &1, &SCALAR_12) + 1
}

/// Flash-borrow `amount` of `sold`, swap it to `bought`, apply `requests`, and check the result.
fn run(
    e: &Env,
    config: &Config,
    pool: &pool::Client,
    borrower: &Address,
    sold: &Address,
    bought: &Address,
    amount: i128,
    requests: Vec<Request>,
    limits: &Limits,
) -> Result<ActionResult, RouterError> {
    e.storage()
        .instance()
        .extend_ttl(30 * LEDGERS_PER_DAY, 31 * LEDGERS_PER_DAY);

    let receiver = ReceiverClient::new(e, &config.receiver);
    let ledgers_left = u64::from(limits.deadline_ledger - e.ledger().sequence());
    receiver.begin(&OperationRecord {
        borrower: borrower.clone(),
        asset_in: sold.clone(),
        amount_in: amount,
        asset_out: bought.clone(),
        min_out: limits.min_out,
        // Soroswap needs a time strictly after this ledger's.
        swap_deadline: e.ledger().timestamp() + (ledgers_left + 1) * SECONDS_PER_LEDGER,
    });
    pool.flash_loan(
        borrower,
        &FlashLoan {
            asset: sold.clone(),
            amount,
            contract: config.receiver.clone(),
        },
        &requests,
    );
    let amount_out = receiver.finish();

    let health_factor = HealthFactor::load(e, pool, borrower);
    if let Some(health_factor) = &health_factor {
        if health_factor.is_below(e, limits.min_health_factor) {
            return Err(RouterError::HealthFactorBelowMinimum);
        }
    }
    Ok(ActionResult {
        amount_in: amount,
        amount_out,
        health_factor: health_factor.map(|hf| hf.to_7_decimals(e)),
    })
}
