# Docker image (CLI, TUI, MCP)

Size-optimized multi-stage build → `gcr.io/distroless/cc-debian13:nonroot` (Debian 13 / trixie family; no apt, perl, or shell).

| Item | Value |
| --- | --- |
| Binaries | `ot-screener`, `ot-screener-mcp`, `ot-screener-tui`, `ot-screener-entrypoint` |
| Entrypoint | `/usr/local/bin/ot-screener-entrypoint` |
| Builder | `rust:slim-trixie` |
| MCP (Docker) | Streamable HTTP on **6790** (`/mcp`) |
| MCP (local) | `ot-screener-mcp` stdio by default |
| TLS | rustls + CA bundle copied into the image (no OpenSSL package) |
| Compose | `docker-compose.prod.yml` / `docker-compose.test.yml` |

## Where to pull images (public)

| Registry | Image | Packages page |
| --- | --- | --- |
| Docker Hub | `interchouette/ot-screener` | [hub.docker.com/r/interchouette/ot-screener](https://hub.docker.com/r/interchouette/ot-screener) |
| GHCR | `ghcr.io/open-trading-ai/ot-screener` | [open-trading-ai packages](https://github.com/orgs/open-trading-ai/packages) |
| GHCR (OpenTradingAI account mirror) | `ghcr.io/<lowercased GHCR_USERNAME_OT>/ot-screener` | GitHub packages of the account set by `GHCR_USERNAME_OT` |
| GHCR (personal mirror) | `ghcr.io/<lowercased GHCR_USERNAME>/ot-screener` | GitHub packages of the account set by `GHCR_USERNAME` |

GitHub Actions publishes independently to Docker Hub `interchouette/ot-screener`, the organization GHCR image `ghcr.io/open-trading-ai/ot-screener`, and optional OpenTradingAI and personal GHCR mirrors. The organization image is published with the workflow's built-in `GITHUB_TOKEN`; each other destination is published only when its credentials are configured.


```bash
docker pull ghcr.io/open-trading-ai/ot-screener:dev
docker pull interchouette/ot-screener:dev
```

## Run modes

```bash
IMAGE=ghcr.io/open-trading-ai/ot-screener:dev

# MCP alone (Streamable HTTP on :6790)
docker run -d -p 6790:6790 "$IMAGE"

# TUI + MCP (default when attached with a TTY)
docker run -it -p 6790:6790 "$IMAGE"

# TUI only
docker run -it -p 6790:6790 -e ENABLE_MCP=0 "$IMAGE"

# Interactive CLI + MCP (no subcommand → prompt until quit / exit)
docker run -it -p 6790:6790 "$IMAGE" ot-screener

# Interactive CLI only
docker run -it --rm -e ENABLE_MCP=0 "$IMAGE" ot-screener

# One-shot CLI (print and exit; MCP not started)
docker run --rm "$IMAGE" ot-screener --help
docker run --rm "$IMAGE" ot-screener payload crypto --limit 2
```

| Env | Default | Meaning |
| --- | --- | --- |
| `ENABLE_MCP` | `1` | Start MCP HTTP beside long-lived TUI / interactive CLI; ignored for one-shot CLI |
| `OT_SCREENER_MCP_ADDR` | `0.0.0.0:6790` | Bind address for MCP HTTP |

AI clients that support Streamable HTTP can use `http://localhost:6790/mcp` when the port is published. Local Cursor setups can keep spawning `ot-screener-mcp` on **stdio**.

## Tags

| Tag | Who pushes | When |
| --- | --- | --- |
| `:dev` | Local `make` or Actions `workflow_dispatch` (“CI/CD Image dev”) | On demand |
| `:X.Y.Z` | GitHub Actions on **Release** | Tag `vX.Y.Z` must match `Cargo.toml` |
| `:latest` | Same release workflow | Moves with each release |

## Release images and binaries

| Piece | Status |
| --- | --- |
| CI (audit, lint, test, artifacts, rustdoc pages) | Live on `dev` |
| `:dev` image push (Hub + GHCR) | Live |
| Versioned release images `:X.Y.Z` + `:latest` | Cut with GitHub Release tag `vX.Y.Z` (= `Cargo.toml`) |
| Release binaries (`ot-screener`, `ot-screener-mcp`, `ot-screener-tui`) | Attached on that Release |

First product release: tag **`v1.0.0`** when `Cargo.toml` is `1.0.0` (see [`CHANGELOG.md`](../docs/CHANGELOG.md)).

To cut a release:

1. `make version-show` (or bump with `make version-bump-patch` etc.)
2. Merge version / changelog to `dev` if needed
3. Create a GitHub Release with tag **`v$(APP_VERSION)`** (must equal `Cargo.toml`)
4. Workflow pushes tags to all configured registries and attaches Linux binaries

## Local build / push `:dev`

```bash
make docker-build-dev
make docker-push-dev
```

## Other make targets

```bash
make docker-build
make docker-run
make docker-run-test
make docker-stop
make docker-build-no-cache
make docker-inspect
make version-show
```

## Secrets (repo secrets)

| Secret | Use |
| --- | --- |
| `DOCKER_USERNAME` / `DOCKER_PASSWORD` | Docker Hub (`interchouette/ot-screener`) |
| `GHCR_USERNAME` / `GHCR_PAT` | Personal GHCR mirror (`ghcr.io/<lowercased GHCR_USERNAME>/ot-screener`) |
| `GHCR_USERNAME_OT` / `GHCR_PAT_OT` | OpenTradingAI account GHCR mirror (`ghcr.io/<lowercased GHCR_USERNAME_OT>/ot-screener`) |
| `GITHUB_TOKEN` (built-in, `packages: write`) | Organization GHCR (`ghcr.io/open-trading-ai/ot-screener`); no secret to configure |

## Notes

- Binaries are stripped; release profile uses `lto`, `codegen-units=1`, `opt-level=s`, `panic=abort`.
- Runtime: distroless `cc-debian13` + non-root; entrypoint is a Rust binary (no `/bin/sh`).
- Default TUI launch (no args + TTY): `ot-screener-tui crypto --limit 25`.
