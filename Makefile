# Makefile for opencode-mcp — build, test, and install the workspace crates.
# Run `make` or `make help` to list targets.

# Where release binaries get installed. Override with `make install PREFIX=/usr/local/bin`.
PREFIX ?= $(HOME)/.local/bin

.PHONY: help build release install test clippy fmt fmt-fix clean e2e-historical

help: ## Show this help (default target)
	@echo "Targets:"
	@grep -E '^[a-zA-Z0-9_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "  %-10s %s\n", $$1, $$2}'

build: ## Debug build of all crates
	cargo build --workspace

release: ## Release build of all crates
	cargo build --workspace --release

install: release ## Install opencode-bridge and agentgrid to $(PREFIX) (755 perms)
	mkdir -p $(PREFIX)
	install -m 0755 target/release/opencode-bridge $(PREFIX)/opencode-bridge
	install -m 0755 target/release/agentgrid $(PREFIX)/agentgrid

test: ## Run the full workspace test suite
	cargo test --all

clippy: ## Lint with clippy, warnings as errors
	cargo clippy --all-targets -- -D warnings

fmt: ## Check formatting without changing files
	cargo fmt --check

fmt-fix: ## Apply formatting
	cargo fmt

clean: ## Remove build artifacts
	cargo clean

e2e-historical: ## Run the intentionally-red historical-session production-binary gate
	cargo build -p dashboard --bin agentgrid
	python3 dev/e2e/historical_session.py
