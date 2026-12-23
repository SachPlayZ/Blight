/**
 * Deploy a full Blend stack with our own tokens, a pool, and Soroswap pairs.
 *
 *   node src/deploy.ts local --with-blight
 *   DEPLOYER_SECRET=S... node src/deploy.ts testnet
 *
 * Nothing is read from an earlier run, so this also rebuilds everything after a testnet reset.
 */
import { randomBytes } from "node:crypto";
import { parseArgs } from "node:util";
import { Asset, Keypair, Operation } from "@stellar/stellar-sdk";
import { Chain, ONE, parseNetwork, sha256 } from "./chain.ts";
import { type Deployment, deploymentExists, saveDeployment } from "./deployment.ts";
import { blendWasm, blightWasm, fixtureWasm } from "./wasm.ts";

/** Soroswap's own testnet deployment. */
const SOROSWAP_TESTNET = {
  factory: "CDP3HMUH6SMS3S7NPGNDJLULCOXXEPSHY4JKUKMBNQMATHDHWXRRJTBY",
  router: "CCJUD55AG6W5HAI5LRVNKAE5WDP5XGZBUDS5WNTIVDU7O264UZZE7BRD",
};

const SUPPLY_COLLATERAL = 2;
const BORROW = 4;

/** XLM is the only asset we cannot issue, so every XLM amount is small. */
const POOL_XLM = 3_000n * ONE;
const XLM_NEEDED = 16_500n;

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    "with-blight": { type: "boolean", default: false },
    force: { type: "boolean", default: false },
  },
});
const network = parseNetwork(positionals[0]);
if (network !== "local" && deploymentExists(network) && !values.force) {
  throw new Error(`deployments/${network}.json exists; pass --force to replace it`);
}

const chain = await openChain();
const me = chain.address;
const wasmHashes: Record<string, string> = {};
console.log(`${network}: deploying as ${me}`);

/** Upload a WASM, keep its hash for the deployment file, and return it for deploying. */
async function upload(name: string, wasm: Uint8Array): Promise<Uint8Array> {
  wasmHashes[name] = await chain.upload(wasm);
  return wasm;
}

async function openChain(): Promise<Chain> {
  if (network === "testnet") {
    const secret = process.env.DEPLOYER_SECRET;
    if (!secret) throw new Error("set DEPLOYER_SECRET");
    const chain = new Chain(network, Keypair.fromSecret(secret));
    const { balance } = await chain.server.getAccountEntry(chain.address);
    if (balance < XLM_NEEDED * ONE) throw new Error(`the deployer needs ${XLM_NEEDED} XLM`);
    return chain;
  }
  // Friendbot gives 10,000 XLM per account, so pool three of them.
  const chain = new Chain(network, Keypair.random());
  await chain.server.fundAddress(chain.address);
  for (let i = 0; i < 2; i++) {
    const helper = chain.as(Keypair.random());
    await helper.server.fundAddress(helper.address);
    await helper.classic(Operation.accountMerge({ destination: chain.address }));
  }
  return chain;
}

// The deployer issues these, so it can pay out any amount without holding a balance.
const tokens = {
  XLM: await chain.assetContract(Asset.native()),
  USDC: await chain.assetContract(new Asset("USDC", me)),
  EURC: await chain.assetContract(new Asset("EURC", me)),
  BLND: await chain.assetContract(new Asset("BLND", me)),
};
console.log("tokens ready");

const PRICES = { XLM: 4_000_000n, USDC: 10_000_000n, EURC: 11_000_000n };
const oracle = await chain.deploy(await upload("oracle_mock", fixtureWasm("oracle_mock")));
await chain.invoke(oracle, "set_data", {
  admin: me,
  base: { tag: "Other", values: ["USD"] },
  assets: [tokens.XLM, tokens.USDC, tokens.EURC].map((id) => ({ tag: "Stellar", values: [id] })),
  decimals: 7,
  resolution: 300,
});
await chain.invoke(oracle, "set_price_stable", {
  prices: [PRICES.XLM, PRICES.USDC, PRICES.EURC],
});
console.log("oracle ready");

const comet = await chain.deploy(await upload("comet", await blendWasm("comet")));
await chain.invoke(comet, "init", {
  controller: me,
  tokens: [tokens.BLND, tokens.USDC],
  weights: [8_000_000n, 2_000_000n],
  balances: [1_000n * ONE, 25n * ONE],
  swap_fee: 30_000n,
});
await chain.invoke(comet, "join_pool", {
  pool_amount_out: 99_900n * ONE,
  max_amounts_in: [1_001_000n * ONE, 25_025n * ONE],
  user: me,
});
console.log("Comet BLND:USDC pool ready");

const emitterWasm = await upload("emitter", await blendWasm("emitter"));
const factoryWasm = await upload("pool_factory", await blendWasm("pool_factory"));
const backstopWasm = await upload("backstop", await blendWasm("backstop"));
await upload("pool", await blendWasm("pool"));

// The factory and backstop each need the other's address, so work out the factory's first.
const emitter = await chain.deploy(emitterWasm);
const factorySalt = randomBytes(32);
const factoryArgs = (backstop: string) => ({
  pool_init_meta: { backstop, blnd_id: tokens.BLND, pool_hash: Buffer.from(wasmHashes.pool, "hex") },
});
const poolFactory = await chain.predictAddress(factoryWasm, factoryArgs(emitter), factorySalt);
const backstop = await chain.deploy(backstopWasm, {
  backstop_token: comet,
  emitter,
  blnd_token: tokens.BLND,
  usdc_token: tokens.USDC,
  pool_factory: poolFactory,
  drop_list: [],
});
const deployedFactory = await chain.deploy(factoryWasm, factoryArgs(backstop), factorySalt);
if (deployedFactory !== poolFactory) throw new Error("the pool factory address was mispredicted");
await chain.invoke(emitter, "initialize", {
  blnd_token: tokens.BLND,
  backstop,
  backstop_token: comet,
});
console.log("Blend ready");

const pool = (await chain.invoke(poolFactory, "deploy", {
  admin: me,
  name: "Blight",
  salt: randomBytes(32),
  oracle,
  backstop_take_rate: 1_000_000,
  max_positions: 8,
  min_collateral: 0n,
})) as string;

// Settings of Blend's public TestnetV2 pool. The XLM cap is ours: it stops anyone from filling the
// pool with free testnet XLM and borrowing it out, which is how the public pool got stuck.
const reserves = [
  { asset: tokens.XLM, factor: 9_000_000, util: 5_000_000, r_two: 2_000_000, reactivity: 50, supply_cap: 2n * POOL_XLM },
  { asset: tokens.USDC, factor: 9_500_000, util: 7_000_000, r_two: 1_000_000, reactivity: 20, supply_cap: 2n ** 63n },
  { asset: tokens.EURC, factor: 9_500_000, util: 7_000_000, r_two: 1_000_000, reactivity: 20, supply_cap: 2n ** 63n },
];
for (const [index, { asset, factor, util, r_two, reactivity, supply_cap }] of reserves.entries()) {
  await chain.invoke(pool, "queue_set_reserve", {
    asset,
    metadata: {
      index,
      decimals: 7,
      c_factor: factor,
      l_factor: factor,
      util,
      max_util: 9_500_000,
      r_base: 5_000,
      r_one: 300_000,
      r_two,
      r_three: 10_000_000,
      reactivity,
      supply_cap,
      enabled: true,
    },
  });
  await chain.invoke(pool, "set_reserve", { asset });
}
await chain.invoke(backstop, "deposit", { from: me, pool_address: pool, amount: 50_000n * ONE });
await chain.invoke(pool, "set_status", { pool_status: 3 });
const status = await chain.invoke(pool, "update_status");
if (status !== 1) throw new Error(`the pool is not active: status ${status}`);

// Borrow a little of everything, so that interest accrues and every debt rate rises above 1 before
// anyone signs a rounding buffer.
const request = (request_type: number, address: string, amount: bigint) => ({
  request_type,
  address,
  amount: amount,
});
await chain.invoke(pool, "submit", {
  from: me,
  spender: me,
  to: me,
  requests: [
    request(SUPPLY_COLLATERAL, tokens.XLM, POOL_XLM),
    request(SUPPLY_COLLATERAL, tokens.USDC, 100_000n * ONE),
    request(SUPPLY_COLLATERAL, tokens.EURC, 100_000n * ONE),
    request(BORROW, tokens.XLM, POOL_XLM / 10n),
    request(BORROW, tokens.USDC, 30_000n * ONE),
    request(BORROW, tokens.EURC, 30_000n * ONE),
  ],
});
console.log("pool active and seeded");

const soroswap = network === "testnet" ? SOROSWAP_TESTNET : await deploySoroswap();
async function deploySoroswap() {
  await upload("soroswap_pair", fixtureWasm("soroswap_pair"));
  const factory = await chain.deploy(await upload("soroswap_factory", fixtureWasm("soroswap_factory")));
  await chain.invoke(factory, "initialize", {
    setter: me,
    pair_wasm_hash: Buffer.from(wasmHashes.soroswap_pair, "hex"),
  });
  const router = await chain.deploy(await upload("soroswap_router", fixtureWasm("soroswap_router")));
  await chain.invoke(router, "initialize", { factory });
  return { factory, router };
}

const pairs: Record<string, string> = {};
for (const [a, amountA, b] of [
  ["XLM", 8_000n, "USDC"],
  ["XLM", 5_000n, "EURC"],
  ["USDC", 55_000n, "EURC"],
] as const) {
  // Start each pair at the oracle's price.
  const amount = amountA * ONE;
  await chain.invoke(soroswap.router, "add_liquidity", {
    token_a: tokens[a],
    token_b: tokens[b],
    amount_a_desired: amount,
    amount_b_desired: (amount * PRICES[a]) / PRICES[b],
    amount_a_min: 0n,
    amount_b_min: 0n,
    to: me,
    deadline: BigInt(Math.floor(Date.now() / 1000) + 600),
  });
  pairs[`${a}/${b}`] = await chain.read(soroswap.factory, "get_pair", {
    token_a: tokens[a],
    token_b: tokens[b],
  });
}
console.log("Soroswap pairs ready");

const deployment: Deployment = {
  network,
  deployer: me,
  tokens,
  oracle,
  comet,
  emitter,
  backstop,
  poolFactory,
  pool,
  soroswap: { ...soroswap, pairs },
  wasm: wasmHashes,
};
if (values["with-blight"]) {
  const receiverHash = sha256(await upload("blight_receiver", blightWasm("receiver")));
  const router = await chain.deploy(await upload("blight_router", blightWasm("router")), {
    pool,
    soroswap_router: soroswap.router,
    receiver_wasm_hash: Buffer.from(receiverHash, "hex"),
  });
  deployment.blight = { router, receiver: await chain.read(router, "receiver") };
  console.log("Router and Receiver ready");
}
saveDeployment(deployment);
console.log(`wrote deployments/${network}.json`);
