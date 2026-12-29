# Example: crypto

Runnable example in the repo:

```bash
cargo run --example example_crypto
```

Runs offline against `tests/fixtures/sample_crypto.json` via `FileSource` by default, or queries your configured `OT_SCREENER_ENDPOINT` when set in the environment.

## What it demonstrates

1. **`crypto_price` preset** - name, price, change %
2. **Technical filter** - RSI above a threshold via `where_condition`
3. Terminal printing with `util::format_value`

Offline companion: `cargo run --example manual_test` (util / presets / display, no HTTP).

Coverage map: [MANUAL_TEST_PLAN.md](../MANUAL_TEST_PLAN.md).
