# MCP server (`ot-screener-mcp`)

`ot-screener-mcp` exposes screener discovery and query helpers over the
[Model Context Protocol](https://modelcontextprotocol.io/). Same field catalog
and scanner clients as the library and CLI.

## Transports

| Mode | How | Typical use |
| ---- | --- | ----------- |
| **stdio** (default) | `ot-screener-mcp` or `make run-mcp` | Local MCP clients |
| **Streamable HTTP** | `ot-screener-mcp --http` | Network clients; Docker default |

```bash
ot-screener-mcp --help
ot-screener-mcp                          # stdio
ot-screener-mcp --http                   # 0.0.0.0:6790
ot-screener-mcp --http --listen 127.0.0.1:6790

make run-mcp
cargo run --features apps --bin ot-screener-mcp
```

HTTP listen address also accepts `OT_SCREENER_MCP_ADDR`.

## Docker

The image runs MCP over **HTTP on port 6790** (not stdio). See
[`docker/README.md`](../../docker/README.md).

```bash
docker run -d -p 6790:6790 ghcr.io/open-trading-ai/ot-screener:dev
```

## Tools (summary)

- Discovery: `discover_fields`, catalog helpers (`list_markets`, `list_sectors`, …)
- Queries: `custom_query`, `search_stocks` / `search_crypto` / `search_forex`, `get_top_movers`
- Presets / payload: `list_presets`, `get_preset`, `build_payload`

Exact tool names and arguments: `ot-screener-mcp --help` and the MCP client’s tool list after connect.

## Related

- [TUI](tui.md) - interactive Builder / Results
- [Filtering](filtering.md) - operators and conditions
- [Installation](../getting-started/installation.md)
