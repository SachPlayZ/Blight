#![no_std]
//! The flash-loan receiver. Blend sends the loan here and calls `exec_op`, which swaps the whole
//! loan through Soroswap and sends the whole output to the borrower.
//!
//! It is separate from the Router because Soroban does not allow a contract to be re-entered. The
//! Router deploys it, and its addresses can never change.

use blight_types::{OperationRecord, Receiver};
use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contract, contractclient, contracterror, contractimpl, contracttype, panic_with_error,
    symbol_short,
    token::TokenClient,
    vec, Address, Env, IntoVal, Vec,
};

/// Numbered from 2101 so a code identifies the contract that raised it: every contract in the call
/// shares one number space in a failed transaction.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum ReceiverError {
    /// `exec_op` ran without an operation record written by the Router in this transaction.
    NoOperationRecord = 2101,
    /// The borrower, asset or amount differs from the operation record.
    OperationMismatch = 2102,
    /// The flash loan did not arrive.
    LoanNotReceived = 2103,
    /// The swap returned less than the borrower's minimum output.
    InsufficientOutput = 2104,
}

#[contracttype]
#[derive(Clone)]
struct Config {
    router: Address,
    pool: Address,
    soroswap_router: Address,
}

#[contracttype]
#[derive(Clone)]
struct Pending {
    operation: OperationRecord,
    /// This contract's balance of the flash-borrowed asset before the loan.
    prior_balance: i128,
}

#[contracttype]
enum DataKey {
    Config,
    Pending,
    Output,
}

#[contractclient(name = "SoroswapRouterClient")]
#[allow(dead_code)]
trait SoroswapRouter {
    fn router_pair_for(e: Env, token_a: Address, token_b: Address) -> Address;
    fn swap_exact_tokens_for_tokens(
        e: Env,
        amount_in: i128,
        amount_out_min: i128,
        path: Vec<Address>,
        to: Address,
        deadline: u64,
    ) -> Vec<i128>;
}

const LEDGERS_PER_DAY: u32 = 17280;

#[contract]
pub struct BlightReceiver;

#[contractimpl]
impl BlightReceiver {
    pub fn __constructor(e: Env, router: Address, pool: Address, soroswap_router: Address) {
        e.storage().instance().set(
            &DataKey::Config,
            &Config {
                router,
                pool,
                soroswap_router,
            },
        );
    }
}

#[contractimpl]
impl Receiver for BlightReceiver {
    fn begin(e: Env, operation: OperationRecord) {
        config(&e).router.require_auth();
        e.storage()
            .instance()
            .extend_ttl(30 * LEDGERS_PER_DAY, 31 * LEDGERS_PER_DAY);

        let prior_balance =
            TokenClient::new(&e, &operation.asset_in).balance(&e.current_contract_address());
        e.storage().temporary().set(
            &DataKey::Pending,
            &Pending {
                operation,
                prior_balance,
            },
        );
    }

    fn finish(e: Env) -> i128 {
        config(&e).router.require_auth();
        let output = e
            .storage()
            .temporary()
            .get(&DataKey::Output)
            .unwrap_or_else(|| panic_with_error!(&e, ReceiverError::NoOperationRecord));
        e.storage().temporary().remove(&DataKey::Output);
        output
    }

    fn exec_op(e: Env, caller: Address, token: Address, amount: i128, _fee: i128) {
        // The record comes first so that a direct call fails with a Blight error rather than a
        // host authorization error.
        let Pending {
            operation,
            prior_balance,
        } = e
            .storage()
            .temporary()
            .get(&DataKey::Pending)
            .unwrap_or_else(|| panic_with_error!(&e, ReceiverError::NoOperationRecord));
        let config = config(&e);
        config.pool.require_auth();

        if caller != operation.borrower
            || token != operation.asset_in
            || amount != operation.amount_in
        {
            panic_with_error!(&e, ReceiverError::OperationMismatch);
        }
        let this = e.current_contract_address();
        if TokenClient::new(&e, &token).balance(&this) - prior_balance < amount {
            panic_with_error!(&e, ReceiverError::LoanNotReceived);
        }
        e.storage().temporary().remove(&DataKey::Pending);

        let asset_out = TokenClient::new(&e, &operation.asset_out);
        let output_before = asset_out.balance(&this);
        swap(&e, &config.soroswap_router, &operation);
        let output = asset_out.balance(&this) - output_before;
        if output < operation.min_out {
            panic_with_error!(&e, ReceiverError::InsufficientOutput);
        }

        asset_out.transfer(&this, &operation.borrower, &output);
        e.storage().temporary().set(&DataKey::Output, &output);
    }
}

fn config(e: &Env) -> Config {
    e.storage().instance().get(&DataKey::Config).unwrap()
}

fn swap(e: &Env, soroswap_router: &Address, operation: &OperationRecord) {
    let this = e.current_contract_address();
    let soroswap = SoroswapRouterClient::new(e, soroswap_router);
    let pair = soroswap.router_pair_for(&operation.asset_in, &operation.asset_out);

    // Soroswap pulls the input from this contract, so allow exactly that one transfer.
    e.authorize_as_current_contract(vec![
        e,
        InvokerContractAuthEntry::Contract(SubContractInvocation {
            context: ContractContext {
                contract: operation.asset_in.clone(),
                fn_name: symbol_short!("transfer"),
                args: (this.clone(), pair, operation.amount_in).into_val(e),
            },
            sub_invocations: vec![e],
        }),
    ]);
    // Soroswap's own minimum is 0 so that a bad fill fails with InsufficientOutput in `exec_op`.
    soroswap.swap_exact_tokens_for_tokens(
        &operation.amount_in,
        &0,
        &vec![e, operation.asset_in.clone(), operation.asset_out.clone()],
        &this,
        &operation.swap_deadline,
    );
}
