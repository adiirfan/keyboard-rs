//! Single-draw-call Dark Holo OpenGL ES 3.0 renderer for `keyboard-rs`.

use std::collections::HashSet;

use kbd_core::emoji::EmojiCategory;
use kbd_core::layout::{KeyAction, KeyLayout, ShiftMode};
use kbd_core::state::{KeyboardState, Panel, emoji_cols};
use kbd_draw::batch::Batch;
use kbd_draw::{Rect, Rgba};
use kbd_platform::fonts::Weight;
use kbd_platform::holo::{self, BLACK, DIVIDER, ROW_LINE, TEXT_QUIET, WHITE};
use kbd_platform::render::Renderer;

const SURFACE_BG: u32 = 0x070707;
const TOP_BAR_BG: u32 = 0x0E0E0E;
const KEY_BG: u32 = 0x1B1B1B;
const KEY_TOP: u32 = 0x2B2B2B;
const FN_BG: u32 = 0x121212;
const FN_TOP: u32 = 0x222222;
const CARD_BG: u32 = 0x141414;
const POPUP_BG: u32 = 0x1F1F1F;

pub const EMOJI_PX: u32 = 64;

/// Draw the complete keyboard UI into `batch` (rendered in 1 GLES 3.0 draw call).
/// `rasterize_emoji` lazily fetches `EMOJI_PX × EMOJI_PX` premultiplied RGBA from Android.
pub fn draw_keyboard<F>(
    gl: &glow::Context,
    r: &mut Renderer,
    batch: &mut Batch,
    state: &KeyboardState,
    layout: &KeyLayout,
    failed_emoji: &mut HashSet<String>,
    mut rasterize_emoji: F,
) where
    F: FnMut(&str, u32) -> Option<Vec<u8>>,
{
    let d = layout.d;
    let accent = Rgba::hex(holo::accent());
    let white = Rgba::hex(WHITE);
    let quiet = Rgba::hex(TEXT_QUIET);

    // Pure dark Holo canvas
    batch.rect(Rect::new(0.0, 0.0, layout.width, layout.height), Rgba::hex(SURFACE_BG), 0.0);

    // Body panel first (so top bar covers any scrolled overflow cleanly)
    match state.panel {
        Panel::Keys => draw_keys_panel(gl, r, batch, state, layout, accent, white, quiet),
        Panel::Clipboard => draw_clipboard_panel(gl, r, batch, state, layout, accent, white, quiet),
        Panel::Emoji => draw_emoji_panel(gl, r, batch, state, layout, accent, white, quiet, failed_emoji, &mut rasterize_emoji),
    }

    // Top bar (covers any scrolled list items above body)
    draw_top_bar(gl, r, batch, state, layout, accent, white, quiet);

    // 2dp Holo accent top edge rule
    batch.rect(Rect::new(0.0, 0.0, layout.width, 2.0 * d), accent, 0.0);

    // Dedicated dark bottom bar clearance (keeps bottom row above Samsung/Android keyboard-hide chevron)
    let nav_y = layout.body.1 + layout.body.3;
    if nav_y < layout.height {
        batch.rect(Rect::new(0.0, nav_y, layout.width, layout.height - nav_y), Rgba::hex(0x050505), 0.0);
        batch.rect(Rect::new(0.0, nav_y, layout.width, 1.0 * d), Rgba::hex(0x161616), 0.0);
    }

    // Live glowing Holo swipe-to-type trail
    let trail = state.glide_trail();
    if trail.len() >= 2 {
        let tail_start = trail.len().saturating_sub(28);
        let pts = &trail[tail_start..];
        let n = (pts.len() - 1).max(1) as f32;
        for (i, seg) in pts.windows(2).enumerate() {
            let frac = (i as f32 + 1.0) / n;
            let w_glow = (3.5 + 8.0 * frac) * d;
            let w_core = (1.6 + 4.0 * frac) * d;
            holo::stroke(batch, seg[0], seg[1], w_glow, accent.with_alpha(0.22 * frac));
            holo::stroke(batch, seg[0], seg[1], w_core, accent.with_alpha(0.95 * frac));
        }
        if let Some(&tip) = pts.last() {
            batch.circle(tip.0, tip.1, 4.2 * d, white.with_alpha(0.9));
        }
    }

    // Floating Holo key popup preview (drawn last so it sits above top bar too!)
    if let Some(pop) = state.popup(layout) {
        let pw = (pop.anchor.2 * 1.32).max(46.0 * d);
        let ph = 56.0 * d;
        let px = (pop.anchor.0 + pop.anchor.2 * 0.5 - pw * 0.5).clamp(4.0 * d, layout.width - pw - 4.0 * d);
        let py = (pop.anchor.1 - ph - 6.0 * d).max(2.0 * d);
        batch.glow(Rect::new(px, py + 3.0 * d, pw, ph), Rgba::hex(BLACK).with_alpha(0.85), 3.0 * d, 12.0 * d);
        let bg = if pop.long_pressed { accent.with_alpha(0.28) } else { Rgba::hex(POPUP_BG) };
        batch.rect(Rect::new(px, py, pw, ph), bg, 3.0 * d);
        batch.outline(Rect::new(px, py, pw, ph), accent, 3.0 * d, 1.5 * d);
        let em = 25.0 * d;
        let tw = r.measure(&pop.label, em, pw - 8.0 * d, Weight::Light);
        r.text(gl, batch, &pop.label, px + (pw - tw) * 0.5, py + ph * 0.5 + r.ascent(em) * 0.5 - 1.0 * d, em, pw - 8.0 * d, white, Weight::Light);
    }

    // Toast overlay
    if let Some((msg, _)) = &state.toast {
        let em = 12.5 * d;
        let tw = r.measure(msg, em, layout.width - 48.0 * d, Weight::Regular);
        let bw = tw + 24.0 * d;
        let bh = 32.0 * d;
        let bx = (layout.width - bw) * 0.5;
        let by = layout.top_bar.3 + 8.0 * d;
        batch.rect(Rect::new(bx, by, bw, bh), Rgba::hex(POPUP_BG), 2.0 * d);
        batch.outline(Rect::new(bx, by, bw, bh), accent, 2.0 * d, 1.0 * d);
        r.text(gl, batch, msg, bx + 12.0 * d, by + bh * 0.5 + r.ascent(em) * 0.5 - 1.0 * d, em, tw + 2.0, white, Weight::Regular);
    }
}

fn draw_top_bar(
    gl: &glow::Context,
    r: &mut Renderer,
    batch: &mut Batch,
    state: &KeyboardState,
    layout: &KeyLayout,
    accent: Rgba,
    white: Rgba,
    quiet: Rgba,
) {
    let d = layout.d;
    let (tx, ty, tw, th) = layout.top_bar;
    batch.rect(Rect::new(tx, ty, tw, th), Rgba::hex(TOP_BAR_BG), 0.0);
    batch.rect(Rect::new(tx, ty + th - 1.0 * d, tw, 1.0 * d), Rgba::hex(DIVIDER), 0.0);

    let btn_w = 46.0 * d;
    let cy = ty + th * 0.5;

    // Button 0: CLIP (or ABC when inside Clipboard)
    let clip_on = state.panel == Panel::Clipboard;
    if clip_on {
        batch.rect(Rect::new(tx + 2.0 * d, ty + th - 3.0 * d, btn_w - 4.0 * d, 2.0 * d), accent, 0.0);
    }
    let clip_lbl = if clip_on { "ABC" } else { "CLIP" };
    let em_b = 11.5 * d;
    let cw = r.measure_spaced(clip_lbl, em_b, 0.4 * d, Weight::Bold);
    r.text_spaced(
        gl,
        batch,
        clip_lbl,
        tx + (btn_w - cw) * 0.5,
        cy + r.ascent(em_b) * 0.5 - 0.5 * d,
        em_b,
        0.4 * d,
        btn_w,
        if clip_on { accent } else { quiet },
        Weight::Bold,
    );

    // Button 1: Emoji toggle (geometric Holo smiley)
    let em_on = state.panel == Panel::Emoji;
    if em_on {
        batch.rect(Rect::new(tx + btn_w + 2.0 * d, ty + th - 3.0 * d, btn_w - 4.0 * d, 2.0 * d), accent, 0.0);
    }
    draw_smiley_icon(batch, tx + btn_w + btn_w * 0.5, cy, 8.5 * d, d, if em_on { accent } else { quiet });

    // Divider before suggestions
    batch.rect(Rect::new(tx + btn_w * 2.0, ty + 10.0 * d, 1.0 * d, th - 20.0 * d), Rgba::hex(ROW_LINE), 0.0);

    // 3 Local Previously-Used-Word Suggestions
    let sx = tx + btn_w * 2.0 + 4.0 * d;
    let sw = (tw - sx - 42.0 * d).max(1.0);
    if state.suggestions.is_empty() {
        let hint = "Local · Offline";
        let em = 12.0 * d;
        let hw = r.measure(hint, em, sw, Weight::Light);
        r.text(gl, batch, hint, sx + (sw - hw) * 0.5, cy + r.ascent(em) * 0.5 - 0.5 * d, em, sw, Rgba::hex(0x666666), Weight::Light);
    } else {
        let count = state.suggestions.len().min(3);
        let slot_w = sw / count as f32;
        let em = 14.5 * d;
        let base = cy + r.ascent(em) * 0.5 - 0.5 * d;
        for (i, word) in state.suggestions.iter().take(count).enumerate() {
            let x0 = sx + i as f32 * slot_w;
            if i > 0 {
                batch.rect(Rect::new(x0, ty + 11.0 * d, 1.0 * d, th - 22.0 * d), Rgba::hex(ROW_LINE), 0.0);
            }
            let weight = if i == 0 { Weight::Medium } else { Weight::Regular };
            let col = if i == 0 { white } else { quiet };
            let ww = r.measure(word, em, slot_w - 10.0 * d, weight);
            r.text(gl, batch, word, x0 + (slot_w - ww) * 0.5, base, em, slot_w - 10.0 * d, col, weight);
            if i == 0 && !state.current_word.is_empty() {
                batch.rect(Rect::new(x0 + 12.0 * d, ty + th - 3.0 * d, slot_w - 24.0 * d, 2.0 * d), accent, 0.0);
            }
        }
    }

    // Right button: Settings gear icon
    let gx = tx + tw - 21.0 * d;
    draw_gear_icon(batch, gx, cy, 7.0 * d, d, quiet);
}

fn draw_keys_panel(
    gl: &glow::Context,
    r: &mut Renderer,
    batch: &mut Batch,
    state: &KeyboardState,
    layout: &KeyLayout,
    accent: Rgba,
    white: Rgba,
    quiet: Rgba,
) {
    let d = layout.d;
    let pressed = if state.glide_trail().is_empty() { state.pressed_keys() } else { Vec::new() };

    for (idx, k) in layout.keys.iter().enumerate() {
        let (kx, ky, kw, kh) = k.rect;
        let is_pressed = pressed.contains(&idx);
        let rad = 4.5 * d;

        if k.is_accent && k.action == KeyAction::Enter {
            let bg = if is_pressed { accent.with_alpha(0.75) } else { accent };
            batch.rect(Rect::new(kx, ky, kw, kh), bg, rad);
        } else if is_pressed {
            batch.rect(Rect::new(kx, ky, kw, kh), accent.with_alpha(0.32), rad);
            batch.rect(Rect::new(kx, ky, kw, 2.0 * d), accent, 0.0);
        } else {
            let bg = if k.is_fn { Rgba::hex(FN_BG) } else { Rgba::hex(KEY_BG) };
            let top = if k.is_fn { Rgba::hex(FN_TOP) } else { Rgba::hex(KEY_TOP) };
            batch.rect(Rect::new(kx, ky, kw, kh), bg, rad);
            batch.rect(Rect::new(kx + 1.0 * d, ky, kw - 2.0 * d, 1.0 * d), top, 0.0);
            if k.is_accent {
                batch.rect(Rect::new(kx + 6.0 * d, ky + kh - 3.0 * d, kw - 12.0 * d, 2.0 * d), accent, 0.0);
            }
        }

        let cx = kx + kw * 0.5;
        let cy = ky + kh * 0.5;

        // Subtle Gboard top-right digit/symbol hint (e.g. 1..0 on q..p)
        if let Some(hint) = k.hint {
            let em_h = 9.5 * d;
            let hw = r.measure(hint, em_h, 14.0 * d, Weight::Regular);
            r.text(gl, batch, hint, kx + kw - hw - 3.5 * d, ky + 11.5 * d, em_h, 14.0 * d, Rgba::hex(0x767676), Weight::Regular);
        }

        match &k.action {
            KeyAction::Shift => {
                let col = if state.shift != ShiftMode::Lower { accent } else { white };
                draw_shift_icon(batch, cx, cy, d, col, state.shift);
            }
            KeyAction::Backspace => {
                draw_backspace_icon(batch, cx, cy, d, if is_pressed { white } else { Rgba::hex(0xCCCCCC) });
            }
            KeyAction::ToggleEmoji => {
                draw_smiley_icon(batch, cx, cy, 8.5 * d, d, if is_pressed { accent } else { quiet });
            }
            KeyAction::Space => {
                // Subtle Holo accent bar centered at bottom of spacebar
                batch.rect(Rect::new(cx - 18.0 * d, ky + kh - 6.0 * d, 36.0 * d, 2.0 * d), accent.with_alpha(0.85), 1.0 * d);
            }
            KeyAction::Enter => {
                if k.label == "↵" {
                    draw_enter_icon(batch, cx, cy, d, Rgba::hex(BLACK));
                } else {
                    let em = 11.5 * d;
                    let tw = r.measure(&k.label, em, kw - 6.0 * d, Weight::Bold);
                    r.text(gl, batch, &k.label, cx - tw * 0.5, cy + r.ascent(em) * 0.5 - 0.5 * d, em, kw - 6.0 * d, Rgba::hex(BLACK), Weight::Bold);
                }
            }
            KeyAction::SwitchPage(_) => {
                let em = 12.5 * d;
                let tw = r.measure(&k.label, em, kw - 4.0 * d, Weight::Medium);
                r.text(gl, batch, &k.label, cx - tw * 0.5, cy + r.ascent(em) * 0.5 - 0.5 * d, em, kw - 4.0 * d, Rgba::hex(0xCCCCCC), Weight::Medium);
            }
            KeyAction::Char(_) => {
                let em = if k.is_fn { 19.0 * d } else { 21.0 * d };
                let weight = if k.is_fn { Weight::Regular } else { Weight::Light };
                let tw = r.measure(&k.label, em, kw - 4.0 * d, weight);
                r.text(gl, batch, &k.label, cx - tw * 0.5, cy + r.ascent(em) * 0.5 - 0.5 * d, em, kw - 4.0 * d, white, weight);
            }
        }
    }
}

fn draw_clipboard_panel(
    gl: &glow::Context,
    r: &mut Renderer,
    batch: &mut Batch,
    state: &KeyboardState,
    layout: &KeyLayout,
    accent: Rgba,
    white: Rgba,
    quiet: Rgba,
) {
    let d = layout.d;
    let (bx, by, bw, bh) = layout.body;
    let pad = 8.0 * d;
    let bar_h = 36.0 * d;
    let list_y = by + bar_h + 10.0 * d;

    // Clips list first (so action bar covers top overflow)
    let row_h = 52.0 * d;
    if state.clips.items().is_empty() {
        let msg = "Clipboard is empty — tap COPY or copy any text";
        let em = 13.0 * d;
        let mw = r.measure(msg, em, bw - 24.0 * d, Weight::Regular);
        r.text(gl, batch, msg, bx + (bw - mw) * 0.5, list_y + 44.0 * d, em, bw - 24.0 * d, quiet, Weight::Regular);
    } else {
        let mut cy = list_y - state.clip_scroll;
        for item in state.clips.items() {
            if cy + row_h >= list_y - 4.0 * d && cy <= by + bh {
                let card = Rect::new(bx + pad, cy, bw - 2.0 * pad, row_h - 6.0 * d);
                batch.rect(card, Rgba::hex(CARD_BG), 2.0 * d);
                batch.outline(card, Rgba::hex(ROW_LINE), 2.0 * d, 1.0 * d);
                if item.pinned {
                    batch.rect(Rect::new(card.x, card.y, 3.0 * d, card.h), accent, 0.0);
                }
                let one_line = item.text.replace('\n', " ");
                let em = 13.5 * d;
                r.text(gl, batch, &one_line, card.x + 10.0 * d, card.y + card.h * 0.5 + r.ascent(em) * 0.5 - 0.5 * d, em, card.w - 92.0 * d, white, Weight::Regular);

                // Pin button (★ / ☆)
                let pin_lbl = if item.pinned { "PIN" } else { "pin" };
                let pem = 11.0 * d;
                r.text(gl, batch, pin_lbl, card.x + card.w - 74.0 * d, card.y + card.h * 0.5 + r.ascent(pem) * 0.5 - 0.5 * d, pem, 34.0 * d, if item.pinned { accent } else { quiet }, if item.pinned { Weight::Bold } else { Weight::Regular });

                // Delete button (×)
                r.text(gl, batch, "\u{00D7}", card.x + card.w - 28.0 * d, card.y + card.h * 0.5 + r.ascent(18.0 * d) * 0.5 - 1.0 * d, 18.0 * d, 24.0 * d, quiet, Weight::Light);
            }
            cy += row_h;
        }
    }

    // Cover overflow above list and draw 4 action buttons: COPY | CUT | PASTE | CLEAR
    batch.rect(Rect::new(bx, by, bw, bar_h + 10.0 * d), Rgba::hex(SURFACE_BG), 0.0);
    let actions = [("COPY", white), ("CUT", quiet), ("PASTE", accent), ("CLEAR", Rgba::hex(0xFF6B6B))];
    let gap = 6.0 * d;
    let aw = (bw - 2.0 * pad - 3.0 * gap) / 4.0;
    let em = 11.5 * d;
    for (i, &(lbl, col)) in actions.iter().enumerate() {
        let ax = bx + pad + i as f32 * (aw + gap);
        let ay = by + 6.0 * d;
        batch.rect(Rect::new(ax, ay, aw, bar_h - 4.0 * d), Rgba::hex(FN_BG), 2.0 * d);
        batch.outline(Rect::new(ax, ay, aw, bar_h - 4.0 * d), Rgba::hex(ROW_LINE), 2.0 * d, 1.0 * d);
        let tw = r.measure_spaced(lbl, em, 0.5 * d, Weight::Bold);
        r.text_spaced(gl, batch, lbl, ax + (aw - tw) * 0.5, ay + (bar_h - 4.0 * d) * 0.5 + r.ascent(em) * 0.5 - 0.5 * d, em, 0.5 * d, aw, col, Weight::Bold);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_emoji_panel<F>(
    gl: &glow::Context,
    r: &mut Renderer,
    batch: &mut Batch,
    state: &KeyboardState,
    layout: &KeyLayout,
    accent: Rgba,
    white: Rgba,
    quiet: Rgba,
    failed_emoji: &mut HashSet<String>,
    rasterize_emoji: &mut F,
) where
    F: FnMut(&str, u32) -> Option<Vec<u8>>,
{
    let d = layout.d;
    let (bx, by, bw, bh) = layout.body;
    let cat_h = 36.0 * d;
    let foot_h = 40.0 * d;
    let grid_y = by + cat_h;
    let grid_h = (bh - cat_h - foot_h).max(40.0 * d);

    let cols = emoji_cols(layout);
    let cell_w = bw / cols as f32;
    let cell_h = 44.0 * d;
    let icon_s = 30.0 * d;

    let list = state.current_emoji_list();
    let mut rasterized_this_frame = 0;
    for (i, em) in list.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let cx = bx + col as f32 * cell_w + (cell_w - icon_s) * 0.5;
        let cy = grid_y + row as f32 * cell_h + (cell_h - icon_s) * 0.5 - state.emoji_scroll;
        if cy + icon_s < grid_y || cy > grid_y + grid_h {
            continue;
        }
        let uv = if let Some(u) = r.icon_uv(em) {
            Some(u)
        } else if !failed_emoji.contains(em) && rasterized_this_frame < 24 {
            rasterized_this_frame += 1;
            match rasterize_emoji(em, EMOJI_PX) {
                Some(px) if px.len() == (EMOJI_PX * EMOJI_PX * 4) as usize => {
                    r.icon(gl, em, &px, EMOJI_PX, EMOJI_PX);
                    r.icon_uv(em)
                }
                _ => {
                    failed_emoji.insert(em.clone());
                    None
                }
            }
        } else {
            None
        };
        if let Some(uv) = uv {
            batch.image(Rect::new(cx, cy, icon_s, icon_s), uv, 0.0, 1.0);
        }
    }

    // Category tabs bar (covers scroll overflow at top)
    batch.rect(Rect::new(bx, by, bw, cat_h), Rgba::hex(TOP_BAR_BG), 0.0);
    batch.rect(Rect::new(bx, by + cat_h - 1.0 * d, bw, 1.0 * d), Rgba::hex(DIVIDER), 0.0);
    let n = EmojiCategory::ALL.len();
    let tw_tab = bw / n as f32;
    for (i, &cat) in EmojiCategory::ALL.iter().enumerate() {
        let tx = bx + i as f32 * tw_tab;
        let on = state.emoji_cat == cat;
        if on {
            batch.rect(Rect::new(tx + 4.0 * d, by + cat_h - 3.0 * d, tw_tab - 8.0 * d, 2.0 * d), accent, 0.0);
        }
        let lbl = cat.label();
        if cat == EmojiCategory::Recent {
            let em = 11.0 * d;
            let lw = r.measure_spaced(lbl, em, 0.4 * d, Weight::Bold);
            r.text_spaced(gl, batch, lbl, tx + (tw_tab - lw) * 0.5, by + cat_h * 0.5 + r.ascent(em) * 0.5 - 0.5 * d, em, 0.4 * d, tw_tab, if on { accent } else { quiet }, Weight::Bold);
        } else {
            let uv = if let Some(u) = r.icon_uv(lbl) {
                Some(u)
            } else if !failed_emoji.contains(lbl) {
                match rasterize_emoji(lbl, EMOJI_PX) {
                    Some(px) if px.len() == (EMOJI_PX * EMOJI_PX * 4) as usize => {
                        r.icon(gl, lbl, &px, EMOJI_PX, EMOJI_PX);
                        r.icon_uv(lbl)
                    }
                    _ => {
                        failed_emoji.insert(lbl.to_string());
                        None
                    }
                }
            } else {
                None
            };
            if let Some(uv) = uv {
                let s = 20.0 * d;
                batch.image(Rect::new(tx + (tw_tab - s) * 0.5, by + (cat_h - s) * 0.5, s, s), uv, 0.0, if on { 1.0 } else { 0.72 });
            }
        }
    }

    // Bottom footer bar: ABC | ⌫
    let fy = by + bh - foot_h;
    batch.rect(Rect::new(bx, fy, bw, foot_h), Rgba::hex(TOP_BAR_BG), 0.0);
    batch.rect(Rect::new(bx, fy, bw, 1.0 * d), Rgba::hex(DIVIDER), 0.0);
    batch.rect(Rect::new(bx + bw * 0.5, fy + 8.0 * d, 1.0 * d, foot_h - 16.0 * d), Rgba::hex(ROW_LINE), 0.0);
    let em = 13.0 * d;
    let aw = r.measure_spaced("ABC", em, 0.6 * d, Weight::Bold);
    r.text_spaced(gl, batch, "ABC", bx + bw * 0.25 - aw * 0.5, fy + foot_h * 0.5 + r.ascent(em) * 0.5 - 0.5 * d, em, 0.6 * d, 80.0 * d, white, Weight::Bold);
    draw_backspace_icon(batch, bx + bw * 0.75, fy + foot_h * 0.5, d, quiet);
}

// --- Crisp Geometric Holo Icons ---

fn draw_shift_icon(batch: &mut Batch, cx: f32, cy: f32, d: f32, col: Rgba, mode: ShiftMode) {
    let t = 1.9 * d;
    let top = (cx, cy - 8.5 * d);
    let left = (cx - 8.0 * d, cy + 0.5 * d);
    let right = (cx + 8.0 * d, cy + 0.5 * d);
    holo::stroke(batch, top, left, t, col);
    holo::stroke(batch, top, right, t, col);
    holo::stroke(batch, left, (cx - 3.5 * d, cy + 0.5 * d), t, col);
    holo::stroke(batch, right, (cx + 3.5 * d, cy + 0.5 * d), t, col);
    holo::stroke(batch, (cx - 3.5 * d, cy + 0.5 * d), (cx - 3.5 * d, cy + 7.0 * d), t, col);
    holo::stroke(batch, (cx + 3.5 * d, cy + 0.5 * d), (cx + 3.5 * d, cy + 7.0 * d), t, col);
    holo::stroke(batch, (cx - 3.5 * d, cy + 7.0 * d), (cx + 3.5 * d, cy + 7.0 * d), t, col);
    if mode != ShiftMode::Lower {
        batch.rect(Rect::new(cx - 3.0 * d, cy - 0.5 * d, 6.0 * d, 7.0 * d), col, 0.0);
    }
    if mode == ShiftMode::CapsLock {
        batch.rect(Rect::new(cx - 6.0 * d, cy + 9.5 * d, 12.0 * d, 2.0 * d), col, 0.0);
    }
}

fn draw_backspace_icon(batch: &mut Batch, cx: f32, cy: f32, d: f32, col: Rgba) {
    let t = 1.7 * d;
    let tip = (cx - 10.0 * d, cy);
    let tl = (cx - 4.0 * d, cy - 6.5 * d);
    let tr = (cx + 9.5 * d, cy - 6.5 * d);
    let br = (cx + 9.5 * d, cy + 6.5 * d);
    let bl = (cx - 4.0 * d, cy + 6.5 * d);
    holo::stroke(batch, tip, tl, t, col);
    holo::stroke(batch, tl, tr, t, col);
    holo::stroke(batch, tr, br, t, col);
    holo::stroke(batch, br, bl, t, col);
    holo::stroke(batch, bl, tip, t, col);
    // Inner X
    holo::stroke(batch, (cx - 0.5 * d, cy - 3.0 * d), (cx + 5.5 * d, cy + 3.0 * d), t, col);
    holo::stroke(batch, (cx + 5.5 * d, cy - 3.0 * d), (cx - 0.5 * d, cy + 3.0 * d), t, col);
}

fn draw_smiley_icon(batch: &mut Batch, cx: f32, cy: f32, r: f32, d: f32, col: Rgba) {
    batch.outline(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), col, r, 1.6 * d);
    batch.circle(cx - r * 0.34, cy - r * 0.22, 1.3 * d, col);
    batch.circle(cx + r * 0.34, cy - r * 0.22, 1.3 * d, col);
    holo::stroke(batch, (cx - r * 0.38, cy + r * 0.22), (cx, cy + r * 0.45), 1.5 * d, col);
    holo::stroke(batch, (cx, cy + r * 0.45), (cx + r * 0.38, cy + r * 0.22), 1.5 * d, col);
}

fn draw_gear_icon(batch: &mut Batch, cx: f32, cy: f32, r: f32, d: f32, col: Rgba) {
    let ir = r * 0.65;
    batch.outline(Rect::new(cx - ir, cy - ir, ir * 2.0, ir * 2.0), col, ir, 1.7 * d);
    for i in 0..6 {
        let a = i as f32 * std::f32::consts::FRAC_PI_3;
        let (s, c) = a.sin_cos();
        holo::stroke(batch, (cx + c * r * 0.72, cy + s * r * 0.72), (cx + c * r * 1.12, cy + s * r * 1.12), 2.0 * d, col);
    }
}

fn draw_enter_icon(batch: &mut Batch, cx: f32, cy: f32, d: f32, col: Rgba) {
    let t = 2.1 * d;
    // Right vertical stem down into horizontal shaft pointing left
    let top_r = (cx + 8.5 * d, cy - 6.0 * d);
    let corner = (cx + 8.5 * d, cy + 2.5 * d);
    let tip = (cx - 8.5 * d, cy + 2.5 * d);
    holo::stroke(batch, top_r, corner, t, col);
    holo::stroke(batch, corner, tip, t, col);
    holo::stroke(batch, tip, (cx - 3.0 * d, cy - 3.0 * d), t, col);
    holo::stroke(batch, tip, (cx - 3.0 * d, cy + 8.0 * d), t, col);
}
