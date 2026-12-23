import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import type { Network } from "./chain.ts";

export interface Deployment {
  network: Network;
  deployer: string;
  tokens: { XLM: string; USDC: string; EURC: string; BLND: string };
  oracle: string;
  comet: string;
  emitter: string;
  backstop: string;
  poolFactory: string;
  pool: string;
  soroswap: { factory: string; router: string; pairs: Record<string, string> };
  /** Absent until the Router and Receiver are deployed. */
  blight?: { router: string; receiver: string };
  /** SHA-256 of every WASM this deployment uses. */
  wasm: Record<string, string>;
}

function file(network: Network): URL {
  return new URL(`../../deployments/${network}.json`, import.meta.url);
}

export function deploymentExists(network: Network): boolean {
  return existsSync(file(network));
}

export function loadDeployment(network: Network): Deployment {
  return JSON.parse(readFileSync(file(network), "utf8"));
}

export function saveDeployment(deployment: Deployment): void {
  mkdirSync(new URL(".", file(deployment.network)), { recursive: true });
  writeFileSync(file(deployment.network), `${JSON.stringify(deployment, null, 2)}\n`);
}
