# ot-screener - developer targets (`make help`)

CARGO_BIN ?= cargo
CARGO = $(CARGO_BIN)
# App surfaces (CLI/MCP/TUI). Lean lib check: `make check-lib` (no features).
CARGO_FLAGS ?= --features apps
NIGHTLY_FLAGS ?=
OT_SCREENER_LIVE ?= 1

# Single Docker Hub namespace/image variable (easy to override).
HUB_IMAGE ?= interchouette/ot-screener
# Org GHCR image; CI can override this to push optional GHCR mirrors (personal or OpenTradingAI).
GHCR_IMAGE ?= ghcr.io/open-trading-ai/ot-screener
TAG ?= latest
APP_VERSION ?= $(shell awk '/^version = /{gsub(/"/, "", $$3); print $$3; exit}' Cargo.toml)
DOCKERFILE ?= docker/Dockerfile
DOCKER_BUILDKIT ?= 1
# Set CI=1 in GitHub Actions to skip interactive docker login.
CI ?= 0

.DEFAULT_GOAL := help

.PHONY: help all verify \
	build build-release check check-lib \
	test test-lib test-offline test-live test-all \
	lint format format-check clippy \
	doc doc-open doc-clean \
	example-crypto example-manual \
	run run-mcp run-tui \
	audit deny \
	coverage coverage-summary coverage-html tarpaulin machete outdated fuzz fuzz-build geiger \
	ci \
	docker-build docker-build-no-cache docker-push \
	docker-build-dev docker-push-dev \
	docker-push-dev-hub docker-push-dev-ghcr \
	docker-push-release docker-push-release-hub docker-push-release-ghcr \
	docker-run docker-run-test docker-stop docker-inspect \
	version-show version-bump-patch version-bump-minor version-bump-major version-set \
	clean

help:
	@echo "ot-screener targets"
	@echo ""
	@echo "  make build           Debug build (lib + bins + examples; --features apps)"
	@echo "  make build-release   Release build"
	@echo "  make check           cargo check --all-targets (--features apps)"
	@echo "  make check-lib       Lean lib only (no rmcp/Ratatui; empty features)"
	@echo "  make test            Default test suite"
	@echo "  make test-live       Live e2e (OT_SCREENER_LIVE=1)"
	@echo "  make test-all        Default suite + live"
	@echo "  make lint            fmt check + clippy"
	@echo "  make format          cargo fmt"
	@echo "  make verify          format-check + clippy + tests"
	@echo "  make doc             rustdoc → docs/api-rust/"
	@echo "  make doc-open        rustdoc + open in browser"
	@echo "  make doc-clean       remove docs/api-rust generated HTML"
	@echo "  make example-manual  Example: util / presets / display"
	@echo "  make example-crypto  Example: live crypto scan"
	@echo "  make run             CLI (bin ot-screener). ARGS='…' (default: --help)"
	@echo "                       e.g. make run ARGS='scan crypto --limit 5'"
	@echo "  make run-mcp         MCP server (bin ot-screener-mcp)"
	@echo "  make run-tui         Ratatui TUI (bin ot-screener-tui)"
	@echo "                       e.g. make run-tui ARGS='crypto --limit 10'"
	@echo "  make audit           cargo audit"
	@echo "  make deny            cargo deny check"
	@echo "  make coverage        cargo llvm-cov --locked → coverage/lcov.info"
	@echo "  make coverage-summary / coverage-html / tarpaulin  local coverage"
	@echo "  make machete / outdated / geiger  local supply-chain reports"
	@echo "  make fuzz / fuzz-build  nightly cargo-fuzz (needs fuzz/)"
	@echo "  make ci              lint + test + doc + audit + deny"
	@echo "  make docker-build    Build $(HUB_IMAGE):$(TAG) (+ :$(APP_VERSION))"
	@echo "  make docker-build-dev  Build and tag :dev (Docker Hub + GHCR)"
	@echo "  make docker-push-dev   Push :dev (local interactive logins)"
	@echo "  make docker-push-release  Tag release images (CI uses split push targets)"
	@echo "  make docker-push     Deprecated alias → prefer docker-push-dev / GitHub Release"
	@echo "  make docker-run      Compose prod up -d"
	@echo "  make docker-run-test Compose test up"
	@echo "  make docker-stop     Compose prod stop"
	@echo "  make docker-inspect  Local image tags / size"
	@echo "  make version-show    Print Cargo.toml version + suggested release tag"
	@echo "  make version-bump-patch|minor|major"
	@echo "  make version-set VERSION=x.y.z"
	@echo "  make clean           cargo clean"
	@echo ""
	@echo "Overrides: CARGO_BIN=…  CARGO_FLAGS=… (default --features apps)  OT_SCREENER_LIVE=0|1  OT_SCREENER_DEBUG=0|1"
	@echo "           HUB_IMAGE=$(HUB_IMAGE)  APP_VERSION=$(APP_VERSION)  CI=0|1  ARGS=…  PYTHON_ROOT=…"

all: verify

# ---------------------------------------------------------------------------
# Build
# ---------------------------------------------------------------------------

build:
	$(CARGO) build $(CARGO_FLAGS) --all-targets

build-release:
	$(CARGO) build $(CARGO_FLAGS) --release --all-targets

check:
	$(CARGO) check $(CARGO_FLAGS) --all-targets
	$(CARGO) check $(CARGO_FLAGS) --bins --examples

## Lean library graph (OT / path-git consumers): no cli/mcp/tui features.
check-lib:
	$(CARGO) check --lib

# ---------------------------------------------------------------------------
# Test
# ---------------------------------------------------------------------------

## Default suite (`cargo test`).
test: test-offline

test-lib:
	$(CARGO) test $(CARGO_FLAGS) --lib -- --nocapture

test-offline:
	$(CARGO) test $(CARGO_FLAGS) -- --nocapture

## Live HTTP e2e (`--features live`, serial).
test-live:
	OT_SCREENER_LIVE=$(OT_SCREENER_LIVE) $(CARGO) test $(CARGO_FLAGS) --features live --test e2e_live -- --test-threads=1 --nocapture
	OT_SCREENER_LIVE=$(OT_SCREENER_LIVE) $(CARGO) test $(CARGO_FLAGS) --features live --test cli_live -- --test-threads=1 --nocapture

test-all: test-offline test-live

# ---------------------------------------------------------------------------
# Lint / format
# ---------------------------------------------------------------------------

CLIPPY_FLAGS := -D warnings -D clippy::all -D clippy::pedantic -D clippy::nursery

format:
	$(CARGO) fmt $(NIGHTLY_FLAGS)

format-check:
	$(CARGO) fmt $(NIGHTLY_FLAGS) -- --check

clippy:
	$(CARGO) clippy $(CARGO_FLAGS) --all-targets -- $(CLIPPY_FLAGS)
	$(CARGO) clippy $(CARGO_FLAGS) --all-targets --features live -- $(CLIPPY_FLAGS)

lint: format-check clippy

# ---------------------------------------------------------------------------
# Docs / examples / bins
# ---------------------------------------------------------------------------

## rustdoc → `docs/api-rust/`.
DOC_OUT ?= target/doc

doc:
	RUSTDOCFLAGS='-D warnings' $(CARGO) doc $(CARGO_FLAGS) --no-deps
	@test -d "$(DOC_OUT)" || (echo "missing $(DOC_OUT)"; exit 1)
	@rm -rf docs/api-rust
	@mkdir -p docs/api-rust
	@cp -a "$(DOC_OUT)/." docs/api-rust/
	@# cargo doc (Rust 1.97+) omits a root index.html; GitHub Pages would
	@# otherwise render README.md as the site landing page.
	@printf '%s\n' \
		'<!DOCTYPE html>' \
		'<html lang="en">' \
		'<head>' \
		'<meta charset="utf-8">' \
		'<meta http-equiv="refresh" content="0; url=ot_screener/index.html">' \
		'<title>ot-screener — Rust API docs</title>' \
		'<link rel="canonical" href="ot_screener/index.html">' \
		'<script>location.replace("ot_screener/index.html");</script>' \
		'</head>' \
		'<body><p><a href="ot_screener/index.html">ot-screener API documentation</a></p></body>' \
		'</html>' \
		> docs/api-rust/index.html
	@# Prevent Jekyll from rewriting rustdoc assets on GitHub Pages.
	@touch docs/api-rust/.nojekyll
	@printf '%s\n' \
		'# Rust API documentation (rustdoc)' \
		'' \
		'Open [`ot_screener/index.html`](ot_screener/index.html) (root [`index.html`](index.html) redirects there).' \
		> docs/api-rust/README.md
	@echo "docs/api-rust/ updated - open docs/api-rust/index.html"

doc-open: doc
	@xdg-open docs/api-rust/index.html 2>/dev/null \
		|| open docs/api-rust/index.html 2>/dev/null \
		|| echo "Open docs/api-rust/index.html in a browser"

doc-clean:
	rm -rf docs/api-rust
	mkdir -p docs/api-rust
	@printf '%s\n' \
		'# Rust API documentation (rustdoc)' \
		'' \
		'Run `make doc`, then open [`index.html`](index.html) (redirects to the crate docs).' \
		> docs/api-rust/README.md

example-manual:
	$(CARGO) run $(CARGO_FLAGS) --example manual_test

example-crypto:
	$(CARGO) run $(CARGO_FLAGS) --example example_crypto

## Default CLI (`ot-screener`). Pass args with `ARGS=…`; empty ARGS → `--help`.
run:
	$(CARGO) run $(CARGO_FLAGS) --bin ot-screener -- $(if $(strip $(ARGS)),$(ARGS),--help)

## MCP stdio binary (`ot-screener-mcp`).
run-mcp:
	$(CARGO) run $(CARGO_FLAGS) --bin ot-screener-mcp

## Ratatui TUI (`ot-screener-tui`). Pass args with `ARGS=…`; empty ARGS → `--help`.
run-tui:
	$(CARGO) run $(CARGO_FLAGS) --bin ot-screener-tui -- $(if $(strip $(ARGS)),$(ARGS),--help)

# ---------------------------------------------------------------------------
# Supply chain / catalog
# ---------------------------------------------------------------------------

## Requires cargo-llvm-cov + llvm-tools-preview. Writes coverage/lcov.info.
coverage:
	mkdir -p coverage
	RUSTUP_TOOLCHAIN=stable $(CARGO) llvm-cov --workspace --locked $(CARGO_FLAGS) --lcov \
		--ignore-filename-regex 'examples/' \
		--output-path coverage/lcov.info

coverage-summary:
	RUSTUP_TOOLCHAIN=stable $(CARGO) llvm-cov --workspace --locked $(CARGO_FLAGS) --summary-only \
		--ignore-filename-regex 'examples/'

coverage-html:
	mkdir -p coverage
	RUSTUP_TOOLCHAIN=stable $(CARGO) llvm-cov --workspace --locked $(CARGO_FLAGS) --html \
		--ignore-filename-regex 'examples/' \
		--output-dir coverage/html

tarpaulin:
	mkdir -p coverage/tarpaulin
	$(CARGO) tarpaulin --workspace --locked $(CARGO_FLAGS) \
		--exclude-files 'examples/*' \
		--out Html --out Xml --output-dir coverage/tarpaulin

machete:
	$(CARGO) machete

outdated:
	$(CARGO) outdated --workspace

FUZZ_TARGET ?=
FUZZ_TIME ?= 10

fuzz-build:
	@test -d fuzz || (echo "no fuzz/; skip or add a cargo-fuzz workspace"; exit 1)
	cargo +nightly fuzz build

fuzz:
	@test -n "$(FUZZ_TARGET)" || (echo "set FUZZ_TARGET=…"; exit 1)
	cargo +nightly fuzz run $(FUZZ_TARGET) -- -max_total_time=$(FUZZ_TIME)

geiger:
	$(CARGO) geiger --workspace || true

## Requires `cargo install cargo-audit`.
audit:
	$(CARGO) audit

## Requires `cargo install cargo-deny`.
deny:
	$(CARGO) deny check

ci: lint test doc audit deny

# ---------------------------------------------------------------------------
# Docker
# ---------------------------------------------------------------------------

COMPOSE_PROD ?= docker/docker-compose.prod.yml
COMPOSE_TEST ?= docker/docker-compose.test.yml

# Optional CI-provided OCI labels: one key=value pair per line.
OCI_LABEL_FILE ?=
APP_REVISION ?=
OCI_LOAD_LABELS = set --; \
	if [ -n "$(OCI_LABEL_FILE)" ]; then \
		if [ ! -r "$(OCI_LABEL_FILE)" ]; then echo "Cannot read OCI_LABEL_FILE" >&2; exit 1; fi; \
		while IFS= read -r label || [ -n "$$label" ]; do \
			[ -z "$$label" ] || set -- "$$@" --label "$$label"; \
		done < "$(OCI_LABEL_FILE)"; \
	fi;

docker-build:
	$(OCI_LOAD_LABELS) \
	DOCKER_BUILDKIT=$(DOCKER_BUILDKIT) docker build "$$@" \
		--network=host \
		--build-arg APP_VERSION=$(APP_VERSION) \
		--build-arg APP_REVISION=$(APP_REVISION) \
		-t $(HUB_IMAGE):$(TAG) \
		-t $(HUB_IMAGE):$(APP_VERSION) \
		-t $(GHCR_IMAGE):$(TAG) \
		-t $(GHCR_IMAGE):$(APP_VERSION) \
		-f $(DOCKERFILE) \
		.

docker-build-no-cache:
	$(OCI_LOAD_LABELS) \
	DOCKER_BUILDKIT=$(DOCKER_BUILDKIT) docker build "$$@" \
		--no-cache \
		--network=host \
		--build-arg APP_VERSION=$(APP_VERSION) \
		--build-arg APP_REVISION=$(APP_REVISION) \
		-t $(HUB_IMAGE):$(TAG) \
		-t $(HUB_IMAGE):$(APP_VERSION) \
		-t $(GHCR_IMAGE):$(TAG) \
		-t $(GHCR_IMAGE):$(APP_VERSION) \
		-f $(DOCKERFILE) \
		.

## Build once and tag :dev for Docker Hub and GHCR.
docker-build-dev:
	$(OCI_LOAD_LABELS) \
	DOCKER_BUILDKIT=$(DOCKER_BUILDKIT) docker build "$$@" \
		--network=host \
		--build-arg APP_VERSION=$(APP_VERSION) \
		--build-arg APP_REVISION=$(APP_REVISION) \
		-t ot-screener:dev \
		-t $(HUB_IMAGE):dev \
		-t $(GHCR_IMAGE):dev \
		-f $(DOCKERFILE) \
		.

docker-push-dev-hub:
	docker push $(HUB_IMAGE):dev

docker-push-dev-ghcr:
	docker push $(GHCR_IMAGE):dev

## Push :dev to Docker Hub and GHCR. CI uses split targets.
docker-push-dev:
	@if [ "$(CI)" = "1" ]; then \
		echo "Use docker-push-dev-hub and docker-push-dev-ghcr in CI"; \
		exit 1; \
	fi
	@echo "Logging in to Docker Hub..."; \
	docker login || { echo "Docker Hub login failed"; exit 1; }
	$(MAKE) docker-push-dev-hub
	@echo "Logging in to GHCR..."; \
	docker login ghcr.io || { echo "Skipping GHCR"; exit 0; }
	$(MAKE) docker-push-dev-ghcr

docker-push-release-hub:
	docker push $(HUB_IMAGE):$(APP_VERSION)
	docker push $(HUB_IMAGE):latest

docker-push-release-ghcr:
	docker tag $(HUB_IMAGE):$(APP_VERSION) $(GHCR_IMAGE):$(APP_VERSION)
	docker tag $(HUB_IMAGE):latest $(GHCR_IMAGE):latest
	docker push $(GHCR_IMAGE):$(APP_VERSION)
	docker push $(GHCR_IMAGE):latest

## Push release tags to both Docker Hub and GHCR.
docker-push-release: docker-push-release-hub docker-push-release-ghcr

## Hub-only push alias.
docker-push:
	docker push $(HUB_IMAGE):$(TAG)
	docker push $(HUB_IMAGE):$(APP_VERSION)

docker-run:
	docker compose -f $(COMPOSE_PROD) up -d --force-recreate

docker-run-test:
	docker compose -f $(COMPOSE_TEST) up --no-build --force-recreate

docker-stop:
	docker compose -f $(COMPOSE_PROD) stop

docker-inspect:
	@docker image inspect $(HUB_IMAGE):$(TAG) --format \
		'{{.RepoTags}} size={{.Size}} created={{.Created}}' 2>/dev/null \
		|| docker image inspect $(HUB_IMAGE):dev --format \
			'{{.RepoTags}} size={{.Size}} created={{.Created}}' 2>/dev/null \
		|| echo "Image not found - run make docker-build or make docker-build-dev"

# ---------------------------------------------------------------------------
# Version (Cargo.toml) helpers; release images via GitHub Release
# ---------------------------------------------------------------------------

version-show:
	@echo "Current version: $(APP_VERSION)"; \
	echo ""; \
	echo "Suggested GitHub Release tag:"; \
	echo "  v$(APP_VERSION)"; \
	echo ""; \
	echo "When creating a GitHub Release, use the Tag field (not only the title)."

version-bump-patch:
	@current="$(APP_VERSION)"; \
	new=$$(echo "$$current" | awk -F. '{print $$1"."$$2"."($$3+1)}'); \
	sed -i "s/^version = \"$$current\"/version = \"$$new\"/" Cargo.toml; \
	echo "Version bumped from $$current to $$new"

version-bump-minor:
	@current="$(APP_VERSION)"; \
	new=$$(echo "$$current" | awk -F. '{print $$1"."($$2+1)".0"}'); \
	sed -i "s/^version = \"$$current\"/version = \"$$new\"/" Cargo.toml; \
	echo "Version bumped from $$current to $$new"

version-bump-major:
	@current="$(APP_VERSION)"; \
	new=$$(echo "$$current" | awk -F. '{print ($$1+1)".0.0"}'); \
	sed -i "s/^version = \"$$current\"/version = \"$$new\"/" Cargo.toml; \
	echo "Version bumped from $$current to $$new"

version-set:
	@if [ -z "$(VERSION)" ]; then \
		echo "Usage: make version-set VERSION=x.y.z"; \
		exit 1; \
	fi; \
	current="$(APP_VERSION)"; \
	sed -i "s/^version = \"$$current\"/version = \"$(VERSION)\"/" Cargo.toml; \
	echo "Version set from $$current to $(VERSION)"

# ---------------------------------------------------------------------------
# Verify / clean
# ---------------------------------------------------------------------------

## format-check + clippy + lean lib check + default test suite.
verify: format-check clippy check-lib test-offline
	@echo "verify OK"

clean:
	$(CARGO) clean
