# Baseline: the manual process today

**This demonstrates the manual process today, NOT Blight.** It exists to measure how many
transactions, how much spare capital, and how much time a position change costs when done by
hand, so there is a number to compare Blight against.

- It will use only public tools: `@stellar/stellar-sdk`, the Blend SDK, and the public
  Soroswap testnet router.
- It contains **no Blight code** and no router/callback/flash-loan logic.
- **Testnet only.** Never point it at mainnet.
- The secret key lives only in a git-ignored `.env` (copy `.env.example`).

## Planned flow

1. **Setup** — fund the account with Friendbot.
2. **Open position** — supply XLM, borrow USDC.
3. **Manual swap in 6 transactions** (each signed and submitted separately):
   1. acquire spare USDC
   2. repay USDC debt on Blend
   3. withdraw XLM collateral
   4. swap XLM → USDC on Soroswap
   5. supply USDC as collateral
   6. borrow USDC to restore the position

## What is recorded

Per step: transaction hash + Stellar Expert link, close time, fee, XLM price, and health factor
(via the Blend SDK).

## Output

- `docs/baseline-report.md` — human-readable report
- `baseline-run.json` — raw per-step measurements

## Status

**Script not yet implemented.**
