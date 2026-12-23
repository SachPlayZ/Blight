import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { rpc } from "@stellar/stellar-sdk";
import { sha256 } from "./chain.ts";

const root = new URL("../../", import.meta.url);
const cache = new URL(".cache/wasm/", root);

/**
 * The WASM Blend V2.1 and Comet v1.1 run on mainnet, by hash. It is downloaded rather than
 * committed because Comet is AGPL-3.0 and this repository is MIT.
 */
const ON_MAINNET = {
  pool: "a41fc53d6753b6c04eb15b021c55052366a4c8e0e21bc72700f461264ec1350e",
  pool_factory: "31328050548831f63d2b72e37bcfd0bb7371b7907135755dbe09ed434d755ca9",
  backstop: "c1f4502a757e25c611f5a159bc1ab0eef64085adac6c68123dca66e87faffbc2",
  emitter: "438a5528cff17ede6fe515f095c43c5f15727af17d006971485e52462e7e7b89",
  comet: "d735c3395f59510172cf5cf838823a1389b97cfec6bf24e580e9bd77d2b3e687",
};

/** Committed in contracts/fixtures. The Soroswap files are what its testnet deployment runs. */
const FIXTURES = {
  oracle_mock: "66c0b87b5eb481be594175d59e66ec9a9ac8945be0fec4e09f6c28bf7a1708be",
  soroswap_factory: "86285a9234d3f0d687eaf88efe8d5d72172b38c9a86624c9934c0cbf2aff2993",
  soroswap_pair: "8447525edd62f72ffaf52136358034657ea0511a8fec1cd0ebde649f86cca464",
  soroswap_router: "4b95bbf9caec2c6e00c786f53c5f392c2fcdb8435ac0a862ab5e0645eb65824c",
};

function verified(name: string, wasm: Uint8Array, hash: string): Uint8Array {
  if (sha256(wasm) !== hash) throw new Error(`${name}: expected ${hash}, got ${sha256(wasm)}`);
  return wasm;
}

export async function blendWasm(name: keyof typeof ON_MAINNET): Promise<Uint8Array> {
  const hash = ON_MAINNET[name];
  const file = new URL(`${hash}.wasm`, cache);
  if (!existsSync(file)) {
    const mainnet = new rpc.Server("https://mainnet.sorobanrpc.com");
    const wasm = verified(name, await mainnet.getContractWasmByHash(hash, "hex"), hash);
    mkdirSync(cache, { recursive: true });
    writeFileSync(file, wasm);
  }
  return verified(name, readFileSync(file), hash);
}

export function fixtureWasm(name: keyof typeof FIXTURES): Uint8Array {
  const file = new URL(`contracts/fixtures/${name}.wasm`, root);
  return verified(name, readFileSync(file), FIXTURES[name]);
}

/** A Blight contract built by `make build`. */
export function blightWasm(name: "router" | "receiver"): Uint8Array {
  return readFileSync(new URL(`target/wasm32v1-none/release/blight_${name}.wasm`, root));
}
