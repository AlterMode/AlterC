// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometry and text math for the floating host.
//!
//! Everything in this module works in logical screen pixels. The OS layer in
//! `main.rs` converts a window rectangle to physical pixels at the window
//! boundary (`x * scale`, `y * scale`) and leaves This module platform-neutral,
//! so the layout rules for the dock, puck, peek, live panel and report can be
//! tested without opening a window.

use alterc_core::MiniCorner;

pub const DOCK_W_IDLE: f32 = 420.0;
pub const DOCK_W_ACTIVE: f32 = 560.0;
pub const DOCK_H_SINGLE: f32 = 56.0;
pub const DOCK_PAD_X: f32 = 12.0;
pub const DOCK_TOP: f32 = 12.0;
pub const DOCK_MARK: f32 = 24.0;
pub const DOCK_BUTTON: f32 = 36.0;
pub const DOCK_GAP: f32 = 10.0;
pub const DOCK_HINT_H: f32 = 36.0;
pub const ROW_H: f32 = 24.0;
pub const ROW_GAP: f32 = 6.0;
pub const ROW_TOTAL: f32 = ROW_H + ROW_GAP;
pub const MAX_COMPOSER_LINES: usize = 7;

pub const PUCK_SIZE: f32 = 48.0;
pub const PUCK_RADIUS: f32 = 11.0;
pub const PUCK_MARGIN: f32 = 16.0;

pub const PEEK_W: f32 = 280.0;
pub const PEEK_H_ONE: f32 = 64.0;
pub const PEEK_H_TWO: f32 = 82.0;
pub const PEEK_GAP: f32 = 8.0;
pub const PEEK_PAD_X: f32 = 12.0;
pub const PEEK_PAD_Y: f32 = 13.0;
pub const PEEK_STOP: f32 = 24.0;
pub const PEEK_TEXT_W: f32 = PEEK_W - PEEK_PAD_X * 2.0 - PEEK_STOP - 8.0;

pub const CARD_W: f32 = 420.0;
pub const CARD_GAP: f32 = 8.0;
pub const CARD_RADIUS: f32 = 20.0;
pub const CARD_PAD: f32 = 16.0;
pub const LIVE_H_ONE: f32 = 132.0;
pub const LIVE_H_TWO: f32 = 150.0;
pub const REPORT_MAX_H: f32 = 420.0;

pub const MENU_MIN_W: f32 = 280.0;
pub const MENU_ROW_H: f32 = 44.0;
pub const MENU_PAD_X: f32 = 6.0;
pub const MENU_PAD_Y: f32 = 6.0;
pub const MENU_GAP: f32 = 6.0;
pub const MENU_SEP_H: f32 = 1.0;
pub const MENU_HINT_H: f32 = 34.0;
pub const MENU_HINT_GAP: f32 = 4.0;
pub const MENU_H: f32 =
    MENU_PAD_Y * 2.0 + MENU_ROW_H * 2.0 + MENU_SEP_H + MENU_HINT_GAP + MENU_HINT_H;

/// Work area in logical pixels. `x/y/w/h` are monitor-global logical
/// coordinates, so converting a window rectangle back to physical pixels is a
/// single multiply by `scale`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Logical-to-physical factor (1, 1.25, 1.5, 2, ...).
    pub scale: f32,
}

impl Screen {
    pub fn new(
        origin_x_phys: f64,
        origin_y_phys: f64,
        w_phys: u32,
        h_phys: u32,
        scale: f64,
        top_inset: f32,
    ) -> Self {
        let s = scale.max(1.0) as f32;
        let x = origin_x_phys as f32 / s;
        let y = origin_y_phys as f32 / s + top_inset;
        let w = (w_phys as f32 / s).max(1.0);
        let h = (h_phys as f32 / s - top_inset).max(1.0);
        Self {
            x,
            y,
            w,
            h,
            scale: s,
        }
    }

    pub fn center_x(self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn center_y(self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn center_y(self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    pub fn intersect(a: Rect, b: Rect) -> bool {
        a.x < b.right() && a.right() > b.x && a.y < b.bottom() && a.bottom() > b.y
    }

    pub fn union(a: Rect, b: Rect) -> Rect {
        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        let r = a.right().max(b.right());
        let bot = a.bottom().max(b.bottom());
        Rect::new(x, y, r - x, bot - y)
    }

    /// Move this rectangle inside `screen`, keeping its size where possible.
    pub fn clamp_inside(self, screen: Screen) -> Rect {
        let max_x = (screen.right() - self.w).max(screen.x);
        let max_y = (screen.bottom() - self.h).max(screen.y);
        Rect::new(
            self.x.clamp(screen.x, max_x),
            self.y.clamp(screen.y, max_y),
            self.w,
            self.h,
        )
    }

    /// Convert to physical window origin and logical size.
    pub fn to_physical_origin(self, scale: f32) -> (i32, i32) {
        (
            (self.x * scale).round() as i32,
            (self.y * scale).round() as i32,
        )
    }
}

// --- Dock --------------------------------------------------------------------

/// Dock window at the horizontal centre of the monitor, 12 px below the top of
/// the work area.
pub fn dock_rect(screen: Screen, width: f32, height: f32) -> Rect {
    // A work area narrower than the dock still keeps the dock fully inside.
    let width = width.min(screen.w);
    let x = screen.center_x() - width / 2.0;
    let x = x.clamp(screen.x, (screen.right() - width).max(screen.x));
    Rect::new(x, screen.y + DOCK_TOP, width, height)
}

pub fn dock_collapsing_rect(screen: Screen) -> Rect {
    dock_rect(screen, DOCK_W_IDLE, DOCK_H_SINGLE)
}

/// Mark slot inside the dock (top-left in LTR, top-right in RTL).
pub fn dock_mark_rect(dock: Rect, rtl: bool) -> Rect {
    let x = if rtl {
        dock.right() - DOCK_PAD_X - DOCK_MARK
    } else {
        dock.x + DOCK_PAD_X
    };
    Rect::new(
        x,
        dock.y + (DOCK_H_SINGLE - DOCK_MARK) / 2.0,
        DOCK_MARK,
        DOCK_MARK,
    )
}

/// Centre of the dock mark, used as the flight origin.
pub fn dock_mark_center(dock: Rect, rtl: bool) -> (f32, f32) {
    let m = dock_mark_rect(dock, rtl);
    (m.center_x(), m.center_y())
}

/// Width of the text column inside the dock for a given dock width.
pub fn composer_text_width(dock_width: f32) -> f32 {
    dock_width - DOCK_PAD_X * 2.0 - DOCK_MARK - DOCK_BUTTON - DOCK_GAP * 2.0
}

/// Dock height. `lines` is the uncapped visual line count (1 for empty or
/// single-line), `line_height` is 22 for Latin/Fa/Ar and 24 for CJK, `rows` is
/// the number of optional chip/notice rows (0–2).
pub fn dock_height(lines: usize, line_height: f32, rows: usize) -> f32 {
    let lines = lines.max(1);
    let base = if lines <= 1 {
        DOCK_H_SINGLE
    } else {
        let shown = lines.min(MAX_COMPOSER_LINES) as f32;
        12.0 + line_height * shown + 8.0 + DOCK_HINT_H + 12.0
    };
    base + ROW_TOTAL * rows as f32
}

// --- Puck --------------------------------------------------------------------

pub fn corner_puck(screen: Screen, corner: MiniCorner) -> Rect {
    let x = match corner {
        MiniCorner::TopLeft | MiniCorner::BottomLeft => screen.x + PUCK_MARGIN,
        MiniCorner::TopRight | MiniCorner::BottomRight => screen.right() - PUCK_MARGIN - PUCK_SIZE,
    };
    let y = match corner {
        MiniCorner::TopLeft | MiniCorner::TopRight => screen.y + PUCK_MARGIN,
        MiniCorner::BottomLeft | MiniCorner::BottomRight => {
            screen.bottom() - PUCK_MARGIN - PUCK_SIZE
        }
    };
    Rect::new(x, y, PUCK_SIZE, PUCK_SIZE)
}

/// Clamp a 48 px puck inside the work area with the 16 px margin.
pub fn clamp_puck(rect: Rect, screen: Screen) -> Rect {
    let min_x = screen.x + PUCK_MARGIN;
    let max_x = (screen.right() - PUCK_MARGIN - rect.w).max(min_x);
    let min_y = screen.y + PUCK_MARGIN;
    let max_y = (screen.bottom() - PUCK_MARGIN - rect.h).max(min_y);
    Rect::new(
        rect.x.clamp(min_x, max_x),
        rect.y.clamp(min_y, max_y),
        rect.w,
        rect.h,
    )
}

/// Saved puck position (logical global) wins when its tile still intersects
/// the monitor's work area; otherwise the selected corner preset is used.
pub fn resolve_puck(screen: Screen, corner: MiniCorner, saved_logical: Option<(f32, f32)>) -> Rect {
    if let Some((x, y)) = saved_logical {
        let candidate = Rect::new(x, y, PUCK_SIZE, PUCK_SIZE);
        let work = Rect::new(screen.x, screen.y, screen.w, screen.h);
        if Rect::intersect(candidate, work) {
            return clamp_puck(candidate, screen);
        }
    }
    corner_puck(screen, corner)
}

// --- Peek / panels -----------------------------------------------------------

fn side_for_center(screen: Screen, puck: Rect) -> bool {
    // true = card goes to the right of the puck (puck lies in the left half).
    puck.center_x() < screen.center_x()
}

/// Peek: 280 px wide, on the side of the puck nearest the horizontal centre of
/// the screen, vertically centred on the puck, 8 px gap, clamped to the work
/// area. Returns `(window, card)`; the window is the union of puck and card.
pub fn peek_layout(puck: Rect, screen: Screen, card_h: f32) -> (Rect, Rect) {
    let right_pref = side_for_center(screen, puck);
    let mut x = if right_pref {
        puck.right() + PEEK_GAP
    } else {
        puck.x - PEEK_GAP - PEEK_W
    };
    if right_pref && x + PEEK_W > screen.right() {
        let flipped = puck.x - PEEK_GAP - PEEK_W;
        if flipped >= screen.x {
            x = flipped;
        }
    } else if !right_pref && x < screen.x {
        let flipped = puck.right() + PEEK_GAP;
        if flipped + PEEK_W <= screen.right() {
            x = flipped;
        }
    }
    x = x.clamp(screen.x, (screen.right() - PEEK_W).max(screen.x));
    let y =
        (puck.center_y() - card_h / 2.0).clamp(screen.y, (screen.bottom() - card_h).max(screen.y));
    let card = Rect::new(x, y, PEEK_W, card_h);
    (Rect::union(puck, card), card)
}

/// Live panel / report: 420 px wide, on the side nearest the horizontal centre,
/// aligned with the puck on the nearest vertical side (upper half → top,
/// lower half → bottom), 8 px gap, clamped. Returns `(window, card)`.
pub fn panel_layout(puck: Rect, screen: Screen, card_w: f32, card_h: f32) -> (Rect, Rect) {
    let right_pref = side_for_center(screen, puck);
    let mut x = if right_pref {
        puck.right() + CARD_GAP
    } else {
        puck.x - CARD_GAP - card_w
    };
    if right_pref && x + card_w > screen.right() {
        let flipped = puck.x - CARD_GAP - card_w;
        if flipped >= screen.x {
            x = flipped;
        }
    } else if !right_pref && x < screen.x {
        let flipped = puck.right() + CARD_GAP;
        if flipped + card_w <= screen.right() {
            x = flipped;
        }
    }
    x = x.clamp(screen.x, (screen.right() - card_w).max(screen.x));
    let upper = puck.center_y() < screen.center_y();
    let mut y = if upper {
        puck.y
    } else {
        puck.bottom() - card_h
    };
    y = y.clamp(screen.y, (screen.bottom() - card_h).max(screen.y));
    let card = Rect::new(x, y, card_w, card_h);
    (Rect::union(puck, card), card)
}

/// Local-command report: 420 px card anchored at the dock's horizontal centre,
/// opening below the dock (or above when there is no room below).
pub fn dock_panel_layout(dock: Rect, screen: Screen, card_w: f32, card_h: f32) -> (Rect, Rect) {
    let x =
        (dock.center_x() - card_w / 2.0).clamp(screen.x, (screen.right() - card_w).max(screen.x));
    let mut y = dock.bottom() + CARD_GAP;
    if y + card_h > screen.bottom() {
        let above = dock.y - CARD_GAP - card_h;
        if above >= screen.y {
            y = above;
        } else {
            y = (screen.bottom() - card_h).max(screen.y);
        }
    }
    let card = Rect::new(x, y, card_w, card_h);
    (Rect::union(dock, card), card)
}

/// Mark menu: same width and horizontal origin as the dock/composer, opened
/// 6 px below it so the two surfaces read as one instrument instead of a
/// detached legacy context menu. The window becomes the union of both.
pub fn menu_layout(dock: Rect, screen: Screen, _rtl: bool, _menu_w: f32) -> (Rect, Rect) {
    let w = dock.w.min(screen.w);
    let x = dock
        .center_x()
        .min(screen.right() - w / 2.0)
        .max(screen.x + w / 2.0)
        - w / 2.0;
    let x = x.clamp(screen.x, (screen.right() - w).max(screen.x));
    let mut y = dock.bottom() + MENU_GAP;
    if y + MENU_H > screen.bottom() {
        y = (dock.y - MENU_GAP - MENU_H).max(screen.y);
    }
    let menu = Rect::new(x, y, w, MENU_H);
    (Rect::union(dock, menu), menu)
}

// --- Text measurement --------------------------------------------------------

/// Approximate advance of one character in em units. Used only to choose the
/// number of lines for fixed-height shells; Freya/Skia does the real shaping.
pub fn char_em(ch: char) -> f32 {
    if ch.is_whitespace() {
        return 0.28;
    }
    let c = ch as u32;
    if matches!(
        c,
        0x2E80..=0x9FFF
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFF60
            | 0x20000..=0x2FA1F
    ) {
        return 1.0;
    }
    if matches!(c, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF) {
        return 0.55;
    }
    if ch.is_ascii_digit() {
        return 0.58;
    }
    if ch.is_ascii_uppercase() {
        return 0.66;
    }
    if ch.is_ascii_lowercase() {
        return 0.51;
    }
    if ch.is_ascii_punctuation() {
        return 0.36;
    }
    if ch.is_alphabetic() {
        return 0.62;
    }
    0.62
}

pub fn estimate_width(text: &str, font_size: f32) -> f32 {
    text.chars().map(char_em).sum::<f32>() * font_size
}

fn is_cjk(ch: char) -> bool {
    let c = ch as u32;
    matches!(
        c,
        0x2E80..=0x9FFF
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFF60
            | 0x20000..=0x2FA1F
    )
}

/// Count visual lines after wrapping at `max_width` with `font_size`.
/// Explicit newlines always count. Long words wrap character by character.
pub fn wrap_line_count(text: &str, max_width: f32, font_size: f32) -> usize {
    if text.is_empty() {
        return 1;
    }
    let max_width = max_width.max(font_size);
    let mut lines = 0usize;
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            lines += 1;
            continue;
        }
        let mut count = 1usize;
        let mut line_w = 0.0f32;
        let mut word = String::new();
        let mut flush_word = |word: &mut String, line_w: &mut f32, count: &mut usize| {
            if word.is_empty() {
                return;
            }
            let ww = estimate_width(word, font_size);
            if *line_w > 0.0 && *line_w + ww > max_width {
                *count += 1;
                *line_w = 0.0;
            }
            if ww > max_width {
                // Word longer than a line: break it by character.
                for ch in word.chars() {
                    let cw = char_em(ch) * font_size;
                    if *line_w > 0.0 && *line_w + cw > max_width {
                        *count += 1;
                        *line_w = 0.0;
                    }
                    *line_w += cw;
                }
            } else {
                *line_w += ww;
            }
            word.clear();
        };
        for ch in paragraph.chars() {
            if is_cjk(ch) {
                flush_word(&mut word, &mut line_w, &mut count);
                let cw = char_em(ch) * font_size;
                if line_w > 0.0 && line_w + cw > max_width {
                    count += 1;
                    line_w = 0.0;
                }
                line_w += cw;
            } else if ch == ' ' {
                flush_word(&mut word, &mut line_w, &mut count);
                let sw = char_em(' ') * font_size;
                if line_w + sw <= max_width {
                    line_w += sw;
                } else {
                    count += 1;
                    line_w = 0.0;
                }
            } else {
                word.push(ch);
            }
        }
        flush_word(&mut word, &mut line_w, &mut count);
        lines += count;
    }
    lines.max(1)
}

/// Composer visual line count (uncapped) for a dock width. Text is 15 px.
pub fn composer_line_count(text: &str, dock_width: f32) -> usize {
    if text.is_empty() {
        return 1;
    }
    wrap_line_count(text, composer_text_width(dock_width), 15.0)
}

// --- Status / report copy ----------------------------------------------------

/// Collapse all whitespace to single spaces and middle-ellipsis to `max_chars`
/// (the ellipsis is included in the limit). Never cuts a UTF-8 boundary.
pub fn middle_ellipsis(text: &str, max_chars: usize) -> String {
    let single = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = single.chars().collect();
    if chars.len() <= max_chars || max_chars < 2 {
        return single;
    }
    let head = max_chars / 2 - 1;
    let tail = max_chars - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[chars.len() - tail..].iter());
    out
}

/// Live status for peek/live panel: latest Progress trimmed, newlines
/// collapsed, middle-ellipsis at 160 chars. Empty → caller's fallback.
pub fn normalize_status(raw: Option<&str>, fallback: &str) -> String {
    let cleaned = raw.map(|s| middle_ellipsis(s, 160)).unwrap_or_default();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

/// Whether a live status needs two lines in a column of `col_width` px at 13 px.
pub fn status_wraps_two_lines(status: &str, col_width: f32) -> bool {
    wrap_line_count(status, col_width, 13.0) >= 2
}

/// Report card height for a report at 14/22 inside a 420 px card. Grows with
/// the text and caps at 420 px; longer bodies scroll internally.
pub fn report_card_height(text: &str) -> f32 {
    let body_w = CARD_W - CARD_PAD * 2.0;
    let lines = wrap_line_count(text, body_w, 14.0);
    let body_h = lines as f32 * 22.0;
    // pad 16 + header 24 + gap 8 + body + gap 8 + footer 32 + pad 16
    (16.0 + 24.0 + 8.0 + body_h + 8.0 + 32.0 + 16.0).min(REPORT_MAX_H)
}

/// Inner body viewport height of a report card of `card_h`.
pub fn report_body_height(card_h: f32) -> f32 {
    (card_h - (16.0 + 24.0 + 8.0 + 8.0 + 32.0 + 16.0)).max(22.0)
}

/// Menu width: min 180, grows with item text at 13 px plus 24 px horizontal
/// padding.
pub fn menu_width(items: &[&str]) -> f32 {
    let widest = items
        .iter()
        .map(|s| estimate_width(s, 13.0))
        .fold(0.0f32, f32::max);
    // 12 px padding each side + 14 px icon + 10 px gap + a little breathing room.
    (widest + 56.0).max(MENU_MIN_W)
}

/// Estimate whether the two-line peek layout is needed for a status.
pub fn peek_two_lines(status: &str) -> bool {
    status_wraps_two_lines(status, PEEK_TEXT_W)
}

/// Estimate whether the two-line live panel layout is needed for a status.
pub fn live_two_lines(status: &str) -> bool {
    status_wraps_two_lines(status, CARD_W - CARD_PAD * 2.0)
}

pub fn live_card_height(two_lines: bool) -> f32 {
    if two_lines { LIVE_H_TWO } else { LIVE_H_ONE }
}

pub fn peek_card_height(two_lines: bool) -> f32 {
    if two_lines { PEEK_H_TWO } else { PEEK_H_ONE }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            x: 0.0,
            y: 26.0,
            w: 1512.0,
            h: 956.0,
            scale: 2.0,
        }
    }

    #[test]
    fn dock_is_top_centered_and_clamped() {
        let s = screen();
        let d = dock_rect(s, DOCK_W_IDLE, DOCK_H_SINGLE);
        assert_eq!(d.w, 420.0);
        assert_eq!(d.h, 56.0);
        assert_eq!(d.x, (1512.0 - 420.0) / 2.0);
        assert_eq!(d.y, 26.0 + 12.0);
        // A tiny work area still keeps the dock inside.
        let tiny = Screen {
            x: 0.0,
            y: 0.0,
            w: 300.0,
            h: 400.0,
            scale: 1.0,
        };
        let d2 = dock_rect(tiny, 560.0, 56.0);
        assert!(d2.x >= tiny.x && d2.right() <= tiny.right());
    }

    #[test]
    fn dock_mark_sits_on_the_start_edge() {
        let s = screen();
        let d = dock_rect(s, DOCK_W_IDLE, DOCK_H_SINGLE);
        let ltr = dock_mark_rect(d, false);
        assert_eq!(ltr.x, d.x + 12.0);
        assert_eq!(ltr.y, d.y + 16.0);
        assert_eq!(ltr.w, 24.0);
        let rtl = dock_mark_rect(d, true);
        assert_eq!(rtl.right(), d.right() - 12.0);
        assert_eq!(rtl.x, d.x + d.w - 36.0);
        // Mark centre is the flight origin.
        let (cx, cy) = dock_mark_center(d, false);
        assert_eq!((cx, cy), (ltr.center_x(), ltr.center_y()));
    }

    #[test]
    fn height_formula_matches_the_brief() {
        // Idle single line.
        assert_eq!(dock_height(1, 22.0, 0), 56.0);
        // Optional rows: +30 px each.
        assert_eq!(dock_height(1, 22.0, 1), 86.0);
        assert_eq!(dock_height(1, 22.0, 2), 116.0);
        // Two Latin lines: 12 + 22*2 + 8 + 36 + 12 = 112.
        assert_eq!(dock_height(2, 22.0, 0), 112.0);
        assert_eq!(dock_height(2, 24.0, 0), 116.0);
        // Seven CJK lines: 12 + 24*7 + 8 + 36 + 12 = 236.
        assert_eq!(dock_height(7, 24.0, 0), 236.0);
        // Capped at seven lines even when more are typed.
        assert_eq!(dock_height(12, 24.0, 0), 236.0);
        // With a notice row.
        assert_eq!(dock_height(7, 24.0, 1), 266.0);
    }

    #[test]
    fn composer_lines_wrap_latin_cjk_and_newlines() {
        assert_eq!(composer_line_count("", 420.0), 1);
        assert_eq!(composer_line_count("hello", 420.0), 1);
        // At 420 the text column is 316 px; CJK glyphs are 15 px wide.
        assert_eq!(composer_text_width(420.0), 316.0);
        assert_eq!(composer_text_width(560.0), 456.0);
        let cjk_30 = "中".repeat(30);
        assert_eq!(composer_line_count(&cjk_30, 560.0), 1);
        let cjk_31 = "中".repeat(31);
        assert_eq!(composer_line_count(&cjk_31, 560.0), 2);
        assert_eq!(composer_line_count("a\nb", 560.0), 2);
        assert_eq!(composer_line_count("a\nb\nc", 560.0), 3);
        // 7 explicit lines → 236 with the formula.
        let seven: String = (0..7).map(|_| "中文中文").collect::<Vec<_>>().join("\n");
        let lines = composer_line_count(&seven, 560.0).min(MAX_COMPOSER_LINES);
        assert_eq!(lines, 7);
        assert_eq!(dock_height(lines, 24.0, 0), 236.0);
    }

    #[test]
    fn puck_corner_saved_and_clamp() {
        let s = screen();
        let tl = corner_puck(s, MiniCorner::TopLeft);
        assert_eq!((tl.x, tl.y), (16.0, 42.0));
        let tr = corner_puck(s, MiniCorner::TopRight);
        assert_eq!(tr.right(), s.right() - 16.0);
        let br = corner_puck(s, MiniCorner::BottomRight);
        assert_eq!(
            (br.right(), br.bottom()),
            (s.right() - 16.0, s.bottom() - 16.0)
        );
        let bl = corner_puck(s, MiniCorner::BottomLeft);
        assert_eq!((bl.x, bl.bottom()), (16.0, s.bottom() - 16.0));

        // Saved position wins when it intersects the work area, clamped inside.
        let saved = resolve_puck(s, MiniCorner::TopLeft, Some((600.0, 400.0)));
        assert_eq!((saved.x, saved.y), (600.0, 400.0));
        let clamped = resolve_puck(s, MiniCorner::TopLeft, Some((1500.0, 400.0)));
        assert_eq!(clamped.right(), s.right() - 16.0);
        // Off-screen saved position falls back to the corner preset.
        let fallback = resolve_puck(s, MiniCorner::TopLeft, Some((9000.0, 400.0)));
        assert_eq!((fallback.x, fallback.y), (16.0, 42.0));
    }

    #[test]
    fn peek_sits_on_the_side_nearest_center() {
        let s = screen();
        let left_puck = Rect::new(16.0, 500.0, 48.0, 48.0);
        let (win, card) = peek_layout(left_puck, s, PEEK_H_ONE);
        assert_eq!(card.w, 280.0);
        assert_eq!(card.h, 64.0);
        // Left half → card on the right, 8 px gap, vertically centred.
        assert_eq!(card.x, left_puck.right() + 8.0);
        assert_eq!(card.center_y(), left_puck.center_y());
        assert_eq!(win, Rect::union(left_puck, card));

        let right_puck = Rect::new(s.right() - 16.0 - 48.0, 80.0, 48.0, 48.0);
        let (_, card) = peek_layout(right_puck, s, PEEK_H_TWO);
        assert_eq!(card.right(), right_puck.x - 8.0);
        // Vertically centred on the puck, two-line height.
        assert_eq!(card.y, right_puck.center_y() - 41.0);
        assert_eq!(card.h, 82.0);
        // Near the top edge the peek clamps inside the work area.
        let top_puck = Rect::new(s.right() - 16.0 - 48.0, s.y, 48.0, 48.0);
        let (_, top_card) = peek_layout(top_puck, s, PEEK_H_TWO);
        assert_eq!(top_card.y, s.y);
    }

    #[test]
    fn panel_aligns_to_puck_on_nearest_sides() {
        let s = screen();
        // Upper-left puck → panel on the right, top-aligned with puck.
        let p = Rect::new(100.0, 200.0, 48.0, 48.0);
        let (_, card) = panel_layout(p, s, CARD_W, LIVE_H_ONE);
        assert_eq!(card.x, p.right() + 8.0);
        assert_eq!(card.y, p.y);
        assert_eq!(card.w, 420.0);
        assert_eq!(card.h, 132.0);

        // Lower-right puck → panel on the left, bottom-aligned with puck.
        let p = Rect::new(s.right() - 200.0, s.bottom() - 200.0, 48.0, 48.0);
        let (_, card) = panel_layout(p, s, CARD_W, LIVE_H_TWO);
        assert_eq!(card.right(), p.x - 8.0);
        assert_eq!(card.bottom(), p.bottom());
        assert_eq!(card.h, 150.0);

        // A puck hugging the right edge in the upper half still flips left.
        let p = Rect::new(s.right() - 16.0 - 48.0, 80.0, 48.0, 48.0);
        let (win, card) = panel_layout(p, s, CARD_W, LIVE_H_ONE);
        assert_eq!(card.right(), p.x - 8.0);
        assert!(card.x >= s.x);
        assert_eq!(win, Rect::union(p, card));
    }

    #[test]
    fn local_report_is_anchored_below_the_dock_center() {
        let s = screen();
        let dock = dock_rect(s, DOCK_W_IDLE, DOCK_H_SINGLE);
        let (win, card) = dock_panel_layout(dock, s, CARD_W, 150.0);
        assert_eq!(card.center_x(), dock.center_x());
        assert_eq!(card.y, dock.bottom() + 8.0);
        assert_eq!(win, Rect::union(dock, card));
    }

    #[test]
    fn menu_matches_dock_width_and_sits_below_it_in_both_directions() {
        let s = screen();
        let dock = dock_rect(s, DOCK_W_IDLE, DOCK_H_SINGLE);
        for rtl in [false, true] {
            let (win, menu) = menu_layout(dock, s, rtl, 460.0);
            assert_eq!(menu.x, dock.x);
            assert_eq!(menu.w, dock.w);
            assert_eq!(menu.y, dock.bottom() + 6.0);
            assert_eq!(menu.h, MENU_H);
            assert_eq!(win.w, dock.w);
            assert_eq!(win.h, dock.h + MENU_GAP + MENU_H);
        }
        assert_eq!(MENU_ROW_H, 44.0);
        assert_eq!(MENU_H, 139.0);
        assert!(menu_width(&["Capture text from screen…", "Settings"]) >= 280.0);
        assert!(menu_width(&["یک گزینهٔ خیلی طولانی برای آزمایش عرض منو"]) > 180.0);
    }

    #[test]
    fn status_is_trimmed_and_middle_ellipsized() {
        assert_eq!(middle_ellipsis("  hello\n\n  world  ", 160), "hello world");
        let long = format!("{}END", "a".repeat(200));
        let cut = middle_ellipsis(&long, 160);
        assert_eq!(cut.chars().count(), 160);
        assert!(cut.starts_with("aaaa"));
        assert!(cut.ends_with("END"));
        assert!(cut.contains('…'));
        // Multi-byte input is never split mid-character.
        let fa = "سلام ".repeat(80);
        let cut_fa = middle_ellipsis(&fa, 160);
        assert_eq!(cut_fa.chars().count(), 160);
        assert_eq!(normalize_status(Some("  "), "Working…"), "Working…");
        assert_eq!(
            normalize_status(Some("Reading file\nnow"), "Working…"),
            "Reading file now"
        );
    }

    #[test]
    fn live_and_report_heights_follow_copy() {
        assert!(!peek_two_lines("Working…"));
        assert!(!live_two_lines("Working…"));
        let long = "Searching the open pages and collecting the prices you asked about ".repeat(3);
        let status = middle_ellipsis(&long, 160);
        assert!(
            peek_two_lines(&status),
            "160 chars should need two lines in a 224 px column"
        );
        assert!(live_two_lines(&status));
        assert_eq!(peek_card_height(true), 82.0);
        assert_eq!(live_card_height(true), 150.0);
        assert_eq!(live_card_height(false), 132.0);
        assert_eq!(report_card_height("Short answer."), 126.0);
        assert_eq!(report_card_height(&"long line\n".repeat(40)), REPORT_MAX_H);
        assert_eq!(report_body_height(126.0), 22.0);
        assert_eq!(report_body_height(420.0), 316.0);
    }

    #[test]
    fn screen_conversion_handles_scale_and_inset() {
        let s = Screen::new(0.0, 0.0, 3024, 1964, 2.0, 26.0);
        assert_eq!(s.x, 0.0);
        assert_eq!(s.y, 26.0);
        assert_eq!(s.w, 1512.0);
        assert_eq!(s.h, 982.0 - 26.0);
        let d = dock_rect(s, 420.0, 56.0);
        assert_eq!(d.to_physical_origin(2.0), (1092, 76));
        // 125% scale stays in logical pixels until the boundary.
        let s2 = Screen::new(0.0, 0.0, 1600, 1000, 1.25, 26.0);
        assert_eq!(s2.w, 1280.0);
        assert_eq!(s2.h, 800.0 - 26.0);
    }
    #[test]
    fn qa_matrix_covers_four_languages_two_themes_and_four_scales() {
        use crate::i18n::{Lang, is_rtl, line_height_for_lang, ui_dir};
        use crate::palette::{contrast_ratio, palette};
        use alterc_core::ThemeMode;
        let langs = [Lang::En, Lang::Fa, Lang::Ar, Lang::Zh];
        let themes = [ThemeMode::Light, ThemeMode::Dark];
        let scales = [1.0f64, 1.25, 1.5, 2.0];
        for lang in langs {
            for theme in themes {
                let p = palette(theme);
                assert!(contrast_ratio(p.text, p.bg) >= 4.5);
                assert!(contrast_ratio(p.muted, p.bg) >= 4.5);
                for scale in scales {
                    let screen = Screen::new(
                        0.0,
                        0.0,
                        (1512.0 * scale) as u32,
                        (982.0 * scale) as u32,
                        scale,
                        26.0,
                    );
                    let dock = dock_rect(screen, DOCK_W_IDLE, DOCK_H_SINGLE);
                    assert!(dock.x >= screen.x);
                    assert!(dock.right() <= screen.right() + 0.01);
                    let text = if is_rtl(lang) { "سلام" } else { "hello" };
                    assert!(line_height_for_lang(lang) >= 22.0);
                    assert!(!text.is_empty());
                    assert_eq!(ui_dir(Lang::En), alterc_core::TextDirection::Ltr);
                }
            }
        }
        assert_eq!(ui_dir(Lang::Fa), alterc_core::TextDirection::Rtl);
        assert_eq!(ui_dir(Lang::Ar), alterc_core::TextDirection::Rtl);
        assert_eq!(ui_dir(Lang::Zh), alterc_core::TextDirection::Ltr);
    }
}
