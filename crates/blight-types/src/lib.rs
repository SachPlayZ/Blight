#![no_std]
//! Shared by the Router and the Receiver. Kept out of both contract crates because depending on a
//! contract crate would export its functions from the dependent contract's WASM.

use soroban_sdk::{contractclient, contracttype, Address, Env};

/// The action in progress, written by the Router and matched by the Receiver before it handles a
/// flash loan.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OperationRecord {
    pub borrower: Address,
    /// The flash-borrowed asset, sold by the Receiver.
    pub asset_in: Address,
    pub amount_in: i128,
    /// The asset the Receiver buys and sends to the borrower.
    pub asset_out: Address,
    pub min_out: i128,
    /// Unix time passed to Soroswap as its deadline.
    pub swap_deadline: u64,
}

#[contractclient(name = "ReceiverClient")]
pub trait Receiver {
    /// Store the operation record. Router only.
    fn begin(e: Env, operation: OperationRecord);

    /// Return the output of the swap and clear it. Router only.
    fn finish(e: Env) -> i128;

    /// Blend's flash-loan callback. Configured pool only.
    fn exec_op(e: Env, caller: Address, token: Address, amount: i128, fee: i128);
}
