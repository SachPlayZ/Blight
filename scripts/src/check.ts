/**
 * Check that the pool can still serve an action. Run before each evidence session.
 *
 *   node src/check.ts testnet
 *
 * Anyone can trade in the pairs and borrow from the pool, so either can drift. If the pool is stuck,
 * deploy a new one with deploy.ts.
 */
import { Keypair } from "@stellar/stellar-sdk";
import { Chain, parseNetwork } from "./chain.ts";
import { loadDeployment } from "./deployment.ts";

const MAX_UTILIZATION = 0.85;
const MAX_PRICE_GAP = 0.05;

interface Reserve {
  config: { max_util: number };
  data: { b_rate: bigint; b_supply: bigint; d_rate: bigint; d_supply: bigint };
}

const network = parseNetwork(process.argv[2]);
const { tokens, oracle, pool, soroswap, deployer } = loadDeployment(network);
// Read-only, so the account is only named and never signs.
const chain = new Chain(network, Keypair.fromPublicKey(deployer));
let ok = true;

function report(name: string, value: string, passed: boolean): void {
  console.log(`${passed ? "ok  " : "FAIL"} ${name}: ${value}`);
  ok &&= passed;
}

const { status } = await chain.read<{ status: number }>(pool, "get_config");
report("pool status", String(status), status <= 1);

const prices: Record<string, number> = {};
for (const [name, asset] of Object.entries(tokens)) {
  if (name === "BLND") continue;
  const { data } = await chain.read<Reserve>(pool, "get_reserve", { asset });
  const utilization =
    Number(data.d_supply * data.d_rate) / Number(data.b_supply * data.b_rate);
  report(`${name} utilization`, `${(utilization * 100).toFixed(1)}%`, utilization < MAX_UTILIZATION);
  const quote = await chain.read<{ price: bigint }>(oracle, "lastprice", {
    asset: { tag: "Stellar", values: [asset] },
  });
  prices[name] = Number(quote.price);
}

for (const [name, pair] of Object.entries(soroswap.pairs)) {
  const [a, b] = name.split("/") as [keyof typeof tokens, keyof typeof tokens];
  const [reserve0, reserve1] = await chain.read<[bigint, bigint]>(pair, "get_reserves");
  const aIsFirst = (await chain.read<string>(pair, "token_0")) === tokens[a];
  const [reserveA, reserveB] = aIsFirst ? [reserve0, reserve1] : [reserve1, reserve0];
  const gap = (Number(reserveB) / Number(reserveA)) * (prices[b] / prices[a]) - 1;
  report(`${name} price against the oracle`, `${(gap * 100).toFixed(1)}%`, Math.abs(gap) < MAX_PRICE_GAP);
}
process.exitCode = ok ? 0 : 1;
