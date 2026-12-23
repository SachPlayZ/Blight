# Third-party code

| What | From | License |
| --- | --- | --- |
| `contracts/blight-router/src/health_factor.rs`, ported | [blend-contracts-v2](https://github.com/blend-capital/blend-contracts-v2) | MIT, Copyright (c) 2026 Blend |
| `contracts/fixtures/oracle_mock.wasm` | [blend-utils](https://github.com/blend-capital/blend-utils) | MIT, Copyright (c) 2023 Blend |
| `contracts/fixtures/soroswap_*.wasm`, as deployed on testnet | [soroswap/core](https://github.com/soroswap/core) | [Apache-2.0](contracts/fixtures/LICENSE-soroswap) |

The deploy script downloads Blend's and Comet's WASM instead of keeping it here, because Comet is
AGPL-3.0.

## MIT License (Blend)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
