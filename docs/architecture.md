# Architecture

Design for the testnet build. The collateral swap is implemented; the other actions are not yet.

## Components

- **Router**: the contract the borrower calls. It checks inputs, sets the allowances, writes an
  operation record to the Receiver, calls Blend's `flash_loan`, and checks the final health factor.
- **Receiver**: the flash-loan receiver Blend calls back. It swaps the loan through Soroswap and
  sends the whole output to the borrower. The Router's constructor deploys it, with the Router and
  pool addresses fixed.
- **Blend v2 pool**: holds the position and lends the asset being sold.
- **Soroswap router**: performs the swap.

## Collateral swap (C to N)

The borrower replaces `x` of collateral C with at least `m` of N.

```mermaid
sequenceDiagram
    autonumber
    actor B as Borrower
    participant R as Blight Router
    participant V as Blight Receiver
    participant P as Blend pool
    participant S as Soroswap router

    B->>R: sign one call (x, m, minimum health factor, deadline)
    R->>R: set allowances from the borrower to the pool
    R->>V: write operation record
    R->>P: flash_loan(borrower, x of C to Receiver, requests)
    P->>P: add flash debt, apply requests, check health factor
    P->>V: send x of C, call exec_op
    V->>V: check record, caller and loan arrival
    V->>S: swap x of C to N
    S-->>V: N
    V->>V: revert if output is below m
    V->>B: send all N
    P->>B: settle request transfers with transfer_from
    P-->>R: return
    R->>R: revert if health factor is below the minimum
```

## Blend requests per action

Blend records the flash loan as debt on the borrower's own position. Requests run in this order:

| Action | Flash-borrow | Requests |
| --- | --- | --- |
| Collateral swap (C to N) | `x` of C | supply `m` of N; repay `x` of C + rounding buffer; withdraw `x` of C |
| Debt switch (A to B) | `y` of B | repay `m` of A |
| Deleverage (collateral C, debt D) | `x` of C | repay `m` of D; repay `x` of C + rounding buffer; withdraw `x` of C |
| Close (collateral C, debt D) | `x` of C | repay `m` of D; repay `x` of C + rounding buffer; withdraw all remaining C |

- **Rounding buffer** is `ceil(d_rate / 10^12) + 1` stroops. Blend rounds minted debt up and burned debt
  down, so repaying exactly `x` can leave a remainder. Blend refunds anything above the debt.
- **Repay before withdraw**, because Blend checks pool utilization on each withdrawal.
- In a close, `m` covers the full debt plus 0.1% for interest accrued up to the deadline.

## Safety checks

- **Minimum swap output**, enforced by the Receiver.
- **Minimum final health factor**, recomputed by the Router from the pool's positions, reserves and
  oracle prices, using Blend's formula.
- **Floor on that minimum**: the Router rejects a minimum health factor below 1.00001, Blend's own
  floor, so it cannot be switched off.
- **Deadline ledger**; allowances cannot outlive it.
- **Receiver guard**: `exec_op` runs only if an operation record written by the Router in the same
  transaction matches the borrower, asset and amount, the configured pool is the direct caller, and
  the loan has arrived. The record is cleared on use.

If any check fails, the whole transaction reverts and the position is unchanged. The error code says
which contract refused: Router codes start at 2001 and Receiver codes at 2101.

A position without debt has no health factor, so its result reports none and the minimum passes.

## Trust model

- No admin key, no upgrade path, no Blight fee, and no balances held between transactions.
- Every action needs the borrower's `require_auth` and acts only on that borrower's position.
- Prices come from the Blend pool's oracle. Testnet prices are not market prices.
- An action replaces any allowance the borrower already gave that pool for the same token.

## Limits

- An action stays within one Blend pool.
- An action is unavailable while the pool is on-ice or frozen, while a liquidation auction is open
  on the position, or when the flash-borrowed asset lacks liquidity.
- `flash_loan` lends one asset, so a position with two debt assets closes in two transactions.
