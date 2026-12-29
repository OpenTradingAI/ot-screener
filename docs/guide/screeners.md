# Screeners

Six typed wrappers around [`Screener`](../api-rust/ot-screener/core/struct.Screener.html), each setting subtype URL, default fields, and sort/misc defaults.

| Type    | Module                      | Scanner subtype   |
| ------- | --------------------------- | ----------------- |
| Stock   | `ot_screener::core::stock`   | `global` (stocks) |
| Crypto  | `ot_screener::core::crypto`  | `crypto`          |
| Forex   | `ot_screener::core::forex`   | `forex`           |
| Bond    | `ot_screener::core::bond`    | `bond`            |
| Futures | `ot_screener::core::futures` | `futures`         |
| Coin    | `ot_screener::core::coin`    | `coin`            |

## Pattern

```rust
use ot_screener::core::stock::StockScreener;
use ot_screener::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let mut screener = StockScreener::new();
    screener.set_range(0, 25);
    let rows = screener.get().await?;
    Ok(())
}
```

Use `inner_mut()` for advanced builder methods not re-exported on the wrapper.

## Low-level builder

```rust
use ot_screener::core::Screener;

let mut screener = Screener::new("crypto");
screener.set_range(0, 10);
let payload = screener.build_payload()?;
```
