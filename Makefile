# Common tasks. Rust toolchain: rustup (~/.cargo/bin). Frontend: npm.
export PATH := $(HOME)/.cargo/bin:$(PATH)

DEV_GRAPH := target/dev-graph

.PHONY: help web build test check dev-graph dev-server dev-web clean-dev-graph

help:
	@echo "make build       - release binary with embedded UI (target/release/tracker)"
	@echo "make test        - Rust tests (regenerates TS bindings) + frontend typecheck"
	@echo "make dev-server  - run the server (debug) against a scratch copy of the fixture graph"
	@echo "make dev-web     - Vite dev server with hot reload, proxies /api to dev-server"
	@echo "make dev-graph   - (re)create the scratch graph at $(DEV_GRAPH)"

web/node_modules: web/package.json
	cd web && npm install
	@touch $@

web: web/node_modules
	cd web && npm run build

build: web
	cargo build --release

test: web/node_modules
	cargo test
	cd web && npm run check

check: test
	cargo clippy --all-targets -- -D warnings
	cargo fmt --check

# A throwaway jj repo with a copy of the fixture graph. Never point dev tools at real notes.
$(DEV_GRAPH):
	mkdir -p $(DEV_GRAPH)
	cp -r tests/fixtures/graph/. $(DEV_GRAPH)/
	cd $(DEV_GRAPH) && jj git init --colocate --quiet

dev-graph: clean-dev-graph $(DEV_GRAPH)

clean-dev-graph:
	rm -rf $(DEV_GRAPH)

dev-server: $(DEV_GRAPH)
	cargo run -p tracker -- $(DEV_GRAPH)

dev-web: web/node_modules
	cd web && npm run dev
