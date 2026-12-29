// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Map [`CellTone`] to Ratatui colors (standard semantic sRGB palette).

use ratatui::style::Color;

use crate::beautify::CellTone;

/// Ratatui foreground color for a beautify tone.
#[must_use]
pub const fn tone_color(tone: CellTone) -> Color {
    let (r, g, b) = tone.rgb();
    Color::Rgb(r, g, b)
}
