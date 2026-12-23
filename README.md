# Blight

Change a [Blend](https://blend.capital) lending position on Stellar in one signed transaction.

> **Status: early build.** The collateral swap works on a local network. Its Blend pool and
> Soroswap pairs are on testnet; the Router and Receiver are not yet. The other three actions and the
> web app are not built. The contracts are unaudited: do not use them
> with real funds.

## The problem

A Blend borrower who wants to swap collateral, switch debt to another asset or reduce leverage has
to unwind by hand: repay with spare capital and withdraw, swap on a DEX, then deposit and borrow
again. That is at least three transactions, exposed to price moves between steps, and impossible
for a borrower without spare capital.

## What Blight does

Four actions, each one Router call the borrower signs once:

| Action | Result | Status |
| --- | --- | --- |
| Collateral swap | Replace one collateral asset with another; the debt stays as it is | Works locally |
| Debt switch | Replace one debt asset with another | Planned |
| Deleverage | Sell some collateral to repay debt, down to a target health factor | Planned |
| Close | Repay the full debt from collateral and withdraw what is left (one transaction per debt asset) | Planned |

Every call carries the borrower's own minimum swap output and minimum final health factor. If
either check fails, the whole transaction reverts and the position is unchanged.

## How it works

Blight uses two contracts because Soroban does not allow a contract to be re-entered. The borrower
calls the **Router**. The Router calls Blend's `flash_loan`, and Blend calls back the **Receiver**,
which swaps through Soroswap. The Router then checks the final health factor.

See [docs/architecture.md](docs/architecture.md) for the call sequence, safety checks and trust
model.

## Development

You need Rust, Node 22.18 or later, pnpm and Docker. Rust installs its own pinned toolchain.

```bash
make test       # build the contracts, then test them against Blend's and Soroswap's WASM
make lint
make localnet   # start a local Stellar network with testnet's limits
make e2e        # deploy everything to it, run a swap and a rejected swap, measure them
```

`make e2e` rewrites [docs/resource-use.md](docs/resource-use.md). The first run downloads Blend's
contracts from mainnet and checks their hashes.

To deploy the Blend pool and Soroswap pairs to testnet, with an account that holds 16,500 XLM:

```bash
DEPLOYER_SECRET=S... node scripts/src/deploy.ts testnet
```

| Path | Contents |
| --- | --- |
| `contracts/blight-router` | The contract the borrower calls |
| `contracts/blight-receiver` | The flash-loan receiver |
| `crates/integration-tests` | Tests |
| `scripts` | Deployment, health check and end-to-end run |
| [GLOSSARY.md](GLOSSARY.md) | What our terms mean |
| [docs/adr](docs/adr) | Why we chose what we chose |

## Testnet contracts

Deployed 24 December 2026. USDC and EURC are our own test tokens. All addresses and WASM hashes are
in [deployments/testnet.json](deployments/testnet.json).

| Contract | Address |
| --- | --- |
| Blend pool | [`CALPOTB7YFUV7T2OPZJUP6OSQBULQSTALF2IQH2FTT4JEO3JG5TYNRKO`](https://stellar.expert/explorer/testnet/contract/CALPOTB7YFUV7T2OPZJUP6OSQBULQSTALF2IQH2FTT4JEO3JG5TYNRKO) |
| Price oracle (mock, fixed prices) | [`CDSL632CDAWRDRHY7FSZZN4AZ4K4ULZ5L6G7VYT4ZSN4V6AVTXLHD3VY`](https://stellar.expert/explorer/testnet/contract/CDSL632CDAWRDRHY7FSZZN4AZ4K4ULZ5L6G7VYT4ZSN4V6AVTXLHD3VY) |
| USDC token | [`CCMI7GNGWJ52ARL646JE77G6KGTRCGX75LFRWDRR7HA63IPUY5A3GFRK`](https://stellar.expert/explorer/testnet/contract/CCMI7GNGWJ52ARL646JE77G6KGTRCGX75LFRWDRR7HA63IPUY5A3GFRK) |
| EURC token | [`CDXR5P5K5ROHM256R7EFAP6USF6XFTCTAO3ULDBOYQU2I6C2KGOBRKEQ`](https://stellar.expert/explorer/testnet/contract/CDXR5P5K5ROHM256R7EFAP6USF6XFTCTAO3ULDBOYQU2I6C2KGOBRKEQ) |
| Soroswap XLM/USDC | [`CAGJVUSB737C65AKZCPCFNB3YNCQXZBTBB2ZNDWPPG44JP27ODJD7IB7`](https://stellar.expert/explorer/testnet/contract/CAGJVUSB737C65AKZCPCFNB3YNCQXZBTBB2ZNDWPPG44JP27ODJD7IB7) |
| Soroswap XLM/EURC | [`CCQVWFB3XNJBPR7N2QYOK6NPIBIUT2ACI6ZSZQFWIAOHR4HYL3MX7ULZ`](https://stellar.expert/explorer/testnet/contract/CCQVWFB3XNJBPR7N2QYOK6NPIBIUT2ACI6ZSZQFWIAOHR4HYL3MX7ULZ) |
| Soroswap USDC/EURC | [`CCVI3F7WTHSGUXWWOKTCRXCB7FUK3CCEW6WCXSJ5ZPSO46XMQNAKSZDS`](https://stellar.expert/explorer/testnet/contract/CCVI3F7WTHSGUXWWOKTCRXCB7FUK3CCEW6WCXSJ5ZPSO46XMQNAKSZDS) |

`node scripts/src/check.ts testnet` checks that the pool and pairs are still usable.

## Deliverables

1. **Router and Receiver contracts**, with 22 named tests.
2. **Testnet deployment and evidence**: contract IDs, transaction hashes, recorded rejections and
   archived XDR.
3. **Web application**: positions dashboard with liquidation prices, and the four actions with a
   preview before signing.

Not included: mainnet deployment, an audit, increasing leverage, lending protocols other than
Blend, a fee, or a token.

## Related work

From public descriptions as of December 2026; not exhaustive.

| Project | What it does |
| --- | --- |
| [Seidar](https://docs.seidar.xyz) ([contracts](https://github.com/seidar-hq/seidar/tree/main/contracts)) | Opens leveraged Blend positions and closes two-asset ones in one transaction |
| [Trims](https://github.com/erenyegit/Trims) | Deleverages a Blend position with `flash_loan` and a Soroswap swap |
| [Turbolong](https://github.com/Dgetsylver/TurboLong) | One-click leveraged positions on Blend |
| [XOXNO Lending](https://communityfund.stellar.org/submissions/recEurBxz99NjcksC) ([contracts](https://github.com/XOXNO/rs-lending-xlm)) | Collateral and debt swaps inside its own money market |
| [K2 Lend](https://docs.k2lend.com) | Collateral swaps inside its own lending protocol |
| [Koul](https://koul.me) | Rule-based actions on XOXNO positions |
| [Nectar](https://nectarlabs.io) | Liquidation keepers |
| [Orion](https://orionhq.run) | API that returns a wallet's DeFi positions |
| [LendWise](https://lendwise.fi) | Compares rates across lending protocols |
| [Account Demolisher](https://demolisher.app) | Closes Stellar accounts and unwinds their positions |
| [xycLoans](https://github.com/xycloo/xycloans) | Separate flash-loan pool |
| [Blend Leveraged Positions](https://dorahacks.io/buidl/27451), [BlendX](https://dorahacks.io/buidl/27435), [Blend Sentinel](https://dorahacks.io/buidl/27450) | Prototypes from Stellar Hacks: Blend (2025) |

## License

[MIT](LICENSE). See [THIRD_PARTY.md](THIRD_PARTY.md) for code from other projects.
