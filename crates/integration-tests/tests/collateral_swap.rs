//! The collateral swap end to end, through real Blend and Soroswap WASM.

use blend_contract_sdk::pool::{FlashLoan, Request};
use integration_tests::{router, Fixture, ONE, SUPPLY_COLLATERAL, WITHDRAW_COLLATERAL};
use soroban_sdk::{
    testutils::{Events as _, MockAuth, MockAuthInvoke},
    vec, Address, IntoVal,
};

const REPAY: u32 = 5;
const SCALAR_12: i128 = 1_000_000_000_000;

fn rounding_buffer(f: &Fixture, asset: &Address) -> i128 {
    let d_rate = f.pool().get_reserve(asset).data.d_rate;
    (d_rate + SCALAR_12 - 1) / SCALAR_12 + 1
}

/// The borrower signs one call. The mocked signature covers exactly the documented call tree, so
/// this fails if the contracts ask for anything more.
#[test]
fn collateral_swap_succeeds() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    let amount = 400 * ONE;
    let quote = f.quote(&f.xlm, &f.eurc, amount);
    let limits = f.limits(quote * 99 / 100);
    let buffer = rounding_buffer(&f, &f.xlm);
    let (xlm_before, _) = f.position(&borrower, &f.xlm);
    let (_, debt_before) = f.position(&borrower, &f.usdc);

    let approve = |asset, amount: i128| MockAuthInvoke {
        contract: asset,
        fn_name: "approve",
        args: (&borrower, &f.pool, amount, limits.allowance_expiry).into_val(&f.env),
        sub_invokes: &[],
    };
    let flash_loan = FlashLoan {
        contract: f.receiver.clone(),
        asset: f.xlm.clone(),
        amount,
    };
    let request = |request_type, address: &Address, amount| Request {
        request_type,
        address: address.clone(),
        amount,
    };
    let requests = vec![
        &f.env,
        request(SUPPLY_COLLATERAL, &f.eurc, limits.min_out),
        request(REPAY, &f.xlm, amount + buffer),
        request(WITHDRAW_COLLATERAL, &f.xlm, amount),
    ];
    let result = f
        .router()
        .mock_auths(&[MockAuth {
            address: &borrower,
            invoke: &MockAuthInvoke {
                contract: &f.router,
                fn_name: "swap_collateral",
                args: (&borrower, &f.xlm, &f.eurc, amount, false, limits.clone()).into_val(&f.env),
                sub_invokes: &[
                    approve(&f.eurc, limits.min_out),
                    approve(&f.xlm, buffer),
                    MockAuthInvoke {
                        contract: &f.pool,
                        fn_name: "flash_loan",
                        args: (&borrower, flash_loan, requests).into_val(&f.env),
                        sub_invokes: &[],
                    },
                ],
            },
        }])
        .swap_collateral(&borrower, &f.xlm, &f.eurc, &amount, &false, &limits);
    let events = f.env.events().all().filter_by_contract(&f.router);
    assert_eq!(events.events().len(), 1);

    assert_eq!((result.amount_in, result.amount_out), (amount, quote));
    assert_eq!(result.health_factor, f.router().health_factor(&borrower));
    // The position holds EURC in place of XLM, and the USDC debt is untouched.
    let (xlm_after, _) = f.position(&borrower, &f.xlm);
    let (eurc_after, _) = f.position(&borrower, &f.eurc);
    assert!((xlm_before - amount - xlm_after).abs() <= 2);
    assert!((limits.min_out - eurc_after).abs() <= 2);
    assert_eq!(f.position(&borrower, &f.usdc).1, debt_before);
    // Output above the minimum stays in the wallet.
    assert_eq!(f.token(&f.eurc).balance(&borrower), quote - limits.min_out);
}

#[test]
fn collateral_swap_leaves_zero_flash_debt_with_d_rate_above_one() {
    let f = Fixture::new();
    assert!(f.pool().get_reserve(&f.xlm).data.d_rate > SCALAR_12);
    // Odd amounts, so that the loan does not divide evenly into debt tokens.
    for amount in [ONE, 33_3333333, 77_7777777, 123_4567891] {
        let borrower = f.borrower(1000 * ONE, 100 * ONE);
        let limits = f.limits(f.quote(&f.xlm, &f.eurc, amount));
        let wallet_before = f.token(&f.xlm).balance(&borrower);
        f.router()
            .mock_all_auths()
            .swap_collateral(&borrower, &f.xlm, &f.eurc, &amount, &false, &limits);

        let index = f.pool().get_reserve(&f.xlm).config.index;
        let positions = f.pool().get_positions(&borrower);
        assert_eq!(positions.liabilities.get(index), None);
        let paid = wallet_before - f.token(&f.xlm).balance(&borrower);
        assert!((0..=rounding_buffer(&f, &f.xlm)).contains(&paid));
    }
}

#[test]
fn router_and_receiver_hold_nothing_after_a_swap() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    let limits = f.limits(100 * ONE);
    f.router().mock_all_auths().swap_collateral(
        &borrower,
        &f.xlm,
        &f.eurc,
        &(400 * ONE),
        &false,
        &limits,
    );
    for asset in [&f.xlm, &f.usdc, &f.eurc] {
        assert_eq!(f.token(asset).balance(&f.router), 0);
        assert_eq!(f.token(asset).balance(&f.receiver), 0);
    }
}

#[test]
fn swapping_all_leaves_none_of_the_old_collateral() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    let (amount, _) = f.position(&borrower, &f.xlm);
    let limits = f.limits(f.quote(&f.xlm, &f.eurc, amount));
    // Interest accrues between the quote and the transaction.
    f.advance(120);
    f.router()
        .mock_all_auths()
        .swap_collateral(&borrower, &f.xlm, &f.eurc, &amount, &true, &limits);

    let index = f.pool().get_reserve(&f.xlm).config.index;
    let positions = f.pool().get_positions(&borrower);
    assert_eq!(positions.collateral.get(index), None);
    assert_eq!(positions.liabilities.get(index), None);
}

#[test]
fn swapping_without_debt_reports_no_health_factor() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 0);
    let limits = f.limits(100 * ONE);
    let result = f.router().mock_all_auths().swap_collateral(
        &borrower,
        &f.xlm,
        &f.eurc,
        &(400 * ONE),
        &false,
        &limits,
    );
    assert_eq!(result.health_factor, None);
}

#[test]
fn collateral_can_be_swapped_to_the_debt_asset() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    let limits: router::Limits = f.limits(150 * ONE);
    f.router().mock_all_auths().swap_collateral(
        &borrower,
        &f.xlm,
        &f.usdc,
        &(400 * ONE),
        &false,
        &limits,
    );
    let (collateral, debt) = f.position(&borrower, &f.usdc);
    assert!((collateral - 150 * ONE).abs() <= 2 && (debt - 100 * ONE).abs() <= 2);
}
