/**
 * Run the collateral swap end to end on the local network, measure it, and write
 * docs/resource-use.md.
 *
 *   node src/deploy.ts local --with-blight && node src/e2e.ts
 */
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { Asset, Keypair, Operation, rpc, scValToNative } from "@stellar/stellar-sdk";
import { Chain, ONE } from "./chain.ts";
import { loadDeployment } from "./deployment.ts";

/** Testnet limits per transaction. The local network runs with the same ones. */
const LIMITS = {
  "CPU instructions": 400_000_000,
  "Memory (bytes)": 41_943_040,
  "Footprint entries": 400,
  "Written entries": 200,
  "Written bytes": 132_096,
  "Disk-read bytes": 200_000,
  "Transaction size (bytes)": 132_096,
};
type Usage = Record<keyof typeof LIMITS, number>;
/** Above this share of any limit, the supported position size must be capped. */
const CUTOFF = 0.8;

const SUPPLY_COLLATERAL = 2;
const BORROW = 4;
const INSUFFICIENT_OUTPUT = 2104;

interface Positions {
  collateral: Record<string, bigint>;
  liabilities: Record<string, bigint>;
}
interface ActionResult {
  amount_in: bigint;
  amount_out: bigint;
  health_factor: bigint | undefined;
}

const { deployer, tokens, pool, soroswap, blight, wasm } = loadDeployment("local");
if (!blight) throw new Error("deploy with --with-blight first");
const { router, receiver } = blight;

/** A funded account with trustlines, 200 XLM of collateral and 30 USDC of debt. */
async function openPosition(): Promise<Chain> {
  const chain = new Chain("local", Keypair.random());
  await chain.server.fundAddress(chain.address);
  await chain.classic(
    ...["USDC", "EURC"].map((code) =>
      Operation.changeTrust({ asset: new Asset(code, deployer) }),
    ),
  );
  await chain.invoke(pool, "submit", {
    from: chain.address,
    spender: chain.address,
    to: chain.address,
    requests: [
      { request_type: SUPPLY_COLLATERAL, address: tokens.XLM, amount: 200n * ONE },
      { request_type: BORROW, address: tokens.USDC, amount: 30n * ONE },
    ],
  });
  return chain;
}

const positions = (chain: Chain) =>
  chain.read<Positions>(pool, "get_positions", { address: chain.address });
const healthFactor = (chain: Chain) =>
  chain.read<bigint>(router, "health_factor", { borrower: chain.address });

/** Swap 50 XLM of collateral, as the app will: quote, set limits, simulate, then sign. */
async function prepareSwap(chain: Chain, to: string) {
  const amount = 50n * ONE;
  const [, quote] = await chain.read<[bigint, bigint]>(soroswap.router, "router_get_amounts_out", {
    amount_in: amount,
    path: [tokens.XLM, to],
  });
  const { sequence } = await chain.server.getLatestLedger();
  const deadline = sequence + 100;
  const operation = await chain.operation(router, "swap_collateral", {
    borrower: chain.address,
    from: tokens.XLM,
    to,
    amount,
    all: false,
    limits: {
      min_out: (quote * 99n) / 100n,
      min_health_factor: 10_500_000n,
      deadline_ledger: deadline,
      allowance_expiry: deadline,
    },
  });
  return { quote, tx: await chain.server.prepareTransaction(await chain.build(operation)) };
}

/** Resources a transaction declares, plus the memory the network reports it used. */
function usage(result: rpc.Api.GetSuccessfulTransactionResponse): Usage {
  const envelope = result.envelopeXdr;
  assert(envelope.type === "envelopeTypeTx");
  const { ext } = envelope.v1.tx;
  assert(ext.type === "sorobanData");
  const { instructions, writeBytes, diskReadBytes, footprint } = ext.sorobanData.resources;
  return {
    "CPU instructions": instructions,
    "Memory (bytes)": metric(result, "mem_byte"),
    "Footprint entries": footprint.readOnly.length + footprint.readWrite.length,
    "Written entries": footprint.readWrite.length,
    "Written bytes": writeBytes,
    "Disk-read bytes": diskReadBytes,
    "Transaction size (bytes)": envelope.toXDR().length,
  };
}

function metric(result: rpc.Api.GetSuccessfulTransactionResponse, name: string): number {
  for (const { event } of result.diagnosticEventsXdr ?? []) {
    const { topics, data } = event.body.v0;
    const [kind, key] = topics.map((topic) => scValToNative(topic));
    if (kind === "core_metrics" && key === name) return Number(scValToNative(data));
  }
  throw new Error(`the network did not report ${name}`);
}

async function measuredSwap(to: string): Promise<Usage> {
  const chain = await openPosition();
  const before = await healthFactor(chain);
  const { quote, tx } = await prepareSwap(chain, to);
  const result = await chain.submit(tx);
  assert(result.status === rpc.Api.GetTransactionStatus.SUCCESS, `swap ${result.hash} failed`);

  const swap = scValToNative(result.returnValue!) as ActionResult;
  assert.equal(swap.amount_out, quote);
  const after = await positions(chain);
  assert.deepEqual(Object.keys(after.liabilities), ["1"], "only the USDC debt is left");
  for (const holder of [router, receiver]) {
    for (const asset of [tokens.XLM, tokens.USDC, tokens.EURC]) {
      assert.equal(await chain.balance(asset, holder), 0n);
    }
  }
  console.log(`swap ${result.hash}: health factor ${before} -> ${swap.health_factor}`);
  return usage(result);
}

/** Sign a swap, move the price before it lands, and check that it fails and changes nothing. */
async function rejectedSwap(): Promise<void> {
  const chain = await openPosition();
  const { tx } = await prepareSwap(chain, tokens.EURC);
  const before = await positions(chain);

  const mover = new Chain("local", Keypair.random());
  await mover.server.fundAddress(mover.address);
  await mover.classic(Operation.changeTrust({ asset: new Asset("EURC", deployer) }));
  await mover.invoke(soroswap.router, "swap_exact_tokens_for_tokens", {
    amount_in: 1_000n * ONE,
    amount_out_min: 0n,
    path: [tokens.XLM, tokens.EURC],
    to: mover.address,
    deadline: BigInt(Math.floor(Date.now() / 1000) + 600),
  });

  const result = await chain.submit(tx);
  assert.equal(result.status, rpc.Api.GetTransactionStatus.FAILED);
  assert.deepEqual(errorCodes(result as rpc.Api.GetFailedTransactionResponse), [INSUFFICIENT_OUTPUT]);
  assert.deepEqual(await positions(chain), before);
  console.log(`rejected ${result.hash}: InsufficientOutput, position unchanged`);
}

/** Contract error codes in a failed transaction's diagnostic events. */
function errorCodes(result: rpc.Api.GetFailedTransactionResponse): number[] {
  const codes = new Set<number>();
  for (const { event } of result.diagnosticEventsXdr ?? []) {
    for (const topic of event.body.v0.topics) {
      if (topic.type === "scvError" && topic.error.type === "sceContract") {
        codes.add(topic.error.contractCode);
      }
    }
  }
  return [...codes];
}

function writeReport(measured: Record<string, Usage>): void {
  const names = Object.keys(measured);
  const cell = (value: number, limit: number) =>
    `${value.toLocaleString("en-US")} (${((value / limit) * 100).toFixed(1)}%)`;
  const rows = Object.entries(LIMITS).map(([name, limit]) => {
    const cells = names.map((n) => cell(measured[n][name as keyof Usage], limit));
    return `| ${name} | ${limit.toLocaleString("en-US")} | ${cells.join(" | ")} |`;
  });
  const worst = Math.max(
    ...names.flatMap((n) =>
      Object.entries(LIMITS).map(([k, limit]) => measured[n][k as keyof Usage] / limit),
    ),
  );
  const verdict =
    worst <= CUTOFF
      ? "No cap on position size is needed: the pool has three reserves, so no position can use more."
      : "The supported number of reserves must be capped.";
  writeFileSync(
    new URL("../../docs/resource-use.md", import.meta.url),
    `# Resource use

One collateral swap measured on a local network with testnet's limits, against the WASM Blend V2.1
and Soroswap run on-chain. Written by \`scripts/src/e2e.ts\`; run \`make e2e\` to repeat it.

The Router reads every reserve in the position to check the health factor, so cost grows with the
number of reserves.

| Resource | Limit per transaction | ${names.join(" | ")} |
| --- | --- | ${names.map(() => "---").join(" | ")} |
${rows.join("\n")}

Percentages are shares of the limit. The highest is ${(worst * 100).toFixed(1)}%, against our cutoff of ${CUTOFF * 100}%.
${verdict}

- Router WASM: \`${wasm.blight_router}\`
- Receiver WASM: \`${wasm.blight_receiver}\`
`,
  );
  console.log(`highest use: ${(worst * 100).toFixed(1)}% of a limit; wrote docs/resource-use.md`);
  assert(worst <= CUTOFF, "over the cutoff: cap the number of reserves or redesign");
}

// Each case uses its own borrower, but both move pair prices, so run them in turn.
const two = await measuredSwap(tokens.USDC);
const three = await measuredSwap(tokens.EURC);
await rejectedSwap();
writeReport({ "2 reserves": two, "3 reserves": three });
