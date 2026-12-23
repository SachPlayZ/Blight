# Blight

Change a [Blend](https://blend.capital) lending position on Stellar in one signed transaction.

> **Status: not built yet.** This repository holds the design only. The build runs from
> 1 January to 30 January 2027, on testnet. The contracts will be unaudited: do not use them with
> real funds.

## The problem

A Blend borrower who wants to swap collateral, switch debt to another asset or reduce leverage has
to unwind by hand: repay with spare capital and withdraw, swap on a DEX, then deposit and borrow
again. That is at least three transactions, exposed to price moves between steps, and impossible
for a borrower without spare capital.

## What Blight will do

Four actions, each one Router call the borrower signs once:

| Action | Result |
| --- | --- |
| Collateral swap | Replace one collateral asset with another; the debt stays as it is |
| Debt switch | Replace one debt asset with another |
| Deleverage | Sell some collateral to repay debt, down to a target health factor |
| Close | Repay the full debt from collateral and withdraw what is left (one transaction per debt asset) |

Every call carries the borrower's own minimum swap output and minimum final health factor. If
either check fails, the whole transaction reverts and the position is unchanged.

## How it works

Blight uses two contracts because Soroban does not allow a contract to be re-entered. The borrower
calls the **Router**. The Router calls Blend's `flash_loan`, and Blend calls back the **Receiver**,
which swaps through Soroswap. The Router then checks the final health factor.

See [docs/architecture.md](docs/architecture.md) for the call sequence, safety checks and trust
model.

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

[MIT](LICENSE)
