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

        let width_dp = width / d.max(0.5);
        let split = settings.split_wide && width_dp >= 600.0;
        let side_margin = if split { 8.0 * d } else { pad_x };
        let row_x = side_margin;
        let row_w = (width - 2.0 * side_margin).max(100.0);

        let show_num = settings.number_row && page == Page::Alpha;
        let num_h = if show_num { 36.0 * d } else { 0.0 };
        let rows_area_h = usable_h - pad_top - pad_bot - if show_num { num_h + gy } else { 0.0 };
        let row_h = ((rows_area_h - 3.0 * gy) / 4.0).max(32.0 * d);

        let mut keys = Vec::with_capacity(48);
        let mut cy = top_h + pad_top;
        let upper = shift != ShiftMode::Lower;
        let fmt_alpha = |ch: &str| if upper { ch.to_ascii_uppercase() } else { ch.to_string() };

        if split {
            // Unfolded / tablet ergonomic split thumb keyboard:
            // Left half + open center gap across the fold crease + right half.
            let center_gap = (row_w * 0.22).clamp(110.0 * d, 210.0 * d);
            let half_w = (row_w - center_gap) * 0.5;
            let left_x = row_x;
            let right_x = row_x + half_w + center_gap;
            let kw5 = (half_w - 4.0 * gx) / 5.0;

            if show_num {
                for (i, &n) in SYM1_R0.iter().enumerate() {
                    let x = if i < 5 {
                        left_x + i as f32 * (kw5 + gx)
                    } else {
                        right_x + (i - 5) as f32 * (kw5 + gx)
                    };
                    let rect = (x, cy, kw5, num_h);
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

            // Row 0: q w e r t | [gap] | y u i o p
            match page {
                Page::Alpha => {
                    for (i, &(ch, dig)) in ALPHA_R0.iter().enumerate() {
                        let lbl = fmt_alpha(ch);
                        let x = if i < 5 {
                            left_x + i as f32 * (kw5 + gx)
                        } else {
                            right_x + (i - 5) as f32 * (kw5 + gx)
                        };
                        let rect = (x, cy, kw5, row_h);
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
                        let x = if i < 5 {
                            left_x + i as f32 * (kw5 + gx)
                        } else {
                            right_x + (i - 5) as f32 * (kw5 + gx)
                        };
                        let rect = (x, cy, kw5, row_h);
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

            // Row 1: a s d f g | [gap] | h j k l
            match page {
                Page::Alpha => {
                    for (i, &(ch, alt)) in ALPHA_R1.iter().enumerate() {
                        let lbl = fmt_alpha(ch);
                        let x = if i < 5 {
                            left_x + i as f32 * (kw5 + gx)
                        } else {
                            let r_inset = (kw5 + gx) * 0.5;
                            right_x + r_inset + (i - 5) as f32 * (kw5 + gx)
                        };
                        let rect = (x, cy, kw5, row_h);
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
                        let x = if i < 5 {
                            left_x + i as f32 * (kw5 + gx)
                        } else {
                            right_x + (i - 5) as f32 * (kw5 + gx)
                        };
                        let rect = (x, cy, kw5, row_h);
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

            // Row 2: [⇧] z x c v | [gap] | b n m [⌫]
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
            let shift_w = (half_w - 4.0 * gx) * (1.24 / 5.0);
            let l_let_w = (half_w - shift_w - 4.0 * gx) / 4.0;
            let shift_rect = (left_x, cy, shift_w, row_h);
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
            for i in 0..4 {
                let (lbl, lp) = match page {
                    Page::Alpha => (fmt_alpha(ALPHA_R2[i].0), Some(ALPHA_R2[i].1)),
                    Page::Sym1 => (SYM1_R2[i].to_string(), None),
                    Page::Sym2 => (SYM2_R2[i].to_string(), None),
                };
                let rect = (left_x + shift_w + gx + i as f32 * (l_let_w + gx), cy, l_let_w, row_h);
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
            // Right side: b n m + Backspace (b aligned cleanly with right half, wide Backspace flush right)
            let r2_inset = (kw5 + gx) * 0.25;
            let mut rx = right_x + r2_inset;
            for i in 4..7 {
                let (lbl, lp) = match page {
                    Page::Alpha => (fmt_alpha(ALPHA_R2[i].0), Some(ALPHA_R2[i].1)),
                    Page::Sym1 => (SYM1_R2[i].to_string(), None),
                    Page::Sym2 => (SYM2_R2[i].to_string(), None),
                };
                let rect = (rx, cy, kw5, row_h);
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
                rx += kw5 + gx;
            }
            let bs_w = (right_x + half_w - rx).max(kw5 * 1.2);
            let bs_rect = (rx, cy, bs_w, row_h);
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

            // Row 3: [?123] [,] [Left Space] | [gap] | [Right Space] [.] [↵]
            let (sym_lbl, sym_target) = if page == Page::Alpha { ("?123", Page::Sym1) } else { ("ABC", Page::Alpha) };
            let left_punct = if page == Page::Sym2 { "<" } else { "," };
            let right_punct = if page == Page::Sym2 { ">" } else { "." };

            let lw_avail = half_w - 2.0 * gx;
            let l_weights = [1.35f32, 0.95, 2.70];
            let l_sum: f32 = l_weights.iter().sum();
            let mut lx = left_x;
            let l_specs = [
                (sym_lbl, None, None, KeyAction::SwitchPage(sym_target), true, false),
                (left_punct, None, Some(";"), KeyAction::Char(left_punct.into()), true, false),
                ("", None, None, KeyAction::Space, false, false),
            ];
            for (idx, (lbl, hint, lp, act, is_fn, is_acc)) in l_specs.into_iter().enumerate() {
                let w = lw_avail * (l_weights[idx] / l_sum);
                let rect = (lx, cy, w, row_h);
                keys.push(KeySpec {
                    rect,
                    hitbox: rect,
                    label: lbl.to_string(),
                    hint,
                    long_press: lp,
                    action: act,
                    is_fn,
                    is_accent: is_acc,
                });
                lx += w + gx;
            }

            let rw_avail = half_w - 2.0 * gx;
            let r_weights = [2.55f32, 0.95, 1.50];
            let r_sum: f32 = r_weights.iter().sum();
            let mut rbx = right_x;
            let r_specs = [
                ("", None, None, KeyAction::Space, false, false),
                (right_punct, Some("?"), Some("?"), KeyAction::Char(right_punct.into()), true, false),
                (enter.label(), None, None, KeyAction::Enter, true, true),
            ];
            for (idx, (lbl, hint, lp, act, is_fn, is_acc)) in r_specs.into_iter().enumerate() {
                let w = rw_avail * (r_weights[idx] / r_sum);
                let rect = (rbx, cy, w, row_h);
                keys.push(KeySpec {
                    rect,
                    hitbox: rect,
                    label: lbl.to_string(),
                    hint,
                    long_press: lp,
                    action: act,
                    is_fn,
                    is_accent: is_acc,
                });
                rbx += w + gx;
            }
        } else {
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
        }

        // Compute ergonomic hitboxes combining AOSP LatinIME & Simple Keyboard:
        // - Horizontal gap is split 50/50 between adjacent keys in the same row.
        // - Top letter row (q..p) owns 80% of the vertical gap below it (rescuing natural
        //   slightly-low thumb reaches to the top row without touching a..l's visual keycap).
        // - Lower rows (a..l, z..m, bottom) split their vertical gaps 50/50 so taps just
        //   above z..m (e.g. 'n') don't jump up into a..l (e.g. 'j').
        // - Edge keys extend cleanly to the screen edges (0..width, top_h..body_bottom).
        let min_y = keys.iter().map(|k| k.rect.1).fold(f32::MAX, f32::min);
        let max_y = keys.iter().map(|k| k.rect.1).fold(0.0f32, f32::max);
        let body_bottom = body.1 + body.3;
        let mut row_ranges: Vec<(usize, usize, f32, f32)> = Vec::new();
        let mut row_start = 0usize;
        while row_start < keys.len() {
            let ry = keys[row_start].rect.1;
            let rh = keys[row_start].rect.3;
            let mut row_end = row_start + 1;
            while row_end < keys.len() && (keys[row_end].rect.1 - ry).abs() < 1.0 {
                row_end += 1;
            }
            row_ranges.push((row_start, row_end, ry, rh));
            row_start = row_end;
        }
        let num_rows = row_ranges.len();
        for (ri, &(rs, re, ry, rh)) in row_ranges.iter().enumerate() {
            let is_top_row = (ry - min_y).abs() < 1.0;
            let is_bot_row = (ry - max_y).abs() < 1.0;
            let hb_top = if is_top_row {
                body.1
            } else if ri == 1 {
                // Row below top row gets 20% of the gap above it (top row keeps 80%)
                ry - gy * 0.20
            } else {
                // Rows 2 & 3 split vertical gap 50/50 with the row above
                ry - gy * 0.50
            };
            let hb_bot = if is_bot_row {
                body_bottom
            } else if ri == 0 && num_rows >= 4 {
                ry + rh + gy * 0.80
            } else {
                ry + rh + gy * 0.50
            };
            let max_split_pad = 10.0 * d;
            for i in rs..re {
                let r = keys[i].rect;
                let hb_left = if i == rs {
                    0.0
                } else {
                    let prev_r = keys[i - 1].rect.0 + keys[i - 1].rect.2;
                    let gap = r.0 - prev_r;
                    if gap > 24.0 * d {
                        // Wide center split gap: don't stretch hitbox across the empty fold crease
                        r.0 - max_split_pad
                    } else {
                        (prev_r + r.0) * 0.5
                    }
                };
                let hb_right = if i + 1 == re {
                    width
                } else {
                    let next_l = keys[i + 1].rect.0;
                    let gap = next_l - (r.0 + r.2);
                    if gap > 24.0 * d {
                        r.0 + r.2 + max_split_pad
                    } else {
                        (r.0 + r.2 + next_l) * 0.5
                    }
                };
                keys[i].hitbox = (hb_left, hb_top, (hb_right - hb_left).max(1.0), (hb_bot - hb_top).max(1.0));
            }
        }

        KeyLayout { width, height, d, top_bar, body, keys }
    }

    /// AOSP LatinIME `KeyDetector.detectHitKey` (pure geometric, zero bias).
    pub fn hit_key(&self, x: f32, y: f32) -> Option<usize> {
        self.hit_key_weighted(x, y, &[0.0; 26])
    }

    /// AOSP LatinIME hitbox detection + Gboard/iOS-style invisible dynamic border resizing
    /// (NO autocorrect — never rewrites words!).
    ///
    /// Computes signed distance to each key's AOSP hitbox (negative inside, positive outside).
    /// When a tap lands near the seam between two adjacent keys, keys that can realistically
    /// follow the current prefix receive up to a `5dp` effective hitbox radius expansion
    /// (`10dp` score bonus). Solid taps near the center of any key ALWAYS hit that exact key.
    pub fn hit_key_weighted(&self, x: f32, y: f32, next_weights: &[f32; 26]) -> Option<usize> {
        if !inside(self.body, x, y) || self.keys.is_empty() {
            return None;
        }
        // Protect Spacebar & function keys: if tap is solidly inside a non-Char key
        // (>= 3dp inside its hitbox), never let a neighboring letter steal it.
        let protect_margin = 3.0 * self.d;
        for (i, k) in self.keys.iter().enumerate() {
            if !matches!(k.action, KeyAction::Char(_)) && inside(k.hitbox, x, y) {
                let (hx, hy, hw, hh) = k.hitbox;
                let depth = (x - hx).min(hx + hw - x).min(y - hy).min(hy + hh - y);
                if depth >= protect_margin {
                    return Some(i);
                }
            }
        }

        let narrow_cover = self.width / self.d.max(0.5) < 500.0;
        let max_bonus = 15.0 * self.d; // expands probable key border by up to ~7.5dp (~22.5px)
        let max_reach = 22.0 * self.d; // don't trigger keys when tapping empty center split crease
        let mut best: Option<(usize, f32)> = None;
        for (i, k) in self.keys.iter().enumerate() {
            let (hx, hy, hw, hh) = k.hitbox;
            // Subtle +2.0dp X compensation ONLY on narrow cover screens (< 500dp wide) during mid-word taps.
            let x_eff = if narrow_cover && next_weights.iter().any(|&v| v > 0.0) && matches!(k.action, KeyAction::Char(_)) {
                (x + 2.0 * self.d).min(self.width - 1.0)
            } else {
                x
            };
            let dx_out = if x_eff < hx {
                hx - x_eff
            } else if x_eff > hx + hw {
                x_eff - (hx + hw)
            } else {
                0.0
            };
            let dy_out = if y < hy {
                hy - y
            } else if y > hy + hh {
                y - (hy + hh)
            } else {
                0.0
            };
            let sdf_hb = if dx_out == 0.0 && dy_out == 0.0 {
                let d_edge = (x_eff - hx).min(hx + hw - x_eff).min(y - hy).min(hy + hh - y);
                -d_edge
            } else {
                dx_out.hypot(dy_out)
            };
            if sdf_hb > max_reach {
                continue;
            }

            let w = match &k.action {
                KeyAction::Char(s) if s.len() == 1 => {
                    let b = s.as_bytes()[0].to_ascii_lowercase();
                    if b.is_ascii_lowercase() {
                        next_weights[(b - b'a') as usize]
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };
            let score = sdf_hb - w * max_bonus;
            if best.is_none_or(|(_, bs)| score < bs) {
                best = Some((i, score));
            }
        }
        best.map(|(i, _)| i)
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
        // 2. Top row owns 80% of the vertical gap below 'o' (24px below 'o' still hits 'o')
        let key_o = lay.keys.iter().find(|k| k.label == "o").unwrap();
        let ox = key_o.rect.0 + key_o.rect.2 * 0.5;
        let y_in_gap = key_o.rect.1 + key_o.rect.3 + 7.0 * lay.d; // 21px below 'o', inside its 80% gap share
        let hit = lay.hit_key(ox, y_in_gap).unwrap();
        assert_eq!(lay.keys[hit].label, "o");
    }

    #[test]
    fn unfolded_wide_screen_splits_left_and_right_with_center_gap() {
        let s = Settings::default();
        let h = total_height_px(3.0, s, 144.0) as f32;
        let lay = KeyLayout::build(2504.0, h, 3.0, 144.0, s, Page::Alpha, ShiftMode::Lower, EnterKind::Enter);
        // 10 + 9 + (1+7+1) + 6 (two spacebars!) = 34 keys
        assert_eq!(lay.keys.len(), 34);
        let key_t = lay.keys.iter().find(|k| k.label == "t").unwrap();
        let key_y = lay.keys.iter().find(|k| k.label == "y").unwrap();
        let center_gap = key_y.rect.0 - (key_t.rect.0 + key_t.rect.2);
        assert!(center_gap > 300.0, "expected wide center split gap, got {center_gap}");
        // Tapping dead in the middle of the empty split gap returns None
        let mid_x = (key_t.rect.0 + key_t.rect.2 + key_y.rect.0) * 0.5;
        let mid_y = key_t.rect.1 + key_t.rect.3 * 0.5;
        assert_eq!(lay.hit_key(mid_x, mid_y), None);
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
