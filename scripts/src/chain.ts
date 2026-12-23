import { createHash, randomBytes } from "node:crypto";
import {
  Address,
  Asset,
  Contract,
  Keypair,
  Networks,
  Operation,
  TransactionBuilder,
  contract,
  rpc,
  scValToNative,
  type Transaction,
} from "@stellar/stellar-sdk";

export type Network = "local" | "testnet";

const NETWORKS = {
  local: { rpcUrl: "http://localhost:8000/rpc", passphrase: Networks.STANDALONE },
  testnet: { rpcUrl: "https://soroban-testnet.stellar.org", passphrase: Networks.TESTNET },
};

export const ONE = 10_000_000n;

export function parseNetwork(value: string | undefined): Network {
  if (value !== "local" && value !== "testnet") throw new Error("pass a network: local or testnet");
  return value;
}

export function sha256(data: Uint8Array): string {
  return createHash("sha256").update(data).digest("hex");
}

/** The public RPC's "preflight queue full; retry later". */
const RPC_BUSY = -32004;
const BUSY_RETRIES = 10;

/** Repeat a call while the RPC says it is too busy to take it, for up to about 45 seconds. */
async function whileBusy<T>(call: () => Promise<T>, isBusy: (result: T) => boolean = () => false): Promise<T> {
  for (let attempt = 1; ; attempt++) {
    try {
      const result = await call();
      if (attempt > BUSY_RETRIES || !isBusy(result)) return result;
    } catch (error) {
      if (attempt > BUSY_RETRIES || (error as { code?: unknown } | null)?.code !== RPC_BUSY) throw error;
    }
    await new Promise((resolve) => setTimeout(resolve, Math.min(attempt * 1_000, 5_000)));
  }
}

type AnyOperation = Parameters<TransactionBuilder["addOperation"]>[0];

/** Signs and sends transactions for one account. */
export class Chain {
  readonly server: rpc.Server;
  readonly passphrase: string;
  readonly network: Network;
  readonly signer: Keypair;
  /** Contract interfaces by contract ID, read from each contract's own WASM. */
  private readonly specs: Map<string, contract.Spec>;

  constructor(network: Network, signer: Keypair, specs = new Map<string, contract.Spec>()) {
    const { rpcUrl, passphrase } = NETWORKS[network];
    this.network = network;
    this.server = new rpc.Server(rpcUrl, { allowHttp: network === "local" });
    this.passphrase = passphrase;
    this.signer = signer;
    this.specs = specs;
  }

  get address(): string {
    return this.signer.publicKey();
  }

  /** The same network and known contracts, with another account signing. */
  as(signer: Keypair): Chain {
    return new Chain(this.network, signer, this.specs);
  }

  async build(...operations: AnyOperation[]): Promise<Transaction> {
    const account = await this.server.getAccount(this.address);
    const builder = new TransactionBuilder(account, {
      fee: "1000000",
      networkPassphrase: this.passphrase,
    });
    for (const operation of operations) builder.addOperation(operation);
    return builder.setTimeout(120).build();
  }

  /** Send a transaction and wait for its result, whether it succeeded or not. */
  async submit(tx: Transaction): Promise<rpc.Api.GetTransactionResponse & { hash: string }> {
    tx.sign(this.signer);
    const sent = await whileBusy(
      () => this.server.sendTransaction(tx),
      ({ status }) => status === "TRY_AGAIN_LATER",
    );
    if (sent.status !== "PENDING") {
      throw new Error(`not accepted: ${sent.status} ${JSON.stringify(sent.errorResult ?? "")}`);
    }
    const result = await this.server.pollTransaction(sent.hash, {
      attempts: 60,
      sleepStrategy: () => 500,
    });
    return { ...result, hash: sent.hash };
  }

  private async submitOk(tx: Transaction) {
    const result = await this.submit(tx);
    if (result.status !== rpc.Api.GetTransactionStatus.SUCCESS) {
      throw new Error(`transaction ${result.hash} ended as ${result.status}`);
    }
    return result;
  }

  async classic(...operations: AnyOperation[]): Promise<void> {
    await this.submitOk(await this.build(...operations));
  }

  private async soroban(operation: AnyOperation): Promise<unknown> {
    const unprepared = await this.build(operation);
    const tx = await whileBusy(() => this.server.prepareTransaction(unprepared));
    const { returnValue } = await this.submitOk(tx);
    return returnValue && scValToNative(returnValue);
  }

  async upload(wasm: Uint8Array): Promise<string> {
    const hash = sha256(wasm);
    await this.soroban(Operation.uploadContractWasm({ wasm }));
    return hash;
  }

  private createOperation(wasm: Uint8Array, args: object, salt: Uint8Array): AnyOperation {
    const spec = contract.Spec.fromWasm(wasm);
    const hasConstructor = spec.funcs().some((f) => f.name.toString() === "__constructor");
    return Operation.createCustomContract({
      address: new Address(this.address),
      wasmHash: Buffer.from(sha256(wasm), "hex"),
      salt,
      constructorArgs: hasConstructor ? spec.funcArgsToScVals("__constructor", args) : [],
    });
  }

  /** The address `deploy` would use for this salt. Only the deployer and salt decide it. */
  async predictAddress(wasm: Uint8Array, args: object, salt: Uint8Array): Promise<string> {
    const simulation = await this.simulate(this.createOperation(wasm, args, salt));
    return scValToNative(simulation.result!.retval);
  }

  /** Deploy an uploaded WASM. */
  async deploy(wasm: Uint8Array, args: object = {}, salt: Uint8Array = randomBytes(32)): Promise<string> {
    const id = (await this.soroban(this.createOperation(wasm, args, salt))) as string;
    this.specs.set(id, contract.Spec.fromWasm(wasm));
    return id;
  }

  /** The contract for a classic asset, created if it does not exist yet. */
  async assetContract(asset: Asset): Promise<string> {
    const id = asset.contractId(this.passphrase);
    const { entries } = await this.server.getLedgerEntries(new Contract(id).getFootprint());
    if (entries.length === 0) await this.soroban(Operation.createStellarAssetContract({ asset }));
    return id;
  }

  async operation(contractId: string, method: string, args: object = {}): Promise<AnyOperation> {
    let spec = this.specs.get(contractId);
    if (!spec) {
      spec = contract.Spec.fromWasm(await this.server.getContractWasmByContractId(contractId));
      this.specs.set(contractId, spec);
    }
    return Operation.invokeContractFunction({
      contract: contractId,
      function: method,
      args: spec.funcArgsToScVals(method, args),
    });
  }

  /** A token balance, for any account or contract. */
  async balance(token: string, holder: string): Promise<bigint> {
    const id = new Address(holder).toScVal();
    const simulation = await this.simulate(
      Operation.invokeContractFunction({ contract: token, function: "balance", args: [id] }),
    );
    return scValToNative(simulation.result!.retval);
  }

  async invoke(contractId: string, method: string, args: object = {}): Promise<unknown> {
    try {
      return await this.soroban(await this.operation(contractId, method, args));
    } catch (cause) {
      throw new Error(`${method} on ${contractId} failed`, { cause });
    }
  }

  async simulate(operation: AnyOperation): Promise<rpc.Api.SimulateTransactionSuccessResponse> {
    const tx = await this.build(operation);
    const simulation = await whileBusy(() => this.server.simulateTransaction(tx));
    if (!rpc.Api.isSimulationSuccess(simulation)) throw new Error(simulation.error);
    return simulation;
  }

  /** Call a read-only method without sending a transaction. */
  async read<T>(contractId: string, method: string, args: object = {}): Promise<T> {
    const simulation = await this.simulate(await this.operation(contractId, method, args));
    return scValToNative(simulation.result!.retval);
  }
}
