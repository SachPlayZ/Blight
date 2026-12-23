//! The Router's health factor against an independent calculation, and against Blend itself.

use integration_tests::{Fixture, EURC_PRICE, ONE, USDC_PRICE, WITHDRAW_COLLATERAL};
use soroban_sdk::Address;

const SCALAR_12: i128 = 1_000_000_000_000;
/// Blend rejects a health factor below this.
const BLEND_FLOOR: i128 = 1_0000100;

fn mul_floor(a: i128, b: i128, scalar: i128) -> i128 {
    a * b / scalar
}

fn mul_ceil(a: i128, b: i128, scalar: i128) -> i128 {
    (a * b + scalar - 1) / scalar
}

/// Blend's calculation written from its documentation rather than shared with the Router.
fn reference(f: &Fixture, borrower: &Address, xlm_price: i128) -> i128 {
    let positions = f.pool().get_positions(borrower);
    let (mut collateral, mut debt) = (0, 0);
    for (asset, price) in [
        (&f.xlm, xlm_price),
        (&f.usdc, USDC_PRICE),
        (&f.eurc, EURC_PRICE),
    ] {
        let reserve = f.pool().get_reserve(asset);
        let b_tokens = positions.collateral.get(reserve.config.index).unwrap_or(0);
        let d_tokens = positions.liabilities.get(reserve.config.index).unwrap_or(0);
        let supplied = mul_floor(b_tokens, reserve.data.b_rate, SCALAR_12);
        let weighted = mul_floor(supplied, reserve.config.c_factor.into(), ONE);
        collateral += mul_floor(weighted, price, ONE);
        let owed = mul_ceil(d_tokens, reserve.data.d_rate, SCALAR_12);
        let l_factor = i128::from(reserve.config.l_factor);
        let weighted = (owed * ONE + l_factor - 1) / l_factor;
        debt += mul_ceil(weighted, price, ONE);
    }
    collateral * ONE / debt
}

#[test]
fn router_health_factor_equals_the_reference_port() {
    let f = Fixture::new();
    for (collateral, debt, xlm_price) in [
        (1000 * ONE, 100 * ONE, 0_4000000),
        (1234_5678901, 77_7777777, 0_1234567),
        (999_9999999, 330 * ONE, 0_3999999),
        // So small that rounding a single stroop the wrong way shows.
        (50_021, 1_003, 0_4000000),
        (70_003, 2_011, 0_4000000),
        (90_001, 3_001, 0_4000000),
        (10_005, 1_003, 25_0000000),
    ] {
        f.set_xlm_price(0_4000000);
        let borrower = f.borrower(collateral, debt);
        f.set_xlm_price(xlm_price);
        assert_eq!(
            f.router().health_factor(&borrower),
            Some(reference(&f, &borrower, xlm_price))
        );
    }

    // The same after a swap, with two collateral assets.
    f.set_xlm_price(0_4000000);
    let borrower = f.borrower(1000 * ONE, 100 * ONE);
    let result = f.router().mock_all_auths().swap_collateral(
        &borrower,
        &f.xlm,
        &f.eurc,
        &(400 * ONE),
        &false,
        &f.limits(100 * ONE),
    );
    assert_eq!(
        result.health_factor,
        Some(reference(&f, &borrower, 0_4000000))
    );
}

/// Raise the price one step at a time from where Blend rejects the position. The Router's number
/// must cross Blend's floor on the same step on which Blend starts to accept it.
#[test]
fn router_and_blend_agree_on_where_a_position_becomes_unsafe() {
    let f = Fixture::new();
    let borrower = f.borrower(1000 * ONE, 300 * ONE);
    let safe = f.router().health_factor(&borrower).unwrap();
    let critical = 0_4000000 * BLEND_FLOOR / safe;

    let mut accepted = false;
    for price in critical - 20..critical + 20 {
        f.set_xlm_price(price);
        let health_factor = f.router().health_factor(&borrower).unwrap();
        // The smallest withdrawal makes Blend check the health factor.
        accepted = f.blend_accepts(&borrower, &[(WITHDRAW_COLLATERAL, &f.xlm, 1)]);
        assert_eq!(accepted, health_factor >= BLEND_FLOOR, "price {price}");
        if accepted {
            assert!(price > critical - 20, "never saw Blend reject");
            break;
        }
    }
    assert!(accepted, "never saw Blend accept");
}
