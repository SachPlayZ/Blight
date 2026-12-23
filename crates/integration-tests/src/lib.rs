//! A local Blend pool and Soroswap pairs with the built Blight contracts on top.
//!
//! Build the contracts first: `make test` does both.

use blend_contract_sdk::{
    pool::{self, Request, ReserveConfig},
    testutils::BlendFixture,
};
use soroban_sdk::{
    testutils::{Address as _, BytesN as _, Ledger as _, LedgerInfo},
    token::{StellarAssetClient, TokenClient},
    vec, Address, BytesN, Env, String, Symbol, Vec,
};

pub mod router {
    soroban_sdk::contractimport!(file = "../../target/wasm32v1-none/release/blight_router.wasm");
}
pub mod receiver {
    soroban_sdk::contractimport!(file = "../../target/wasm32v1-none/release/blight_receiver.wasm");
}
pub mod oracle {
    soroban_sdk::contractimport!(file = "../../contracts/fixtures/oracle_mock.wasm");
}
pub mod soroswap_factory {
    soroban_sdk::contractimport!(file = "../../contracts/fixtures/soroswap_factory.wasm");
}
pub mod soroswap_router {
    soroban_sdk::contractimport!(file = "../../contracts/fixtures/soroswap_router.wasm");
}
pub mod soroswap_pair {
    pub const WASM: &[u8] = include_bytes!("../../../contracts/fixtures/soroswap_pair.wasm");
}

pub const ONE: i128 = 1_0000000;
pub const XLM_PRICE: i128 = 0_4000000;
pub const USDC_PRICE: i128 = 1_0000000;
pub const EURC_PRICE: i128 = 1_1000000;

pub const SUPPLY_COLLATERAL: u32 = 2;
pub const WITHDRAW_COLLATERAL: u32 = 3;
pub const BORROW: u32 = 4;

/// The reserve settings of Blend's public TestnetV2 pool, except that the liability factor differs
/// from the collateral factor so that tests notice if the two are mixed up.
fn reserve_config(c_factor: u32, util: u32, r_two: u32, reactivity: u32) -> ReserveConfig {
    ReserveConfig {
        index: 0,
        decimals: 7,
        c_factor,
        l_factor: c_factor - 0_0300000,
        util,
        max_util: 0_9500000,
        r_base: 5000,
        r_one: 0_0300000,
        r_two,
        r_three: 1_0000000,
        reactivity,
        supply_cap: i64::MAX as i128,
        enabled: true,
    }
}

pub struct Fixture {
    pub env: Env,
    pub admin: Address,
    pub xlm: Address,
    pub usdc: Address,
    pub eurc: Address,
    pub pool: Address,
    pub oracle: Address,
    pub soroswap_router: Address,
    pub router: Address,
    pub receiver: Address,
}

impl Fixture {
    /// Deploy everything, then let interest accrue so that every debt rate is above 1.
    pub fn new() -> Self {
        let env = Env::default();
        env.cost_estimate().budget().reset_unlimited();
        env.ledger().set(LedgerInfo {
            timestamp: 1_800_000_000,
            protocol_version: 25,
            sequence_number: 1000,
            network_id: Default::default(),
            base_reserve: 10,
            min_temp_entry_ttl: 2_000_000,
            min_persistent_entry_ttl: 2_000_000,
            max_entry_ttl: 3_000_000,
        });

        let admin = Address::generate(&env);
        let asset = || {
            env.register_stellar_asset_contract_v2(admin.clone())
                .address()
        };
        let (xlm, usdc, eurc, blnd) = (asset(), asset(), asset(), asset());
        for token in [&xlm, &usdc, &eurc] {
            StellarAssetClient::new(&env, token)
                .mock_all_auths()
                .mint(&admin, &(10_000_000 * ONE));
        }

        let oracle = env.register(oracle::WASM, ());
        let oracle_client = oracle::Client::new(&env, &oracle);
        oracle_client.mock_all_auths().set_data(
            &admin,
            &oracle::Asset::Other(Symbol::new(&env, "USD")),
            &vec![
                &env,
                oracle::Asset::Stellar(xlm.clone()),
                oracle::Asset::Stellar(usdc.clone()),
                oracle::Asset::Stellar(eurc.clone()),
            ],
            &7,
            &300,
        );

        let blend = BlendFixture::deploy(&env, &admin, &blnd, &usdc);
        env.cost_estimate().budget().reset_unlimited();
        let pool = blend.pool_factory.mock_all_auths().deploy(
            &admin,
            &String::from_str(&env, "Blight"),
            &BytesN::<32>::random(&env),
            &oracle,
            &0_1000000,
            &8,
            &0,
        );
        let pool_client = pool::Client::new(&env, &pool);
        for (token, config) in [
            (&xlm, reserve_config(0_9000000, 0_5000000, 0_2000000, 50)),
            (&usdc, reserve_config(0_9500000, 0_7000000, 0_1000000, 20)),
            (&eurc, reserve_config(0_9500000, 0_7000000, 0_1000000, 20)),
        ] {
            pool_client
                .mock_all_auths()
                .queue_set_reserve(token, &config);
            pool_client.mock_all_auths().set_reserve(token);
        }
        blend
            .backstop
            .mock_all_auths()
            .deposit(&admin, &pool, &(50_000 * ONE));
        pool_client.mock_all_auths().set_status(&3);
        pool_client.mock_all_auths().update_status();

        let factory = env.register(soroswap_factory::WASM, ());
        let pair_hash = env.deployer().upload_contract_wasm(soroswap_pair::WASM);
        soroswap_factory::Client::new(&env, &factory).initialize(&admin, &pair_hash);
        let soroswap_router = env.register(soroswap_router::WASM, ());
        soroswap_router::Client::new(&env, &soroswap_router).initialize(&factory);

        let receiver_hash = env.deployer().upload_contract_wasm(receiver::WASM);
        let router = env.register(
            router::WASM,
            (pool.clone(), soroswap_router.clone(), receiver_hash),
        );
        let receiver = router::Client::new(&env, &router).receiver();

        let fixture = Self {
            env,
            admin,
            xlm,
            usdc,
            eurc,
            pool,
            oracle,
            soroswap_router,
            router,
            receiver,
        };
        fixture.set_xlm_price(XLM_PRICE);
        fixture.add_liquidity(&fixture.xlm, 800_000 * ONE, &fixture.usdc, 320_000 * ONE);
        fixture.add_liquidity(&fixture.xlm, 500_000 * ONE, &fixture.eurc, 181_818 * ONE);

        let (xlm, usdc, eurc) = (&fixture.xlm, &fixture.usdc, &fixture.eurc);
        fixture.submit(
            &fixture.admin,
            &[
                (SUPPLY_COLLATERAL, xlm, 300_000 * ONE),
                (SUPPLY_COLLATERAL, usdc, 300_000 * ONE),
                (SUPPLY_COLLATERAL, eurc, 300_000 * ONE),
                (BORROW, xlm, 100_000 * ONE),
                (BORROW, usdc, 150_000 * ONE),
                (BORROW, eurc, 150_000 * ONE),
            ],
        );
        fixture.advance(30 * 24 * 60 * 60);
        fixture
    }

    pub fn pool(&self) -> pool::Client<'_> {
        pool::Client::new(&self.env, &self.pool)
    }

    pub fn router(&self) -> router::Client<'_> {
        router::Client::new(&self.env, &self.router)
    }

    pub fn token(&self, address: &Address) -> TokenClient<'_> {
        TokenClient::new(&self.env, address)
    }

    pub fn advance(&self, seconds: u64) {
        self.env.ledger().with_mut(|ledger| {
            ledger.timestamp += seconds;
            ledger.sequence_number += (seconds / 5) as u32;
        });
    }

    pub fn set_xlm_price(&self, price: i128) {
        oracle::Client::new(&self.env, &self.oracle)
            .mock_all_auths()
            .set_price_stable(&vec![&self.env, price, USDC_PRICE, EURC_PRICE]);
    }

    fn add_liquidity(&self, a: &Address, amount_a: i128, b: &Address, amount_b: i128) {
        soroswap_router::Client::new(&self.env, &self.soroswap_router)
            .mock_all_auths()
            .add_liquidity(
                a,
                b,
                &amount_a,
                &amount_b,
                &0,
                &0,
                &self.admin,
                &(self.env.ledger().timestamp() + 60),
            );
    }

    fn requests(&self, requests: &[(u32, &Address, i128)]) -> Vec<Request> {
        let mut result = Vec::new(&self.env);
        for (request_type, address, amount) in requests {
            result.push_back(Request {
                request_type: *request_type,
                address: (*address).clone(),
                amount: *amount,
            });
        }
        result
    }

    pub fn submit(&self, user: &Address, requests: &[(u32, &Address, i128)]) {
        self.pool()
            .mock_all_auths()
            .submit(user, user, user, &self.requests(requests));
    }

    /// Submit to Blend and report whether it accepted the resulting position.
    pub fn blend_accepts(&self, user: &Address, requests: &[(u32, &Address, i128)]) -> bool {
        self.pool()
            .mock_all_auths()
            .try_submit(user, user, user, &self.requests(requests))
            .is_ok()
    }

    /// A user with XLM collateral, USDC debt, and a little XLM in the wallet.
    pub fn borrower(&self, collateral: i128, debt: i128) -> Address {
        let borrower = Address::generate(&self.env);
        StellarAssetClient::new(&self.env, &self.xlm)
            .mock_all_auths()
            .mint(&borrower, &(collateral + ONE));
        self.submit(&borrower, &[(SUPPLY_COLLATERAL, &self.xlm, collateral)]);
        if debt > 0 {
            self.submit(&borrower, &[(BORROW, &self.usdc, debt)]);
        }
        borrower
    }

    /// What Soroswap would return for `amount`.
    pub fn quote(&self, from: &Address, to: &Address, amount: i128) -> i128 {
        soroswap_router::Client::new(&self.env, &self.soroswap_router)
            .router_get_amounts_out(&amount, &vec![&self.env, from.clone(), to.clone()])
            .get_unchecked(1)
    }

    pub fn limits(&self, min_out: i128) -> router::Limits {
        let deadline_ledger = self.env.ledger().sequence() + 60;
        router::Limits {
            min_out,
            min_health_factor: 1_0500000,
            deadline_ledger,
            allowance_expiry: deadline_ledger,
        }
    }

    /// Collateral and debt of `asset`, in underlying units, rounded as Blend rounds them.
    pub fn position(&self, user: &Address, asset: &Address) -> (i128, i128) {
        let reserve = self.pool().get_reserve(asset);
        let positions = self.pool().get_positions(user);
        let index = reserve.config.index;
        let scalar = 1_000_000_000_000;
        let debt = positions.liabilities.get(index).unwrap_or(0) * reserve.data.d_rate;
        (
            positions.collateral.get(index).unwrap_or(0) * reserve.data.b_rate / scalar,
            (debt + scalar - 1) / scalar,
        )
    }
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}
