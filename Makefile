# Common tasks. Rust toolchain: rustup (~/.cargo/bin). Frontend: npm.
export PATH := $(HOME)/.cargo/bin:$(PATH)

DEV_GRAPH := target/dev-graph

.PHONY: help web build test coverage visual visual-prereqs visual-update check dev-graph dev-server dev-web clean clean-dev-graph docker docker-test docker-package

help:
	@echo "make build       - release binary with embedded UI (target/release/tracker)"
	@echo "make test        - Rust tests (regenerates TS bindings) + frontend unit tests + typecheck"
	@echo "make coverage    - Rust + frontend coverage, fails below 95% lines"
	@echo "make visual      - Playwright visual regression tests (desktop/mobile, light/dark)"
	@echo "make visual-update - deliberately re-record screenshot baselines"
	@echo "make check       - everything: tests, coverage, visual, clippy, rustfmt"
	@echo "make dev-server  - run the server (debug) against a scratch copy of the fixture graph"
	@echo "make dev-web     - Vite dev server with hot reload, proxies /api to dev-server"
	@echo "make docker      - build the container image (tracker:vRELEASE-DATE-COMMIT and tracker:latest; notes are mounted at /notes)"
	@echo "make docker-test - build the image and check it refuses to start without a proper notes mount"
	@echo "make docker-package - pack the image for another machine (target/tracker-docker-VERSION-ARCH.tar.gz) and test it"
	@echo "make dev-graph   - (re)create the scratch graph at $(DEV_GRAPH)"
	@echo "make clean       - delete all build output, reports, Docker packages and the scratch graph (keeps web/node_modules)"

web/node_modules: web/package.json
	cd web && npm install
	@touch $@

web: web/node_modules
	cd web && npm run build

build: web
	cargo build --release

test: web/node_modules
	cargo test
	docker/test-version.sh
	docker/version.sh
	cd web && npm test
	cd web && npm run check

COVERAGE_MIN := 95

coverage: web/node_modules
	cargo llvm-cov --workspace --fail-under-lines $(COVERAGE_MIN) --summary-only
	cd web && npm run coverage

# Visual tests run the real (debug) binary, which reads web/dist from disk.
visual-prereqs: web
	cargo build -p tracker

visual: visual-prereqs
	cd web && npm run visual

visual-update: visual-prereqs
	cd web && npm run visual:update

check: test coverage visual
	cargo clippy --all-targets -- -D warnings
	cargo fmt --check
	cd web && npm run check

# The image builds the UI and the binary itself; no local build needed.
docker:
	docker/build.sh

docker-test:
	docker/test.sh

docker-package:
	docker/package.sh
	docker/test-package.sh
	docker/test-traefik.sh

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

# Everything generated except web/node_modules, which only changes with package.json.
# target/ also holds the packed Docker images and the scratch graph.
clean:
	rm -rf target web/dist web/coverage web/test-results web/playwright-report
