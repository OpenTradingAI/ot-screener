# Examples

## Scan to webhook

Example idea by Michael Benjamin (Nyria).

`scan_to_webhook.rs` uses the library's `webhook` module to run a single crypto scan for several
pairs on one exchange: `exchange` equals `EXCHANGE`, `name` is in the `SYMBOLS` list, and
`change` is greater than `MIN_CHANGE`. It then previews or sends one JSON message per matching pair.

Configure the scanner and webhook in `.env` (see [`.env.example`](../.env.example) and the
[main README](../docs/README.md#configuring-an-http-endpoint-locally)), then run from the
repository root. There is no default webhook URL.

```bash
# Dry run (default)
cargo run --features webhook --example scan_to_webhook

# Try a dry run that matches more pairs
MIN_CHANGE=-100 cargo run --features webhook --example scan_to_webhook

# Actually send
cargo run --features webhook --example scan_to_webhook -- --send

# Or use the CLI directly
ot-screener scan crypto --preset crypto_price \
  --filter 'exchange:equal:BINANCE' \
  --filter 'name:in_range:["BTCUSDT","ETHUSDT","SOLUSDT"]' \
  --filter 'change:greater:3' \
  --webhook
```

| Variable | Default | Meaning |
| --- | --- | --- |
| `SYMBOLS` | `BTCUSDT,ETHUSDT,SOLUSDT` | Comma-separated pairs |
| `EXCHANGE` | `BINANCE` | Exchange to scan |
| `MIN_CHANGE` | `3.0` | Match when the percentage change is strictly greater |
| `SEND` | unset | Set to `1` to send, as an alternative to `--send` |
| `OT_SCREENER_WEBHOOK_URL` | unset, required | HTTP endpoint receiving the POST |
| `OT_SCREENER_WEBHOOK_TOKEN` | unset | Optional bearer token |
| `OT_SCREENER_WEBHOOK_MESSAGE` | `Alert: {ticker}` | Message template |
| `OT_SCREENER_WEBHOOK_STATE_FILE` | `./ot-screener-webhook-state.json` | Dedupe state |
| `OT_SCREENER_WEBHOOK_TIMEOUT` | `15` | Request timeout in seconds |

### Nyria

1. Create a strategy in Nyria and add the pairs you want to scan.
2. Add a paper bot to the strategy, so the first messages create simulated trades only.
3. Copy the strategy token from the strategy's Integration tab. See the
   [Nyria REST API documentation](https://docs.nyria.io/rest-api).

Add these lines to `.env`:

```dotenv
OT_SCREENER_WEBHOOK_URL=https://api.nyria.io/v1/alerts
OT_SCREENER_WEBHOOK_TOKEN=your-strategy-token
OT_SCREENER_WEBHOOK_MESSAGE='BUY {symbol}'
```

Run the dry run first, then add `--send`. Nyria's response includes the order id.
The same feature works with any webhook that accepts `{"message": ...}`.

### Duplicates

Each instrument is sent at most once per UTC day (reset at 00:00 UTC). Only successful (2xx)
sends are recorded. Dry runs do not modify the state file. Failed sends are not retried
automatically; after a timeout, check the receiver before running again. Use an absolute
`OT_SCREENER_WEBHOOK_STATE_FILE` path in cron and a separate file for each destination.
