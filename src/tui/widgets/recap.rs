//! Annual recap prompt for the Overview terminal view.

use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Widget},
};

use crate::{services::recap::RecapSummary, tui::theme::Theme};

pub(crate) const COMMAND: &str = "npx toktrack@latest recap";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CopyStatus {
    #[default]
    Idle,
    Copied,
    Failed,
}

const FULL_WIDTH: u16 = 66;
const FULL_HEIGHT: u16 = 18;
const MIN_WIDTH: u16 = 52;
const MIN_HEIGHT: u16 = 14;

pub(crate) fn can_show_modal(width: u16, height: u16) -> bool {
    width >= MIN_WIDTH && height >= MIN_HEIGHT
}

pub(crate) fn can_show_footer(width: u16, height: u16) -> bool {
    can_show_modal(width, height)
}

struct Palette {
    panel: Color,
    border: Color,
    bar: Color,
    cyan: Color,
    pale: Color,
    glyph: [Color; 5],
}

impl Palette {
    fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self {
                panel: Color::Rgb(13, 19, 25),
                border: Color::Rgb(52, 153, 153),
                bar: Color::Rgb(27, 43, 51),
                cyan: Color::Rgb(125, 243, 222),
                pale: Color::Rgb(176, 191, 204),
                glyph: [
                    Color::Rgb(183, 255, 241),
                    Color::Rgb(140, 248, 231),
                    Color::Rgb(103, 236, 223),
                    Color::Rgb(82, 218, 218),
                    Color::Rgb(56, 196, 207),
                ],
            },
            Theme::Light => Self {
                panel: Color::Rgb(246, 251, 251),
                border: Color::Rgb(38, 119, 125),
                bar: Color::Rgb(220, 235, 238),
                cyan: Color::Rgb(9, 108, 117),
                pale: Color::Rgb(73, 88, 98),
                glyph: [
                    Color::Rgb(17, 120, 135),
                    Color::Rgb(15, 112, 129),
                    Color::Rgb(12, 103, 123),
                    Color::Rgb(10, 94, 116),
                    Color::Rgb(8, 84, 109),
                ],
            },
        }
    }
}

fn span(text: impl Into<String>, color: Color, bold: bool) -> Span<'static> {
    let style = Style::default().fg(color);
    Span::styled(
        text.into(),
        if bold {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        },
    )
}

fn center(buf: &mut Buffer, rect: Rect, row: u16, spans: Vec<Span<'static>>) {
    if row >= rect.height {
        return;
    }
    let line = Line::from(spans);
    let width = line.width();
    if width > rect.width as usize {
        return;
    }
    let x = rect.x + (rect.width - width as u16) / 2;
    buf.set_line(x, rect.y + row, &line, width as u16);
}

fn glyph(c: char) -> Option<(u16, [u8; 10])> {
    Some(match c {
        '0' => (7, [62, 127, 99, 99, 99, 99, 99, 99, 127, 62]),
        '1' => (6, [12, 28, 60, 12, 12, 12, 12, 12, 63, 63]),
        '2' => (7, [62, 127, 99, 3, 7, 30, 60, 112, 127, 127]),
        '3' => (7, [126, 127, 3, 3, 62, 62, 3, 3, 127, 126]),
        '4' => (7, [6, 14, 30, 54, 102, 102, 127, 127, 6, 6]),
        '5' => (7, [127, 127, 96, 96, 126, 127, 3, 99, 127, 62]),
        '6' => (7, [30, 62, 96, 96, 126, 127, 99, 99, 127, 62]),
        '7' => (7, [127, 127, 3, 6, 6, 12, 12, 24, 24, 24]),
        '8' => (7, [62, 127, 99, 99, 62, 62, 99, 99, 127, 62]),
        '9' => (7, [62, 127, 99, 99, 127, 63, 3, 3, 62, 60]),
        '.' => (2, [0, 0, 0, 0, 0, 0, 0, 0, 3, 3]),
        ',' => (2, [0, 0, 0, 0, 0, 0, 0, 3, 3, 2]),
        'K' => (7, [99, 99, 102, 108, 120, 120, 108, 102, 99, 99]),
        'M' => (7, [99, 119, 127, 127, 107, 99, 99, 99, 99, 99]),
        'B' => (7, [126, 127, 99, 99, 126, 126, 99, 99, 127, 126]),
        'T' => (7, [127, 127, 12, 12, 12, 12, 12, 12, 12, 12]),
        _ => return None,
    })
}

fn render_digits(buf: &mut Buffer, rect: Rect, value: &str, palette: &Palette) -> bool {
    let Some(cells) = value.chars().map(glyph).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let width =
        cells.iter().map(|(w, _)| *w as usize).sum::<usize>() + cells.len().saturating_sub(1);
    if width > rect.width.saturating_sub(14) as usize {
        return false;
    }
    let mut left = rect.x + (rect.width - width as u16) / 2;
    for (glyph_width, bits) in cells {
        for y in 0..5usize {
            for x in 0..glyph_width {
                let mask = 1 << (glyph_width - 1 - x);
                let symbol = match (bits[y * 2] & mask != 0, bits[y * 2 + 1] & mask != 0) {
                    (true, true) => "█",
                    (true, false) => "▀",
                    (false, true) => "▄",
                    _ => continue,
                };
                buf.set_string(
                    left + x,
                    rect.y + 2 + y as u16,
                    symbol,
                    Style::default().fg(palette.glyph[y]),
                );
            }
        }
        left += glyph_width + 1;
    }
    true
}

fn dim(area: Rect, buf: &mut Buffer, theme: Theme) {
    let (fg, bg) = match theme {
        Theme::Dark => (Color::DarkGray, Color::Black),
        Theme::Light => (Color::Gray, Color::Rgb(230, 236, 239)),
    };
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            if let Some(cell) = buf.cell_mut(Position { x, y }) {
                cell.set_fg(fg).set_bg(bg);
            }
        }
    }
}

fn render_cost(
    buf: &mut Buffer,
    rect: Rect,
    theme: Theme,
    palette: &Palette,
    partial: bool,
    cost: Option<&str>,
    full: bool,
) {
    let row = if full { 9 } else { 3 };
    let Some(value) = cost else {
        center(
            buf,
            rect,
            row,
            vec![span("Estimated API cost unavailable", palette.pale, false)],
        );
        return;
    };
    let caption = if partial {
        "Estimated API cost (partial)"
    } else {
        "Estimated API cost (priced usage)"
    };
    if caption.len() + 2 + value.len() <= rect.width.saturating_sub(2) as usize {
        center(
            buf,
            rect,
            row,
            vec![
                span(caption, palette.pale, false),
                span("  ", theme.muted(), false),
                span(value, theme.cost(), true),
            ],
        );
    } else {
        center(buf, rect, row, vec![span(caption, palette.pale, false)]);
        center(buf, rect, row + 1, vec![span(value, theme.cost(), true)]);
    }
}

fn render_pitch(buf: &mut Buffer, rect: Rect, row: u16, theme: Theme, palette: &Palette) {
    center(
        buf,
        rect,
        row,
        vec![
            span("Turn your year into a ", palette.pale, false),
            span("15-second video", theme.date(), true),
            span(".", palette.pale, false),
        ],
    );
}

pub(crate) fn render_modal(
    area: Rect,
    buf: &mut Buffer,
    theme: Theme,
    recap: &RecapSummary,
    status: CopyStatus,
) {
    if !can_show_modal(area.width, area.height) {
        return;
    }
    let full = area.width >= FULL_WIDTH && area.height >= FULL_HEIGHT;
    let width = if full { FULL_WIDTH } else { area.width.min(60) };
    let height = if full { FULL_HEIGHT } else { MIN_HEIGHT };
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let palette = Palette::for_theme(theme);
    dim(area, buf, theme);
    Clear.render(rect, buf);
    Block::default()
        .title(Line::from(vec![
            span("  toktrack ", theme.text(), true),
            span(" / ", theme.muted(), false),
            span(format!(" {} RECAP  ", recap.year), theme.date(), true),
        ]))
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .style(Style::default().bg(palette.panel))
        .border_style(Style::default().fg(palette.border))
        .render(rect, buf);

    let tokens = recap.tokens_label();
    let cost = recap.cost_label();
    if full {
        if !render_digits(buf, rect, &tokens, &palette) {
            center(buf, rect, 4, vec![span(tokens.clone(), palette.cyan, true)]);
        }
        for (x, y, symbol, color) in [
            (3, 2, "·", theme.muted()),
            (5, 4, "✦", theme.date()),
            (3, 6, "+", theme.accent()),
            (61, 2, "+", theme.accent()),
            (62, 5, "✦", theme.cost()),
            (59, 6, "·", theme.muted()),
        ] {
            buf.set_string(
                rect.x + x,
                rect.y + y,
                symbol,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            );
        }
        center(buf, rect, 8, vec![span("total tokens", theme.text(), true)]);
        render_cost(
            buf,
            rect,
            theme,
            &palette,
            recap.partial,
            cost.as_deref(),
            true,
        );
        render_pitch(buf, rect, 11, theme, &palette);
        let command = Line::from(vec![
            Span::styled(
                "  $ ",
                Style::default()
                    .fg(palette.cyan)
                    .bg(palette.bar)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{COMMAND}   "),
                Style::default().fg(theme.text()).bg(palette.bar),
            ),
            span("  ", palette.panel, false),
            copy_button(status, theme, &palette),
        ]);
        center(buf, rect, 13, command.spans);
        center(
            buf,
            rect,
            14,
            vec![span(
                copy_hint(status),
                if status == CopyStatus::Idle {
                    theme.muted()
                } else if status == CopyStatus::Copied {
                    theme.bar()
                } else {
                    theme.error()
                },
                false,
            )],
        );
        center(
            buf,
            rect,
            16,
            vec![
                span("[Esc]", theme.text(), true),
                span(" Close", palette.pale, false),
                span("      ", theme.muted(), false),
                span("[x]", theme.text(), true),
                span(format!(" Hide for {}", recap.year), palette.pale, false),
            ],
        );
    } else {
        center(
            buf,
            rect,
            2,
            vec![
                span(tokens, palette.cyan, true),
                span(" total tokens", palette.pale, false),
            ],
        );
        render_cost(
            buf,
            rect,
            theme,
            &palette,
            recap.partial,
            cost.as_deref(),
            false,
        );
        render_pitch(buf, rect, 5, theme, &palette);
        center(
            buf,
            rect,
            7,
            vec![
                span("$ ", palette.cyan, true),
                span(COMMAND, theme.text(), false),
            ],
        );
        center(buf, rect, 8, vec![copy_button(status, theme, &palette)]);
        center(
            buf,
            rect,
            9,
            vec![span(
                copy_hint(status),
                if status == CopyStatus::Failed {
                    theme.error()
                } else {
                    palette.pale
                },
                false,
            )],
        );
        center(buf, rect, 11, vec![span("[Esc] Close", theme.text(), true)]);
        center(
            buf,
            rect,
            12,
            vec![span(
                format!("[x] Hide for {}", recap.year),
                theme.text(),
                true,
            )],
        );
    }
}

fn copy_button(status: CopyStatus, theme: Theme, palette: &Palette) -> Span<'static> {
    let (text, bg) = match status {
        CopyStatus::Idle => ("  [c] Copy command  ", palette.cyan),
        CopyStatus::Copied => ("      ✓ Copied      ", theme.bar()),
        CopyStatus::Failed => ("  [c] Copy failed   ", theme.error()),
    };
    Span::styled(
        text,
        Style::default()
            .fg(if theme == Theme::Dark {
                Color::Black
            } else {
                Color::White
            })
            .bg(bg)
            .add_modifier(Modifier::BOLD),
    )
}

fn copy_hint(status: CopyStatus) -> &'static str {
    match status {
        CopyStatus::Idle => "Runs locally. No uploads.",
        CopyStatus::Copied => "Paste in your shell to save the MP4.",
        CopyStatus::Failed => "Copy failed. Run the command in your shell.",
    }
}

pub(crate) fn render_footer(
    area: Rect,
    buf: &mut Buffer,
    theme: Theme,
    recap: &RecapSummary,
    status: CopyStatus,
) {
    if !can_show_footer(area.width, area.height) {
        return;
    }
    let (label, command) = if area.width >= 80 {
        (format!("[v] {} recap    ", recap.year), true)
    } else {
        (format!("[v] {} recap   ", recap.year), false)
    };
    let mut spans = vec![
        span("  ✦ ", theme.date(), true),
        span(label, theme.date(), true),
    ];
    if command {
        spans.push(span(COMMAND, theme.accent(), true));
        spans.push(span("   ", theme.muted(), false));
    }
    match status {
        CopyStatus::Idle => {
            spans.push(span("[c]", theme.accent(), true));
            spans.push(span(" Copy", theme.text(), false));
        }
        CopyStatus::Copied => spans.push(span("✓ Copied", theme.bar(), true)),
        CopyStatus::Failed => spans.push(span("[c] Copy failed", theme.error(), true)),
    }
    spans.push(span("   ", theme.muted(), false));
    spans.push(span("[x]", theme.accent(), true));
    spans.push(span(" Hide  ", theme.text(), false));
    let line = Line::from(spans);
    if line.width() <= area.width as usize {
        let x = area.x + (area.width - line.width() as u16) / 2;
        buf.set_line(x, area.bottom() - 2, &line, line.width() as u16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recap(tokens: u64, cost_usd: Option<f64>, partial: bool) -> RecapSummary {
        RecapSummary {
            year: 2026,
            tokens,
            cost_usd,
            partial,
        }
    }

    fn rows(buf: &Buffer) -> Vec<String> {
        (buf.area.y..buf.area.bottom())
            .map(|y| {
                (buf.area.x..buf.area.right())
                    .map(|x| buf[(x, y)].symbol())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn launch_modal_centers_annual_total_and_shows_one_local_command() {
        for (width, height) in [(80, 24), (120, 28)] {
            let area = Rect::new(0, 0, width, height);
            let mut buf = Buffer::empty(area);
            render_modal(
                area,
                &mut buf,
                Theme::Dark,
                &recap(177_720_000_000, Some(104_000.0), true),
                CopyStatus::Idle,
            );
            let lines = rows(&buf);
            let text = lines.join("\n");
            for expected in [
                "toktrack",
                "2026 RECAP",
                "total tokens",
                "Estimated API cost (partial)",
                "~$104K",
                "Turn your year into a 15-second video.",
                "[c] Copy command",
                "Runs locally. No uploads.",
                "[Esc] Close",
                "[x] Hide for 2026",
            ] {
                assert!(
                    text.contains(expected),
                    "missing {expected} at {width}x{height}"
                );
            }
            assert_eq!(text.matches(COMMAND).count(), 1);
            assert!(text.contains("█") || text.contains("▄") || text.contains("▀"));
            let top = lines
                .iter()
                .position(|line| line.contains("2026 RECAP"))
                .unwrap();
            let bottom = lines.iter().rposition(|line| line.contains('└')).unwrap();
            assert_eq!(top, height as usize - bottom - 1);
        }
    }

    #[test]
    fn footer_uses_only_separator_row_and_preserves_hotkeys() {
        for width in [52, 80, 120] {
            let area = Rect::new(0, 0, width, 24);
            let mut buf = Buffer::empty(area);
            buf.set_string(0, 22, "─".repeat(width as usize), Style::default());
            buf.set_string(0, 23, "Tab: Switch view  ?: Help", Style::default());
            let original = rows(&buf);
            render_footer(
                area,
                &mut buf,
                Theme::Dark,
                &recap(177_720_000_000, Some(1.0), true),
                CopyStatus::Idle,
            );
            let after = rows(&buf);
            for y in 0..24 {
                if y != 22 {
                    assert_eq!(after[y], original[y], "row {y} at width {width}");
                }
            }
            for expected in ["[v]", "[c]", "[x]"] {
                assert!(
                    after[22].contains(expected),
                    "missing {expected} at width {width}"
                );
            }
            if width >= 80 {
                assert!(after[22].contains(COMMAND));
            }
        }
    }

    #[test]
    fn compact_modal_and_too_small_viewports_do_not_clip_or_panic() {
        for (width, height) in [(52, 14), (60, 17)] {
            let area = Rect::new(0, 0, width, height);
            let mut buf = Buffer::empty(area);
            render_modal(
                area,
                &mut buf,
                Theme::Dark,
                &recap(42, None, false),
                CopyStatus::Idle,
            );
            let text = rows(&buf).join("\n");
            assert!(text.contains("42"));
            assert!(text.contains(COMMAND));
            assert!(text.contains("[Esc] Close"));
            assert!(text.contains("Estimated API cost unavailable"));
            assert!(!text.contains("~$"));
        }
        for (width, height) in [(51, 24), (80, 13), (0, 0)] {
            let area = Rect::new(0, 0, width, height);
            let mut buf = Buffer::empty(area);
            let before = buf.clone();
            assert!(!can_show_modal(width, height));
            render_modal(
                area,
                &mut buf,
                Theme::Dark,
                &recap(42, None, false),
                CopyStatus::Idle,
            );
            assert_eq!(buf, before);
        }
    }

    #[test]
    fn varied_token_magnitudes_and_giant_total_remain_visible() {
        for (tokens, label, pixel) in [
            (7, "7", true),
            (7_500, "7,500", true),
            (75_000, "75K", true),
            (7_500_000, "7.5M", true),
            (7_500_000_000, "7.5B", true),
            (7_500_000_000_000, "7.5T", true),
            (u64::MAX, "18446744.07T", false),
        ] {
            let area = Rect::new(0, 0, 80, 24);
            let mut buf = Buffer::empty(area);
            let summary = recap(tokens, Some(1.0), false);
            render_modal(area, &mut buf, Theme::Dark, &summary, CopyStatus::Idle);
            let text = rows(&buf).join("\n");
            assert!(text.contains("total tokens"));
            assert!(text.contains(COMMAND));
            assert!(text.contains("Estimated API cost (priced usage)"));
            assert!(text.contains("~$1.00"));
            if pixel {
                assert!(text.contains('█'), "missing pixel glyph for {label}");
            } else {
                assert!(text.contains(label), "missing fallback label {label}");
            }
        }
    }

    #[test]
    fn copy_feedback_and_light_theme_are_visible() {
        let area = Rect::new(0, 0, 80, 24);
        let summary = recap(177_720_000_000, None, true);
        for (status, expected) in [
            (CopyStatus::Copied, "Copied"),
            (CopyStatus::Failed, "Copy failed"),
        ] {
            let mut buf = Buffer::empty(area);
            render_modal(area, &mut buf, Theme::Light, &summary, status);
            assert!(rows(&buf).join("\n").contains(expected));
            assert_eq!(buf[(8, 4)].bg, Color::Rgb(246, 251, 251));
            let mut footer = Buffer::empty(area);
            render_footer(area, &mut footer, Theme::Light, &summary, status);
            assert!(rows(&footer)[22].contains(expected));
        }
    }
}
