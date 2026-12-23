# Deploy our own Blend pool on testnet

We deploy our own Blend stack, tokens and Soroswap pairs on testnet instead of using Blend's public
TestnetV2 pool. On 23 December 2026 that pool's XLM utilization was 96.8% against a 95% maximum, so
XLM could not be flash-borrowed or withdrawn, and Soroswap's XLM/USDC price was about a quarter of
the pool's oracle price. It also has no EURC, which we need to show a swap into an asset the
borrower does not already owe.

## Consequences

- The contracts are the same WASM, by hash, that Blend V2.1 and Comet v1.1 run on mainnet.
- Prices are fixed by a test oracle we control. They are not market prices.
- Anyone can still trade in our pairs and borrow from our pool, so XLM deposits are capped and
  `scripts/src/check.ts` runs before each evidence session. A stuck pool is replaced, not repaired.
