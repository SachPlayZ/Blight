# Blight

One-transaction position management for [Blend](https://blend.capital) on Stellar.

## The problem

A Blend v2 borrower who wants to switch collateral — say, replace XLM collateral with USDC —
has to repay the USDC debt before the XLM can be withdrawn, which means finding spare USDC
first. Done by hand this is roughly six separate transactions (acquire USDC, repay, withdraw,
swap, supply, borrow again), each one its own signed transaction. Every step in between leaves
the position partially unwound and exposed to price moves, and any step can fail on its own.

## What Blight will do

Blight is a Soroban router contract that performs the whole change in **one atomic transaction**
using a flash loan. Four planned actions:

1. **Collateral swap** — replace the collateral asset without closing the position.
2. **Debt switch** — move the debt to a different asset.
3. **Deleverage** — reduce debt and collateral together, improving the health factor.
4. **Close position** — repay the debt, withdraw all collateral, and hand the remainder back.

## How it works

In a single transaction the router takes a flash loan, submits the required Blend pool requests
(repay, withdraw, supply, borrow) and swaps through Soroswap, then repays the flash loan. Every
guard — minimum swap output, minimum final health factor — is checked before the transaction
settles, so if anything is off the entire transaction reverts and nothing changes.

## Status

**Pre-approval.** This repository is the initial public skeleton: docs, a scaffolded contract,
and a placeholder web page. No router logic exists yet.

**Testnet only until audited.** Do not use with real funds.

## Repository layout

```text
.
├── contracts/blight-router/       Soroban contract (generated template; router logic lands in D1)
├── crates/blend-flash-kit/        Planned Rust crate for Blend flash loans (D4)
├── packages/blend-flash-kit-js/   Planned JS/TS package for Blend flash loans (D4)
├── apps/web/                      Next.js placeholder site
├── scripts/baseline/              Script that measures the manual process today (no Blight code)
├── docs/architecture.md           Components, swap sequence, safety checks, trust model
├── Cargo.toml                     Rust workspace
├── package.json                   pnpm workspace root
└── LICENSE                        Apache-2.0
```

## Roadmap

- **D1** — Router contract, flash-loan receiver, testnet pools.
- **D2** — Tests, CI, threat model.
- **D3** — Web app: wallet connection, position reader, dashboard, action flows.
- **D4** — `blend-flash-kit` Rust crate and JS package.

## Quickstart

Build the contract:

```bash
stellar contract build
```

Run the web placeholder:

```bash
pnpm install && pnpm --filter web dev
```

See [docs/architecture.md](docs/architecture.md) for the design and
[scripts/baseline/README.md](scripts/baseline/README.md) for the manual baseline.

## License

Apache-2.0. See [LICENSE](LICENSE).
