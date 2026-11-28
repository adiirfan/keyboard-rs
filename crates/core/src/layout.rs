//! Responsive Gboard-style Dark Holo keyboard geometry.
//! Hides the separate number row on letters by default and puts subtle `1`–`0`
//! long-press hints on the top QWERTY row (`q`..`p`).

use crate::settings::Settings;

pub type R4 = (f32, f32, f32, f32);

pub fn inside(r: R4, x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftMode {
    Lower,
    Once,
    CapsLock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Alpha,
    Sym1,
    Sym2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterKind {
    Enter,
    Done,
    Go,
    Search,
    Send,
    Next,
}

impl EnterKind {
    pub fn from_ime_action(action: i32) -> EnterKind {
        match action {
            2 => EnterKind::Go,
            3 => EnterKind::Search,
            4 => EnterKind::Send,
            5 => EnterKind::Next,
            6 => EnterKind::Done,
            _ => EnterKind::Enter,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EnterKind::Enter => "↵",
            EnterKind::Done => "DONE",
            EnterKind::Go => "GO",
            EnterKind::Search => "SEARCH",
            EnterKind::Send => "SEND",
            EnterKind::Next => "NEXT",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Char(String),
    Shift,
    Backspace,
    Space,
    Enter,
    SwitchPage(Page),
    ToggleEmoji,
}

#[derive(Clone, Debug)]
pub struct KeySpec {
    /// Visual keycap rectangle `(x, y, w, h)`.
    pub rect: R4,
    /// AOSP LatinIME-style touch hitbox `(x, y, w, h)`:
    /// splits horizontal gap 50/50, assigns 100% of the vertical gap below the key
    /// to this key (never stealing from the key below), and extends edge keys to screen borders.
    pub hitbox: R4,
    pub label: String,
    pub hint: Option<&'static str>,
    pub long_press: Option<&'static str>,
    pub action: KeyAction,
    pub is_fn: bool,
    pub is_accent: bool,
}

/// Squared distance from `(x, y)` to the nearest edge of rectangle `r` (0 if inside `r`),
/// matching AOSP LatinIME `Key.squaredDistanceToEdge`.
pub fn squared_dist_to_rect(r: R4, x: f32, y: f32) -> f32 {
    let edge_x = x.clamp(r.0, r.0 + r.2);
    let edge_y = y.clamp(r.1, r.1 + r.3);
    let dx = x - edge_x;
    let dy = y - edge_y;
    dx * dx + dy * dy
}

pub const TOP_BAR_DP: f32 = 46.0;
pub const PAD_X_DP: f32 = 4.3;
pub const PAD_TOP_DP: f32 = 6.0;
pub const PAD_BOTTOM_DP: f32 = 10.0;
pub const GAP_X_DP: f32 = 4.8;
pub const GAP_Y_DP: f32 = 10.0;
pub const MIN_BOTTOM_DP: f32 = 48.0;

/// Compute total keyboard surface height in physical pixels (including safe bottom clearance).
pub fn total_height_px(d: f32, settings: Settings, bottom_inset_px: f32) -> i32 {
    let row_h = settings.height.key_row_dp();
    let num_h = if settings.number_row { 36.0 + GAP_Y_DP } else { 0.0 };
    let body_dp = PAD_TOP_DP + PAD_BOTTOM_DP + num_h + 4.0 * row_h + 3.0 * GAP_Y_DP;
    let safe_bottom = bottom_inset_px.max(MIN_BOTTOM_DP * d);
    ((TOP_BAR_DP + body_dp) * d + safe_bottom).round() as i32
}

#[derive(Clone, Debug)]
pub struct KeyLayout {
    pub width: f32,
    pub height: f32,
    pub d: f32,
    pub top_bar: R4,
    pub body: R4,
    pub keys: Vec<KeySpec>,
}

const ALPHA_R0: [(&str, &str); 10] = [
    ("q", "1"), ("w", "2"), ("e", "3"), ("r", "4"), ("t", "5"),
    ("y", "6"), ("u", "7"), ("i", "8"), ("o", "9"), ("p", "0"),
];
const ALPHA_R1: [(&str, &str); 9] = [
    ("a", "@"), ("s", "#"), ("d", "$"), ("f", "_"), ("g", "&"),
    ("h", "-"), ("j", "+"), ("k", "("), ("l", ")"),
];
const ALPHA_R2: [(&str, &str); 7] = [
    ("z", "*"), ("x", "\""), ("c", "'"), ("v", ":"), ("b", ";"), ("n", "!"), ("m", "?"),
];

const SYM1_R0: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
const SYM1_R1: [&str; 10] = ["@", "#", "$", "_", "&", "-", "+", "(", ")", "/"];
const SYM1_R2: [&str; 7] = ["*", "\"", "'", ":", ";", "!", "?"];

const SYM2_R0: [&str; 10] = ["~", "`", "|", "•", "√", "π", "÷", "×", "§", "Δ"];
const SYM2_R1: [&str; 10] = ["£", "€", "¥", "¢", "^", "°", "=", "{", "}", "\\"];
const SYM2_R2: [&str; 7] = ["%", "©", "®", "™", "✓", "[", "]"];

impl KeyLayout {
    pub fn build(
        width: f32,
        height: f32,
        d: f32,
        bottom_inset: f32,
        settings: Settings,
        page: Page,
        shift: ShiftMode,
        enter: EnterKind,
    ) -> KeyLayout {
        let top_h = TOP_BAR_DP * d;
        let top_bar = (0.0, 0.0, width, top_h);
        let safe_bottom = bottom_inset.max(MIN_BOTTOM_DP * d);
        let usable_h = (height - top_h - safe_bottom).max(120.0 * d);
        let body = (0.0, top_h, width, usable_h);

        let pad_x = PAD_X_DP * d;
        let pad_top = PAD_TOP_DP * d;
        let pad_bot = PAD_BOTTOM_DP * d;
        let gx = GAP_X_DP * d;
        let gy = GAP_Y_DP * d;

        // On very wide unfolded tablets/foldables, gently inset side margins for ergonomic thumb reach.
        let side_margin = if width / d.max(0.5) > 760.0 {
            ((width - 720.0 * d) * 0.5).max(pad_x)
        } else {
            pad_x
        };
        let row_x = side_margin;
        let row_w = (width - 2.0 * side_margin).max(100.0);

        let show_num = settings.number_row && page == Page::Alpha;
        let num_h = if show_num { 36.0 * d } else { 0.0 };
        let rows_area_h = usable_h - pad_top - pad_bot - if show_num { num_h + gy } else { 0.0 };
        let row_h = ((rows_area_h - 3.0 * gy) / 4.0).max(32.0 * d);

        let mut keys = Vec::with_capacity(48);
        let mut cy = top_h + pad_top;

        if show_num {
            let kw = (row_w - 9.0 * gx) / 10.0;
            for (i, &n) in SYM1_R0.iter().enumerate() {
                let rect = (row_x + i as f32 * (kw + gx), cy, kw, num_h);
                keys.push(KeySpec {
                    rect,
                    hitbox: rect,
                    label: n.to_string(),
                    hint: None,
                    long_press: None,
                    action: KeyAction::Char(n.to_string()),
                    is_fn: false,
                    is_accent: false,
                });
            }
            cy += num_h + gy;
        }

        let upper = shift != ShiftMode::Lower;
        let fmt_alpha = |ch: &str| if upper { ch.to_ascii_uppercase() } else { ch.to_string() };

        // Row 0
        let kw10 = (row_w - 9.0 * gx) / 10.0;
        match page {
            Page::Alpha => {
                for (i, &(ch, dig)) in ALPHA_R0.iter().enumerate() {
                    let lbl = fmt_alpha(ch);
                    let rect = (row_x + i as f32 * (kw10 + gx), cy, kw10, row_h);
                    keys.push(KeySpec {
                        rect,
                        hitbox: rect,
                        label: lbl.clone(),
                        hint: if show_num { None } else { Some(dig) },
                        long_press: Some(dig),
                        action: KeyAction::Char(lbl),
                        is_fn: false,
                        is_accent: false,
                    });
                }
            }
            Page::Sym1 | Page::Sym2 => {
                let src = if page == Page::Sym1 { &SYM1_R0 } else { &SYM2_R0 };
                for (i, &ch) in src.iter().enumerate() {
                    let rect = (row_x + i as f32 * (kw10 + gx), cy, kw10, row_h);
                    keys.push(KeySpec {
                        rect,
                        hitbox: rect,
                        label: ch.to_string(),
                        hint: None,
                        long_press: None,
                        action: KeyAction::Char(ch.to_string()),
                        is_fn: false,
                        is_accent: false,
                    });
                }
            }
        }
        cy += row_h + gy;

        // Row 1
        match page {
            Page::Alpha => {
                let inset = (kw10 + gx) * 0.5;
                let w9 = row_w - 2.0 * inset;
                let kw9 = (w9 - 8.0 * gx) / 9.0;
                for (i, &(ch, alt)) in ALPHA_R1.iter().enumerate() {
                    let lbl = fmt_alpha(ch);
                    let rect = (row_x + inset + i as f32 * (kw9 + gx), cy, kw9, row_h);
                    keys.push(KeySpec {
                        rect,
                        hitbox: rect,
                        label: lbl.clone(),
                        hint: None,
                        long_press: Some(alt),
                        action: KeyAction::Char(lbl),
                        is_fn: false,
                        is_accent: false,
                    });
                }
            }
            Page::Sym1 | Page::Sym2 => {
                let src = if page == Page::Sym1 { &SYM1_R1 } else { &SYM2_R1 };
                for (i, &ch) in src.iter().enumerate() {
                    let rect = (row_x + i as f32 * (kw10 + gx), cy, kw10, row_h);
                    keys.push(KeySpec {
                        rect,
                        hitbox: rect,
                        label: ch.to_string(),
                        hint: None,
                        long_press: None,
                        action: KeyAction::Char(ch.to_string()),
                        is_fn: false,
                        is_accent: false,
                    });
                }
            }
        }
        cy += row_h + gy;

        // Row 2: Exact Gboard alignment — z..m keep identical width & horizontal centers
        // directly below s..k, with standard gap gx separating Shift and Backspace.
        let fn_gap = gx;
        let mid_w = kw10;
        let letters_span = 7.0 * mid_w + 6.0 * gx;
        let fn_w = ((row_w - letters_span - 2.0 * fn_gap) * 0.5).max(mid_w * 1.15);
        let mid_x = row_x + fn_w + fn_gap;
        let (left_lbl, left_act) = match page {
            Page::Alpha => (
                match shift {
                    ShiftMode::Lower => "⇧",
                    ShiftMode::Once => "⇧",
                    ShiftMode::CapsLock => "⇪",
                },
                KeyAction::Shift,
            ),
            Page::Sym1 => ("=\\<", KeyAction::SwitchPage(Page::Sym2)),
            Page::Sym2 => ("?123", KeyAction::SwitchPage(Page::Sym1)),
        };
        let shift_rect = (row_x, cy, fn_w, row_h);
        keys.push(KeySpec {
            rect: shift_rect,
            hitbox: shift_rect,
            label: left_lbl.to_string(),
            hint: None,
            long_press: None,
            action: left_act,
            is_fn: true,
            is_accent: page == Page::Alpha && shift != ShiftMode::Lower,
        });
        for i in 0..7 {
            let (lbl, lp) = match page {
                Page::Alpha => (fmt_alpha(ALPHA_R2[i].0), Some(ALPHA_R2[i].1)),
                Page::Sym1 => (SYM1_R2[i].to_string(), None),
                Page::Sym2 => (SYM2_R2[i].to_string(), None),
            };
            let rect = (mid_x + i as f32 * (mid_w + gx), cy, mid_w, row_h);
            keys.push(KeySpec {
                rect,
                hitbox: rect,
                label: lbl.clone(),
                hint: None,
                long_press: lp,
                action: KeyAction::Char(lbl),
                is_fn: false,
                is_accent: false,
            });
        }
        let bs_rect = (row_x + row_w - fn_w, cy, fn_w, row_h);
        keys.push(KeySpec {
            rect: bs_rect,
            hitbox: bs_rect,
            label: "⌫".to_string(),
            hint: None,
            long_press: None,
            action: KeyAction::Backspace,
            is_fn: true,
            is_accent: false,
        });
        cy += row_h + gy;

        // Row 3: Clean 5-key bottom row [?123/ABC] [,] [   Wide Space   ] [.] [Enter]
        // (Emoji is already 1 tap away in the top bar, keeping Spacebar wide & centered.)
        let weights = [1.50f32, 1.00, 4.95, 1.00, 1.55];
        let sum: f32 = weights.iter().sum();
        let avail = row_w - 4.0 * gx;
        let mut bx = row_x;
        let mut push_bottom = |w_idx: usize, label: &str, hint: Option<&'static str>, lp: Option<&'static str>, action: KeyAction, is_fn: bool, is_accent: bool| {
            let w = avail * (weights[w_idx] / sum);
            let rect = (bx, cy, w, row_h);
            keys.push(KeySpec {
                rect,
                hitbox: rect,
                label: label.to_string(),
                hint,
                long_press: lp,
                action,
                is_fn,
                is_accent,
            });
            bx += w + gx;
        };

        let (sym_lbl, sym_target) = if page == Page::Alpha { ("?123", Page::Sym1) } else { ("ABC", Page::Alpha) };
        push_bottom(0, sym_lbl, None, None, KeyAction::SwitchPage(sym_target), true, false);
        let left_punct = if page == Page::Sym2 { "<" } else { "," };
        push_bottom(1, left_punct, None, Some(";"), KeyAction::Char(left_punct.into()), true, false);
        push_bottom(2, "", None, None, KeyAction::Space, false, false);
        let right_punct = if page == Page::Sym2 { ">" } else { "." };
        push_bottom(3, right_punct, Some("?"), Some("?"), KeyAction::Char(right_punct.into()), true, false);
        push_bottom(4, enter.label(), None, None, KeyAction::Enter, true, true);

        // Compute AOSP LatinIME hitboxes (Key.java lines 270-274 + markAs*Edge):
        // - Horizontal gap is split 50/50 between adjacent keys in the same row.
        // - Vertical gap below a row belongs 100% to that row (never stealing visual pixels
        //   from the row below, while catching natural thumb taps slightly below a key!).
        // - Edge keys extend cleanly to the screen edges (0..width, top_h..body_bottom).
        let min_y = keys.iter().map(|k| k.rect.1).fold(f32::MAX, f32::min);
        let max_y = keys.iter().map(|k| k.rect.1).fold(0.0f32, f32::max);
        let body_bottom = body.1 + body.3;
        let mut row_start = 0usize;
        while row_start < keys.len() {
            let ry = keys[row_start].rect.1;
            let mut row_end = row_start + 1;
            while row_end < keys.len() && (keys[row_end].rect.1 - ry).abs() < 1.0 {
                row_end += 1;
            }
            let is_top_row = (ry - min_y).abs() < 1.0;
            let is_bot_row = (ry - max_y).abs() < 1.0;
            let hb_top = if is_top_row { body.1 } else { ry };
            let hb_bot = if is_bot_row {
                body_bottom
            } else {
                ry + keys[row_start].rect.3 + gy
            };
            for i in row_start..row_end {
                let r = keys[i].rect;
                let hb_left = if i == row_start {
                    0.0
                } else {
                    (keys[i - 1].rect.0 + keys[i - 1].rect.2 + r.0) * 0.5
                };
                let hb_right = if i + 1 == row_end {
                    width
                } else {
                    (r.0 + r.2 + keys[i + 1].rect.0) * 0.5
                };
                keys[i].hitbox = (hb_left, hb_top, (hb_right - hb_left).max(1.0), (hb_bot - hb_top).max(1.0));
            }
            row_start = row_end;
        }

        KeyLayout { width, height, d, top_bar, body, keys }
    }

    /// AOSP LatinIME `KeyDetector.detectHitKey`:
    /// Picks the key whose AOSP hitbox contains `(x, y)` (breaking exact boundary ties
    /// by minimum `squared_dist_to_rect` to the visual keycap), with nearest-key fallback.
    pub fn hit_key(&self, x: f32, y: f32) -> Option<usize> {
        if !inside(self.body, x, y) || self.keys.is_empty() {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for (i, k) in self.keys.iter().enumerate() {
            if inside(k.hitbox, x, y) {
                let dist2 = squared_dist_to_rect(k.rect, x, y);
                if best.is_none_or(|(_, bd)| dist2 < bd) {
                    best = Some((i, dist2));
                }
            }
        }
        if let Some((i, _)) = best {
            return Some(i);
        }
        // Fallback if a touch lands on the exact bottom/right pixel of `body`.
        self.keys
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                squared_dist_to_rect(a.rect, x, y).total_cmp(&squared_dist_to_rect(b.rect, x, y))
            })
            .map(|(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_layout_hides_number_row_by_default_and_has_digit_hints() {
        let s = Settings::default();
        let lay = KeyLayout::build(1080.0, 912.0, 3.0, 144.0, s, Page::Alpha, ShiftMode::Lower, EnterKind::Done);
        // 10 + 9 + (1+7+1) + 5 = 33 keys (no separate 10-key number row)
        assert_eq!(lay.keys.len(), 33);
        assert_eq!(lay.keys[0].label, "q");
        assert_eq!(lay.keys[0].hint, Some("1"));
        assert_eq!(lay.keys[0].long_press, Some("1"));
        assert_eq!(lay.keys[9].label, "p");
        assert_eq!(lay.keys[9].long_press, Some("0"));
    }

    #[test]
    fn aosp_hitbox_matches_visual_keycaps_1_to_1_and_assigns_vertical_gap_to_upper_row() {
        let s = Settings::default();
        let h = total_height_px(3.0, s, 144.0) as f32;
        let lay = KeyLayout::build(1080.0, h, 3.0, 144.0, s, Page::Alpha, ShiftMode::Lower, EnterKind::Enter);
        // 1. Every pixel inside every visual keycap hits that exact keycap (never stolen!)
        for (idx, k) in lay.keys.iter().enumerate() {
            let (rx, ry, rw, rh) = k.rect;
            for (px, py) in [
                (rx + rw * 0.5, ry + rh * 0.5),
                (rx + rw * 0.5, ry + 1.0),
                (rx + rw * 0.5, ry + rh - 1.0),
                (rx + 1.0, ry + rh * 0.5),
                (rx + rw - 1.0, ry + rh * 0.5),
            ] {
                assert_eq!(lay.hit_key(px, py), Some(idx), "key '{}' missed at ({px},{py})", k.label);
            }
        }
        // 2. AOSP rule: vertical gap below 'o' (Row 0) belongs 100% to 'o', not 'l' (Row 1)
        let key_o = lay.keys.iter().find(|k| k.label == "o").unwrap();
        let ox = key_o.rect.0 + key_o.rect.2 * 0.5;
        let y_in_gap = key_o.rect.1 + key_o.rect.3 + 8.0 * lay.d; // 24px below 'o', 6px above 'l'
        let hit = lay.hit_key(ox, y_in_gap).unwrap();
        assert_eq!(lay.keys[hit].label, "o");
    }

    #[test]
    fn optional_number_row_adds_10_keys() {
        let s = Settings { number_row: true, ..Settings::default() };
        let lay = KeyLayout::build(1080.0, 1050.0, 3.0, 144.0, s, Page::Alpha, ShiftMode::Lower, EnterKind::Enter);
        assert_eq!(lay.keys.len(), 43);
        assert_eq!(lay.keys[0].label, "1");
        assert_eq!(lay.keys[10].label, "q");
        assert_eq!(lay.keys[10].hint, None);
    }
}
