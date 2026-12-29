# Examples

## Scan to webhook

Example idea by Michael Benjamin (Nyria).

[`scan_to_webhook.rs`](scan_to_webhook.rs) runs a single crypto scan for several pairs on one
exchange. It filters on `exchange`, a list of `name` values and `change > MIN_CHANGE`, then sends
one JSON message, `{"message": "BUY BTCUSDT"}`, per matching pair.

Configure your data source in `ot-screener.toml` or `OT_SCREENER_ENDPOINT` (see the
[main README](../docs/README.md#configuring-an-http-endpoint-locally)), then run from the
repository root:

```bash
# Dry run (default): prints the messages without sending anything or changing state
cargo run --example scan_to_webhook

# Try a dry run that matches more pairs
MIN_CHANGE=-100 cargo run --example scan_to_webhook

# Actually send
cargo run --example scan_to_webhook -- --send
```

| Variable | Default | Meaning |
| --- | --- | --- |
| `WEBHOOK_URL` | `https://api.nyria.io/v1/alerts` | HTTP endpoint receiving the POST |
| `WEBHOOK_TOKEN` | unset | Optional bearer token |
| `SYMBOLS` | `BTCUSDT,ETHUSDT,SOLUSDT` | Comma-separated pairs |
| `EXCHANGE` | `BINANCE` | Exchange to scan |
| `MIN_CHANGE` | `3.0` | Match when the percentage change is strictly greater |
| `MESSAGE` | `BUY {symbol}` | Message template; `{symbol}` is replaced by the pair |
| `STATE_FILE` | `./scan-to-webhook-state.json` | Dedupe state (relative to the current directory) |
| `SEND` | unset | Set to `1` to send, as an alternative to `--send` |

### Nyria

1. Create a strategy in Nyria and add the pairs you want to scan.
2. Add a paper bot to the strategy, so the first messages create simulated trades only.
3. Copy the strategy token from the strategy's Integration tab into `WEBHOOK_TOKEN`. See the
   [Nyria REST API documentation](https://docs.nyria.io/rest-api).

```bash
export WEBHOOK_TOKEN="your-strategy-token"
cargo run --example scan_to_webhook          # review the output first
cargo run --example scan_to_webhook -- --send
```

The program prints the HTTP status and response body, which for Nyria includes the order id.
It works with any webhook that accepts `{"message": ...}`: set `WEBHOOK_URL`, and set
`WEBHOOK_TOKEN` only if that webhook requires a bearer token.

### Scheduling and duplicates

Each pair on an exchange is sent at most once per UTC day (reset at 00:00 UTC), even if it stays
above the threshold or moves back and forth across it. Only successful (2xx) sends are recorded,
immediately after each response. Dry runs read the state but do not modify it. A corrupt state
file stops the program rather than risking duplicate trades.

Failed sends are not retried automatically and make the program exit with an error. After a
timeout, check the receiver before running again, because the message may have been processed.
Use a separate state file for each independent strategy or destination, and use an absolute
`STATE_FILE` path in cron. Do not run overlapping instances that share a state file.
