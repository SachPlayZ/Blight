WASM_TARGET := wasm32v1-none
# Protocol 30.
QUICKSTART := stellar/quickstart@sha256:f71acf58972277966ca954ae24c8cec4c028b1dd7e0ee2d588d50e099e6ae14c

.PHONY: build test lint localnet e2e scripts

build:
	cargo build --locked --release --target $(WASM_TARGET) -p blight-receiver -p blight-router

# The tests load the built contracts, so build first.
test: build
	cargo test --locked -p integration-tests

lint: build
	cargo fmt --all --check
	cargo clippy --locked --all-targets -- -D warnings

scripts:
	cd scripts && pnpm install --frozen-lockfile && pnpm typecheck

localnet:
	docker run --rm -d --name blight-local -p 8000:8000 $(QUICKSTART) \
		--local --limits testnet --enable core,rpc,horizon,friendbot

e2e: build scripts
	node scripts/src/deploy.ts local --with-blight
	node scripts/src/e2e.ts
