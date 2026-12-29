# Changelog

All notable changes to OT Screener are documented in this file.

## [Unreleased]

### Added

- `scan_to_webhook` example: scan several crypto pairs once and notify a webhook, with daily deduplication and dry run by default. Example idea by Michael Benjamin (Nyria).

### Fixed

- Docker entrypoint no longer starts the MCP sidecar for TUI help or version flags.

## [0.1.0] - 2026-12-29

### Added

- Initial release of OT Screener (`ot-screener` library, CLI, MCP server, and Ratatui TUI).
- Pluggable `DataSource` trait with `HttpSource` (runtime-configured endpoint, path template, headers, timeout) and `FileSource` (local CSV/JSON fixtures).
- Runtime configuration via `ot-screener.toml`, `OT_SCREENER_*` environment variables, and CLI flags.
- Runtime-loaded JSON field catalog with a minimal built-in neutral catalog and sample fixtures.
- Generic filter/sort engine, technical analysis helpers, and terminal/table formatting.
