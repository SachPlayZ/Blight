# Architecture

## Components

- **Blight router contract** — Soroban contract the user calls. It orchestrates the flash loan,
  the Blend pool requests, and the Soroswap swap inside one transaction, and enforces the safety
  checks before the transaction settles.
- **Blend v2 pool** — the lending pool holding the user's position (collateral, debt) and the
  source of the flash loan.
- **Soroswap router** — the on-chain AMM router used to exchange the withdrawn collateral for the
  asset the position needs.
- **User wallet** — signs the single transaction and authorizes Blight to act on the position.

## Flow: collateral swap XLM → USDC

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant Router as Blight Router
    participant Flash as Flash Loan (Blend)
    participant Blend as Blend v2 Pool
    participant Swap as Soroswap Router

    User->>Router: sign one transaction (swap XLM collateral to USDC)
    Router->>Flash: take flash loan of USDC
    Flash-->>Router: USDC (must be repaid in this tx)
    Router->>Blend: repay user's USDC debt
    Router->>Blend: withdraw XLM collateral
    Blend-->>Router: XLM
    Router->>Swap: swap XLM -> USDC (min-out)
    Swap-->>Router: USDC
    Router->>Blend: supply USDC as collateral
    Router->>Blend: borrow USDC to repay the flash loan
    Blend-->>Router: USDC
    Router->>Flash: repay flash loan
    Router->>Router: check final health factor >= min
    alt any check fails
        Router-->>User: revert whole transaction
    else checks pass
        Router-->>User: transaction succeeds, position updated
    end
```

## Safety checks

- **Minimum swap output** — the Soroswap call carries a min-out; a worse fill reverts the
  transaction instead of silently degrading the position.
- **Minimum final health factor** — after all requests, the router verifies the position's health
  factor is at or above the caller's minimum.
- **Whole-transaction revert** — any failed request, failed check, or failed transfer aborts the
  entire transaction. There is no partial state and no retry loop.

## Trust model

- **No custody.** Funds only pass through the router within a single transaction; the router holds
  nothing between transactions and has no balance to withdraw.
- **No admin or upgrade key.** The contract has no owner, no pause switch, and no upgrade
  mechanism. Its behaviour is fixed by the deployed code.
- **User authorization.** Every action requires `require_auth` from the position owner, so nobody
  can move someone else's position.

## Out of scope

- Mainnet deployment before an audit.
- Our own price oracles (prices and health factors come from Blend).
- Liquidations.
- Protocols other than Blend v2 and Soroswap.
- The funded deliverables (router logic, tests/CI/threat model, web app flows, SDKs) — see the
  roadmap in [the README](../README.md).
