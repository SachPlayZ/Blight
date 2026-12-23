# Resource use

One collateral swap measured on a local network with testnet's limits, against the WASM Blend V2.1
and Soroswap run on-chain. Written by `scripts/src/e2e.ts`; run `make e2e` to repeat it.

The Router reads every reserve in the position to check the health factor, so cost grows with the
number of reserves.

| Resource | Limit per transaction | 2 reserves | 3 reserves |
| --- | --- | --- | --- |
| CPU instructions | 400,000,000 | 17,688,352 (4.4%) | 19,982,846 (5.0%) |
| Memory (bytes) | 41,943,040 | 7,645,302 (18.2%) | 7,782,899 (18.6%) |
| Footprint entries | 400 | 40 (10.0%) | 43 (10.8%) |
| Written entries | 200 | 16 (8.0%) | 16 (8.0%) |
| Written bytes | 132,096 | 3,812 (2.9%) | 3,812 (2.9%) |
| Disk-read bytes | 200,000 | 404 (0.2%) | 404 (0.2%) |
| Transaction size (bytes) | 132,096 | 5,200 (3.9%) | 5,492 (4.2%) |

Percentages are shares of the limit. The highest is 18.6%, against our cutoff of 80%.
No cap on position size is needed: the pool has three reserves, so no position can use more.

- Router WASM: `c00bf94f5303cc4eca09f24061ec0cc91786955563a774361d7991e999521777`
- Receiver WASM: `2d3ec9582e46f6a6920eb354c6e7e3bff878898a0eb2d3f41efc9a4cf4243f49`
