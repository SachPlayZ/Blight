//! Every swap here must fail, with Blight's own error, and leave the position unchanged.

use blight_types::{OperationRecord, ReceiverClient};
use integration_tests::{receiver, router, Fixture, ONE};
use soroban_sdk::{
    contract, contractimpl, testutils::Address as _, token::StellarAssetClient, Address, Env,
    InvokeError,
};

const NO_OPERATION_RECORD: u32 = 2101;
const OPERATION_MISMATCH: u32 = 2102;
const LOAN_NOT_RECEIVED: u32 = 2103;
const INSUFFICIENT_OUTPUT: u32 = 2104;

/// Run a swap of 400 XLM to EURC that must fail, and return its error.
fn rejected_swap(f: &Fixture, limits: &router::Limits) -> Result<router::RouterError, InvokeError> {
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    rejected(f, &borrower, &f.eurc, 400 * ONE, limits)
}

fn rejected(
    f: &Fixture,
    borrower: &Address,
    to: &Address,
    amount: i128,
    limits: &router::Limits,
) -> Result<router::RouterError, InvokeError> {
    let before = f.pool().get_positions(borrower);
    let error = f
        .router()
        .mock_all_auths()
        .try_swap_collateral(borrower, &f.xlm, to, &amount, &false, limits)
        .unwrap_err();
    assert_eq!(f.pool().get_positions(borrower), before);
    error
}

/// The Receiver's error reaches the caller through Blend and the Router.
#[test]
fn swap_below_the_minimum_output_rejected() {
    let f = Fixture::new();
    let limits = f.limits(f.quote(&f.xlm, &f.eurc, 400 * ONE) + 1);
    assert_eq!(
        rejected_swap(&f, &limits),
        Err(InvokeError::Contract(INSUFFICIENT_OUTPUT))
    );
}

#[test]
fn final_health_factor_below_the_minimum_rejected() {
    let f = Fixture::new();
    let mut limits = f.limits(100 * ONE);
    limits.min_health_factor = 10 * ONE;
    assert_eq!(
        rejected_swap(&f, &limits),
        Ok(router::RouterError::HealthFactorBelowMinimum)
    );
}

#[test]
fn minimum_health_factor_below_blends_floor_rejected() {
    let f = Fixture::new();
    for min_health_factor in [0, 1_0000099] {
        let mut limits = f.limits(100 * ONE);
        limits.min_health_factor = min_health_factor;
        assert_eq!(
            rejected_swap(&f, &limits),
            Ok(router::RouterError::MinHealthFactorTooLow)
        );
    }
}

#[test]
fn call_after_the_deadline_or_with_a_longer_allowance_rejected() {
    let f = Fixture::new();
    let mut limits = f.limits(100 * ONE);
    limits.allowance_expiry += 1;
    assert_eq!(
        rejected_swap(&f, &limits),
        Ok(router::RouterError::AllowanceOutlivesDeadline)
    );

    let limits = f.limits(100 * ONE);
    f.advance(5 * 61);
    assert_eq!(
        rejected_swap(&f, &limits),
        Ok(router::RouterError::DeadlinePassed)
    );
}

#[test]
fn zero_amount_rejected() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    for (amount, min_out) in [(0, ONE), (-1, ONE), (ONE, 0)] {
        assert_eq!(
            rejected(&f, &borrower, &f.eurc, amount, &f.limits(min_out)),
            Ok(router::RouterError::InvalidAmount)
        );
    }
}

#[test]
fn swapping_an_asset_for_itself_rejected() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    assert_eq!(
        rejected(&f, &borrower, &f.xlm, ONE, &f.limits(ONE)),
        Ok(router::RouterError::SameAsset)
    );
}

#[test]
fn action_on_another_users_position_rejected() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    let limits = f.limits(100 * ONE);
    // No signature from the borrower.
    f.env.set_auths(&[]);
    assert_eq!(
        f.router()
            .try_swap_collateral(&borrower, &f.xlm, &f.eurc, &(400 * ONE), &false, &limits)
            .unwrap_err(),
        Err(InvokeError::Abort)
    );
}

/// Even with every signature mocked, a direct call has no operation record to match.
#[test]
fn exec_op_called_directly_by_a_user_rejected() {
    let f = Fixture::new();
    let user = Address::generate(&f.env);
    StellarAssetClient::new(&f.env, &f.xlm)
        .mock_all_auths()
        .mint(&f.receiver, &ONE);
    assert_eq!(
        ReceiverClient::new(&f.env, &f.receiver)
            .mock_all_auths()
            .try_exec_op(&user, &f.xlm, &ONE, &0)
            .unwrap_err(),
        Ok(soroban_sdk::Error::from_contract_error(NO_OPERATION_RECORD))
    );
}

#[test]
fn operation_record_written_by_an_address_other_than_the_router_rejected() {
    let f = Fixture::new();
    f.env.set_auths(&[]);
    assert!(ReceiverClient::new(&f.env, &f.receiver)
        .try_begin(&record(&f, &f.admin))
        .is_err());
    // The same call from a contract that is not the Router.
    let other = f.env.register(Caller, ());
    assert!(CallerClient::new(&f.env, &other)
        .try_begin(&f.receiver, &record(&f, &f.admin))
        .is_err());
}

/// Stands in for the Router, the pool, or an attacker, to reach guards that the real contracts
/// never trip.
#[contract]
struct Caller;

#[contractimpl]
impl Caller {
    pub fn begin(e: Env, receiver: Address, operation: OperationRecord) {
        ReceiverClient::new(&e, &receiver).begin(&operation);
    }

    pub fn exec_op(e: Env, receiver: Address, caller: Address, token: Address, amount: i128) {
        ReceiverClient::new(&e, &receiver).exec_op(&caller, &token, &amount, &0);
    }
}

fn record(f: &Fixture, borrower: &Address) -> OperationRecord {
    OperationRecord {
        borrower: borrower.clone(),
        asset_in: f.xlm.clone(),
        amount_in: ONE,
        asset_out: f.eurc.clone(),
        min_out: 1,
        swap_deadline: f.env.ledger().timestamp() + 60,
    }
}

struct Standalone<'a> {
    receiver: Address,
    router: CallerClient<'a>,
    pool: CallerClient<'a>,
    other: CallerClient<'a>,
}

/// A Receiver whose Router and pool are test contracts.
fn standalone(f: &Fixture) -> Standalone<'_> {
    let caller = || CallerClient::new(&f.env, &f.env.register(Caller, ()));
    let (router, pool) = (caller(), caller());
    let receiver = f.env.register(
        receiver::WASM,
        (&router.address, &pool.address, &f.soroswap_router),
    );
    // Only real contract callers count from here on.
    f.env.set_auths(&[]);
    Standalone {
        receiver,
        router,
        pool,
        other: caller(),
    }
}

fn fund(f: &Fixture, receiver: &Address) {
    StellarAssetClient::new(&f.env, &f.xlm)
        .mock_all_auths()
        .mint(receiver, &ONE);
    f.env.set_auths(&[]);
}

fn code(error: u32) -> Result<soroban_sdk::Error, InvokeError> {
    Ok(soroban_sdk::Error::from_contract_error(error))
}

#[test]
fn exec_op_called_by_a_contract_other_than_the_pool_rejected() {
    let f = Fixture::new();
    let s = standalone(&f);
    s.router.begin(&s.receiver, &record(&f, &f.admin));
    fund(&f, &s.receiver);

    // A valid record and a delivered loan are not enough.
    let error = s
        .other
        .try_exec_op(&s.receiver, &f.admin, &f.xlm, &ONE)
        .unwrap_err();
    assert_ne!(error, code(NO_OPERATION_RECORD));
    // The same call from the pool succeeds, so the caller was the only problem.
    s.pool.exec_op(&s.receiver, &f.admin, &f.xlm, &ONE);
}

#[test]
fn exec_op_not_matching_the_operation_record_rejected() {
    let f = Fixture::new();
    let s = standalone(&f);
    s.router.begin(&s.receiver, &record(&f, &f.admin));
    fund(&f, &s.receiver);

    let other = Address::generate(&f.env);
    for (borrower, asset, amount) in [
        (&other, &f.xlm, ONE),
        (&f.admin, &f.usdc, ONE),
        (&f.admin, &f.xlm, ONE - 1),
    ] {
        assert_eq!(
            s.pool
                .try_exec_op(&s.receiver, borrower, asset, &amount)
                .unwrap_err(),
            code(OPERATION_MISMATCH)
        );
    }
}

#[test]
fn exec_op_without_the_loan_or_twice_rejected() {
    let f = Fixture::new();
    let s = standalone(&f);
    // A balance from before the action does not count as the loan.
    fund(&f, &s.receiver);
    s.router.begin(&s.receiver, &record(&f, &f.admin));
    let exec_op = || s.pool.try_exec_op(&s.receiver, &f.admin, &f.xlm, &ONE);
    assert_eq!(exec_op().unwrap_err(), code(LOAN_NOT_RECEIVED));

    fund(&f, &s.receiver);
    exec_op().unwrap().unwrap();
    // The record is cleared on use.
    fund(&f, &s.receiver);
    assert_eq!(exec_op().unwrap_err(), code(NO_OPERATION_RECORD));
}
