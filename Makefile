WASM_TARGET := wasm32v1-none

.PHONY: build test lint

build:
	cargo build --locked --release --target $(WASM_TARGET) -p blight-receiver -p blight-router

# The tests load the built contracts, so build first.
test: build
	cargo test --locked -p integration-tests

lint: build
	cargo fmt --all --check
	cargo clippy --locked --all-targets -- -D warnings
