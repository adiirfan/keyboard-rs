//! Pure-Rust IME state machine: multi-touch rollover, Gboard long-press digits/punctuation,
//! spacebar cursor scrubbing, backspace repeat + word-swipe delete, local word suggestions,
//! clipboard history panel, and color emoji panel.

use std::time::{Duration, Instant};

use crate::clipboard::ClipboardStore;
use crate::dict::LocalDict;
use crate::emoji::{EmojiCategory, RecentEmoji};
use crate::layout::{EnterKind, KeyAction, KeyLayout, Page, R4, ShiftMode, inside, squared_dist_to_rect};
use crate::settings::Settings;

const LONG_PRESS_MS: u64 = 290;
const REPEAT_DELAY_MS: u64 = 360;
const REPEAT_STEP_MS: u64 = 55;
const DOUBLE_TAP_MS: u64 = 340;
const TOAST_MS: u64 = 1600;

/// Bitflags describing the active Android `EditorInfo` input field.
pub const INPUT_FLAG_NO_LEARNING: u32 = 1 << 0;
pub const INPUT_FLAG_NO_SUGGESTIONS: u32 = 1 << 1;
pub const INPUT_FLAG_NO_AUTO_CAP: u32 = 1 << 2;
pub const INPUT_FLAG_NUMERIC: u32 = 1 << 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Keys,
    Clipboard,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchKind {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub struct PointerEvent {
    pub id: i32,
    pub kind: TouchKind,
    pub x: f32,
    pub y: f32,
    pub t: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundKind {
    Standard,
    Space,
    Delete,
    Return,
}

/// Output commands emitted by `KeyboardState` for Android's `InputConnection` / service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeCmd {
    Commit(String),
    DeleteChars(usize),
    DeleteWord,
    MoveCursor(i32),
    EnterAction,
    CopySelection,
    CutSelection,
    PasteClipboard,
    Vibrate,
    PlaySound(SoundKind),
    OpenSettings,
    PersistDict,
    PersistClips,
    PersistEmoji,
}

#[derive(Clone, Debug)]
pub struct KeyPopup {
    pub anchor: R4,
    pub label: String,
    pub long_pressed: bool,
}

#[derive(Clone, Debug)]
struct ActivePointer {
    id: i32,
    start_key_idx: Option<usize>,
    key_idx: Option<usize>,
    start_x: f32,
    start_y: f32,
    last_x: f32,
    down_at: Instant,
    long_fired: bool,
    moved_away: bool,
    last_repeat: Instant,
    cursor_scrubbed: bool,
    word_swiped: bool,
    /// Top bar suggestion index if touch started on a suggestion slot.
    suggestion_idx: Option<usize>,
}

pub struct KeyboardState {
    pub settings: Settings,
    pub dict: LocalDict,
    pub clips: ClipboardStore,
    pub recent_emoji: RecentEmoji,

    pub panel: Panel,
    pub page: Page,
    pub shift: ShiftMode,
    pub enter: EnterKind,
    pub input_flags: u32,
    pub emoji_cat: EmojiCategory,
    pub clip_scroll: f32,
    pub emoji_scroll: f32,

    /// Current word being typed (synced from typed chars / surrounding text).
    pub current_word: String,
    pub prev_word: Option<String>,
    pub suggestions: Vec<String>,
    pub toast: Option<(String, Instant)>,

    active: Vec<ActivePointer>,
    glide_path: Vec<(f32, f32)>,
    gliding: bool,
    last_glide_chars: usize,
    last_shift_tap: Option<Instant>,
    last_space_tap: Option<Instant>,
    last_committed_alnum: bool,
    scroll_drag: Option<(i32, f32, f32, bool)>, // (ptr_id, start_y, last_y, moved)
}

impl KeyboardState {
    pub fn new(settings: Settings, dict: LocalDict, clips: ClipboardStore, recent_emoji: RecentEmoji) -> KeyboardState {
        let mut st = KeyboardState {
            settings,
            dict,
            clips,
            recent_emoji,
            panel: Panel::Keys,
            page: Page::Alpha,
            shift: if settings.auto_cap { ShiftMode::Once } else { ShiftMode::Lower },
            enter: EnterKind::Enter,
            input_flags: 0,
            emoji_cat: EmojiCategory::Recent,
            clip_scroll: 0.0,
            emoji_scroll: 0.0,
            current_word: String::new(),
            prev_word: None,
            suggestions: Vec::new(),
            toast: None,
            active: Vec::new(),
            glide_path: Vec::new(),
            gliding: false,
            last_glide_chars: 0,
            last_shift_tap: None,
            last_space_tap: None,
            last_committed_alnum: false,
            scroll_drag: None,
        };
        st.refresh_suggestions();
        st
    }

    pub fn learning_disabled(&self) -> bool {
        (self.input_flags & INPUT_FLAG_NO_LEARNING) != 0
    }

    pub fn suggestions_disabled(&self) -> bool {
        (self.input_flags & INPUT_FLAG_NO_SUGGESTIONS) != 0
    }

    pub fn auto_cap_enabled(&self) -> bool {
        self.settings.auto_cap && (self.input_flags & INPUT_FLAG_NO_AUTO_CAP) == 0
    }

    /// Called when Android binds the keyboard to a new text field (`onStartInputView`).
    pub fn on_start_input(&mut self, ime_action: i32, input_flags: u32, text_before_cursor: &str) {
        self.enter = EnterKind::from_ime_action(ime_action);
        self.input_flags = input_flags;
        self.panel = Panel::Keys;
        self.page = if (input_flags & INPUT_FLAG_NUMERIC) != 0 { Page::Sym1 } else { Page::Alpha };
        self.active.clear();
        self.glide_path.clear();
        self.gliding = false;
        self.last_glide_chars = 0;
        self.scroll_drag = None;
        if self.suggestions_disabled() {
            self.current_word.clear();
            self.prev_word = None;
            self.suggestions.clear();
            self.last_committed_alnum = false;
            if self.shift != ShiftMode::CapsLock {
                self.shift = if self.auto_cap_enabled() { ShiftMode::Once } else { ShiftMode::Lower };
            }
        } else {
            self.sync_context(text_before_cursor);
        }
    }

    pub fn sync_context(&mut self, before: &str) {
        // Extract trailing word fragment + previous word from text before cursor.
        let word: String = before
            .chars()
            .rev()
            .take_while(|c| c.is_alphabetic() || *c == '\'' || *c == '-')
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let rest = &before[..before.len().saturating_sub(word.len())];
        let prev = rest
            .split_whitespace()
            .next_back()
            .map(|w| w.trim_matches(|c: char| !c.is_alphabetic()))
            .filter(|w| !w.is_empty())
            .map(String::from);
        self.current_word = word;
        self.prev_word = prev;
        self.last_committed_alnum = before.chars().next_back().is_some_and(char::is_alphanumeric);

        if self.shift != ShiftMode::CapsLock {
            if self.auto_cap_enabled() {
                let t = before.trim_end();
                let sentence_start = t.is_empty()
                    || (before.ends_with(' ') && (t.ends_with('.') || t.ends_with('!') || t.ends_with('?')))
                    || before.ends_with('\n');
                self.shift = if sentence_start { ShiftMode::Once } else { ShiftMode::Lower };
            } else {
                self.shift = ShiftMode::Lower;
            }
        }
        self.refresh_suggestions();
    }

    pub fn refresh_suggestions(&mut self) {
        if self.suggestions_disabled() {
            self.suggestions.clear();
            return;
        }
        self.suggestions = self.dict.suggest(&self.current_word, self.prev_word.as_deref());
    }

    pub fn pressed_keys(&self) -> Vec<usize> {
        self.active.iter().filter_map(|p| p.key_idx).collect()
    }

    pub fn glide_trail(&self) -> &[(f32, f32)] {
        if self.gliding { &self.glide_path } else { &[] }
    }

    pub fn popup(&self, layout: &KeyLayout) -> Option<KeyPopup> {
        if !self.settings.key_popups || self.panel != Panel::Keys || self.gliding {
            return None;
        }
        let p = self.active.last()?;
        let idx = p.key_idx?;
        let k = layout.keys.get(idx)?;
        if k.is_fn || matches!(k.action, KeyAction::Space) {
            return None;
        }
        let label = if p.long_fired {
            k.long_press.map(String::from).unwrap_or_else(|| k.label.clone())
        } else {
            k.label.clone()
        };
        Some(KeyPopup { anchor: k.rect, label, long_pressed: p.long_fired })
    }

    pub fn on_clipboard_changed(&mut self, text: &str) -> bool {
        self.clips.push(text)
    }

    pub fn on_window_hidden(&mut self) {
        self.active.clear();
        self.glide_path.clear();
        self.gliding = false;
        self.last_glide_chars = 0;
        self.scroll_drag = None;
        self.toast = None;
    }

    pub fn next_timer_ms(&self, layout: Option<&KeyLayout>, now: Instant) -> Option<u64> {
        let mut soonest: Option<u64> = None;
        for p in &self.active {
            if p.suggestion_idx.is_some() {
                if !p.long_fired {
                    let target = p.down_at + Duration::from_millis(550);
                    let rem = target.saturating_duration_since(now).as_millis() as u64;
                    soonest = Some(soonest.map_or(rem, |s| s.min(rem)));
                }
                continue;
            }
            let Some(lay) = layout else { continue };
            let Some(kidx) = p.key_idx else { continue };
            let Some(key) = lay.keys.get(kidx) else { continue };
            if key.action == KeyAction::Backspace {
                if !p.word_swiped {
                    let target = if !p.long_fired {
                        p.down_at + Duration::from_millis(REPEAT_DELAY_MS)
                    } else {
                        p.last_repeat + Duration::from_millis(REPEAT_STEP_MS)
                    };
                    let rem = target.saturating_duration_since(now).as_millis() as u64;
                    soonest = Some(soonest.map_or(rem, |s| s.min(rem)));
                }
            } else if key.long_press.is_some() && !p.long_fired && !p.moved_away && !self.gliding {
                let target = p.down_at + Duration::from_millis(LONG_PRESS_MS);
                let rem = target.saturating_duration_since(now).as_millis() as u64;
                soonest = Some(soonest.map_or(rem, |s| s.min(rem)));
            }
        }
        if let Some((_, at)) = &self.toast {
            let target = *at + Duration::from_millis(TOAST_MS);
            let rem = target.saturating_duration_since(now).as_millis() as u64;
            soonest = Some(soonest.map_or(rem, |s| s.min(rem)));
        }
        soonest
    }

    pub fn tick(&mut self, layout: &KeyLayout, now: Instant) -> (bool, Vec<ImeCmd>) {
        let mut redraw = false;
        let mut cmds = Vec::new();
        if let Some((_, at)) = &self.toast
            && now >= *at + Duration::from_millis(TOAST_MS)
        {
            self.toast = None;
            redraw = true;
        }

        let mut forgot: Option<String> = None;
        for p in &mut self.active {
            // Long-press on suggestion -> forget word from local dictionary.
            if let Some(si) = p.suggestion_idx {
                if !p.long_fired && now >= p.down_at + Duration::from_millis(550) {
                    p.long_fired = true;
                    if let Some(w) = self.suggestions.get(si).cloned() {
                        forgot = Some(w);
                    }
                    redraw = true;
                }
                continue;
            }
            let Some(kidx) = p.key_idx else { continue };
            let Some(key) = layout.keys.get(kidx) else { continue };
            if key.action == KeyAction::Backspace {
                if !p.word_swiped {
                    let due = if !p.long_fired {
                        p.down_at + Duration::from_millis(REPEAT_DELAY_MS)
                    } else {
                        p.last_repeat + Duration::from_millis(REPEAT_STEP_MS)
                    };
                    if now >= due {
                        p.long_fired = true;
                        p.last_repeat = now;
                        cmds.push(ImeCmd::DeleteChars(1));
                        if self.current_word.pop().is_none() {
                            self.prev_word = None;
                        }
                        redraw = true;
                    }
                }
            } else if key.long_press.is_some()
                && !p.long_fired
                && !p.moved_away
                && !self.gliding
                && now >= p.down_at + Duration::from_millis(LONG_PRESS_MS)
            {
                p.long_fired = true;
                if self.settings.haptics {
                    cmds.push(ImeCmd::Vibrate);
                }
                redraw = true;
            }
        }
        if let Some(w) = forgot {
            self.dict.forget(&w);
            self.refresh_suggestions();
            self.toast = Some((format!("Forgot \"{w}\""), now));
            cmds.push(ImeCmd::PersistDict);
            if self.settings.haptics {
                cmds.push(ImeCmd::Vibrate);
            }
        } else if !cmds.is_empty() {
            self.refresh_suggestions();
        }
        (redraw, cmds)
    }

    pub fn pointer(&mut self, layout: &KeyLayout, ev: PointerEvent) -> Vec<ImeCmd> {
        let mut cmds = Vec::new();
        let d = layout.d;

        match ev.kind {
            TouchKind::Down => {
                // Top bar hit?
                if inside(layout.top_bar, ev.x, ev.y) {
                    self.handle_top_bar_down(layout, ev, &mut cmds);
                    return cmds;
                }
                if self.panel == Panel::Clipboard {
                    self.scroll_drag = Some((ev.id, ev.y, ev.y, false));
                    return cmds;
                }
                if self.panel == Panel::Emoji {
                    self.scroll_drag = Some((ev.id, ev.y, ev.y, false));
                    return cmds;
                }

                // Multi-touch fast typing rollover: commit any earlier Char or Space key already down
                // (so fast two-thumb typing never scrambles "the quick" into "theq uick").
                let mut to_commit = Vec::new();
                self.active.retain(|p| {
                    if let Some(ki) = p.key_idx
                        && !p.cursor_scrubbed
                        && let Some(k) = layout.keys.get(ki)
                        && matches!(k.action, KeyAction::Char(_) | KeyAction::Space)
                    {
                        to_commit.push((ki, p.long_fired));
                        return false;
                    }
                    true
                });
                if !to_commit.is_empty() {
                    self.glide_path.clear();
                    self.gliding = false;
                }
                for (ki, lp) in to_commit {
                    self.fire_key(layout, ki, lp, ev.t, &mut cmds);
                }

                let weights = if !self.suggestions_disabled() && self.page == Page::Alpha && !self.current_word.is_empty() {
                    self.dict.next_char_weights(&self.current_word)
                } else {
                    [0.0; 26]
                };
                let key_idx = layout.hit_key_weighted(ev.x, ev.y, &weights);
                if let Some(ki) = key_idx {
                    if self.settings.haptics {
                        cmds.push(ImeCmd::Vibrate);
                    }
                    if self.settings.sound
                        && let Some(k) = layout.keys.get(ki)
                    {
                        let sk = match k.action {
                            KeyAction::Space => SoundKind::Space,
                            KeyAction::Backspace => SoundKind::Delete,
                            KeyAction::Enter => SoundKind::Return,
                            _ => SoundKind::Standard,
                        };
                        cmds.push(ImeCmd::PlaySound(sk));
                    }
                    if self.settings.glide_typing
                        && !self.suggestions_disabled()
                        && self.page == Page::Alpha
                        && layout.keys.get(ki).is_some_and(|k| matches!(&k.action, KeyAction::Char(s) if s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic()))
                    {
                        self.glide_path.clear();
                        self.glide_path.push((ev.x, ev.y));
                        self.gliding = false;
                    }
                }
                self.active.push(ActivePointer {
                    id: ev.id,
                    start_key_idx: key_idx,
                    key_idx,
                    start_x: ev.x,
                    start_y: ev.y,
                    last_x: ev.x,
                    down_at: ev.t,
                    long_fired: false,
                    moved_away: false,
                    last_repeat: ev.t,
                    cursor_scrubbed: false,
                    word_swiped: false,
                    suggestion_idx: None,
                });
            }
            TouchKind::Move => {
                if let Some((pid, sy, ref mut ly, ref mut moved)) = self.scroll_drag
                    && pid == ev.id
                {
                    let dy = ev.y - *ly;
                    *ly = ev.y;
                    if (ev.y - sy).abs() > 10.0 * d {
                        *moved = true;
                    }
                    if *moved {
                        if self.panel == Panel::Clipboard {
                            let max_s = (self.clips.items().len() as f32 * 52.0 * d - (layout.body.3 - 48.0 * d)).max(0.0);
                            self.clip_scroll = (self.clip_scroll - dy).clamp(0.0, max_s);
                        } else if self.panel == Panel::Emoji {
                            let count = self.current_emoji_list().len();
                            let cols = emoji_cols(layout);
                            let rows = count.div_ceil(cols);
                            let max_s = (rows as f32 * 44.0 * d - (layout.body.3 - 82.0 * d)).max(0.0);
                            self.emoji_scroll = (self.emoji_scroll - dy).clamp(0.0, max_s);
                        }
                    }
                    return cmds;
                }

                if let Some(p) = self.active.iter_mut().find(|p| p.id == ev.id) {
                    if let Some(kidx) = p.key_idx
                        && let Some(key) = layout.keys.get(kidx)
                    {
                        // Spacebar horizontal cursor scrubbing (Gboard-style).
                        if key.action == KeyAction::Space && self.settings.cursor_swipe {
                            let step = 14.0 * d;
                            let total_dx = ev.x - p.start_x;
                            if total_dx.abs() > step {
                                p.cursor_scrubbed = true;
                            }
                            if p.cursor_scrubbed {
                                let delta = ev.x - p.last_x;
                                let steps = (delta / step).trunc() as i32;
                                if steps != 0 {
                                    p.last_x += steps as f32 * step;
                                    cmds.push(ImeCmd::MoveCursor(steps));
                                    if self.settings.haptics {
                                        cmds.push(ImeCmd::Vibrate);
                                    }
                                    self.current_word.clear();
                                    self.refresh_suggestions();
                                }
                            }
                            return cmds;
                        }
                        // Swipe-left from Backspace to delete whole word!
                        if key.action == KeyAction::Backspace && !p.word_swiped {
                            if ev.x - p.start_x < -34.0 * d && (ev.y - p.start_y).abs() < 40.0 * d {
                                p.word_swiped = true;
                                p.long_fired = true;
                                cmds.push(ImeCmd::DeleteWord);
                                self.current_word.clear();
                                self.refresh_suggestions();
                                if self.settings.haptics {
                                    cmds.push(ImeCmd::Vibrate);
                                }
                            }
                            return cmds;
                        }
                        // Live key tracking + swipe-to-type (glide typing):
                        // Before glide engages (>= 38dp onto a different letter than start_key_idx),
                        // always live-track the Char key under the thumb (just like Gboard/LatinIME),
                        // so initial thumb-heel grazes on ACTION_DOWN settle cleanly onto the intended key!
                        if !p.long_fired && matches!(key.action, KeyAction::Char(_)) {
                            let moved_from_start = (ev.x - p.start_x).hypot(ev.y - p.start_y);
                            if moved_from_start >= 16.0 * d {
                                p.moved_away = true;
                            }
                            let hit_now = layout.hit_key(ev.x, ev.y);
                            if self.settings.glide_typing && self.page == Page::Alpha && !self.glide_path.is_empty() {
                                let last = *self.glide_path.last().unwrap();
                                if (ev.x - last.0).hypot(ev.y - last.1) >= 4.0 * d {
                                    self.glide_path.push((ev.x, ev.y));
                                    if self.glide_path.len() > 200 {
                                        self.glide_path.remove(0);
                                    }
                                }
                                let hit_other_letter = hit_now.is_some_and(|nk| {
                                    p.start_key_idx != Some(nk)
                                        && layout.keys.get(nk).is_some_and(|k| {
                                            matches!(&k.action, KeyAction::Char(s) if s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic())
                                        })
                                });
                                if moved_from_start >= 38.0 * d && hit_other_letter {
                                    self.gliding = true;
                                }
                            }
                            // Simple Keyboard / AOSP keyHysteresisDistance (5.0dp from hitbox edge):
                            // Prevents micro-jitter on lift-off while letting intentional thumb
                            // adjustments slide cleanly onto the target key.
                            let hyst2 = (5.0 * d) * (5.0 * d);
                            if !self.gliding
                                && let Some(nk) = hit_now
                                && nk != kidx
                                && squared_dist_to_rect(key.hitbox, ev.x, ev.y) >= hyst2
                                && layout.keys.get(nk).is_some_and(|k| matches!(k.action, KeyAction::Char(_)))
                            {
                                p.key_idx = Some(nk);
                                if !self.settings.glide_typing {
                                    p.down_at = ev.t;
                                }
                            }
                        }
                    }
                }
            }
            TouchKind::Up => {
                if let Some((pid, _, _, moved)) = self.scroll_drag.take()
                    && pid == ev.id
                {
                    if !moved {
                        if self.panel == Panel::Clipboard {
                            self.tap_clipboard(layout, ev.x, ev.y, ev.t, &mut cmds);
                        } else if self.panel == Panel::Emoji {
                            self.tap_emoji(layout, ev.x, ev.y, &mut cmds);
                        }
                    }
                    return cmds;
                }

                if let Some(pos) = self.active.iter().position(|p| p.id == ev.id) {
                    let p = self.active.remove(pos);
                    if let Some(si) = p.suggestion_idx {
                        if !p.long_fired {
                            self.apply_suggestion(si, &mut cmds);
                        }
                        return cmds;
                    }
                    if p.cursor_scrubbed || p.word_swiped {
                        self.glide_path.clear();
                        self.gliding = false;
                        return cmds;
                    }
                    if self.gliding {
                        let mut path = std::mem::take(&mut self.glide_path);
                        path.push((ev.x, ev.y));
                        self.gliding = false;
                        if !self.finish_glide(layout, &path, &mut cmds)
                            && let Some(kidx) = p.key_idx
                        {
                            self.fire_key(layout, kidx, false, ev.t, &mut cmds);
                        }
                        return cmds;
                    }
                    self.glide_path.clear();
                    // AOSP LatinIME `onUpEventInternal`: commit the hysteresis-stabilized `p.key_idx`
                    // (never letting last-millisecond lift-off roll jump to a neighboring key!).
                    if let Some(kidx) = p.key_idx {
                        let is_bs = layout.keys.get(kidx).is_some_and(|k| k.action == KeyAction::Backspace);
                        if !(is_bs && p.long_fired) {
                            self.fire_key(layout, kidx, p.long_fired, ev.t, &mut cmds);
                        }
                    }
                }
            }
            TouchKind::Cancel => {
                self.active.retain(|p| p.id != ev.id);
                self.glide_path.clear();
                self.gliding = false;
                if self.scroll_drag.is_some_and(|(pid, _, _, _)| pid == ev.id) {
                    self.scroll_drag = None;
                }
            }
        }
        cmds
    }

    fn handle_top_bar_down(&mut self, layout: &KeyLayout, ev: PointerEvent, cmds: &mut Vec<ImeCmd>) {
        let d = layout.d;
        let btn_w = 46.0 * d;
        // Left 3 quick Holo tabs: [CLIP] [☺] [⚙] (or [ABC] when in Clip/Emoji)
        if ev.x < btn_w {
            self.panel = if self.panel == Panel::Clipboard { Panel::Keys } else { Panel::Clipboard };
            self.clip_scroll = 0.0;
            if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
            return;
        }
        if ev.x < btn_w * 2.0 {
            self.panel = if self.panel == Panel::Emoji { Panel::Keys } else { Panel::Emoji };
            self.emoji_scroll = 0.0;
            if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
            return;
        }
        if ev.x >= layout.width - 40.0 * d {
            cmds.push(ImeCmd::OpenSettings);
            if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
            return;
        }
        // Remaining space: 3 suggestion slots OR ICS quick-punctuation strip (! ? , : ;) when idle!
        let sx = btn_w * 2.0 + 4.0 * d;
        let sw = (layout.width - sx - 42.0 * d).max(1.0);
        if ev.x >= sx && ev.x < sx + sw {
            if self.suggestions.is_empty() {
                const QUICK_PUNCT: [&str; 5] = ["!", "?", ",", ":", ";"];
                let idx = (((ev.x - sx) / (sw / QUICK_PUNCT.len() as f32)) as usize).min(QUICK_PUNCT.len() - 1);
                cmds.push(ImeCmd::Commit(QUICK_PUNCT[idx].to_string()));
                if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
                if self.settings.sound { cmds.push(ImeCmd::PlaySound(SoundKind::Standard)); }
                self.last_committed_alnum = false;
                return;
            }
            let count = self.suggestions.len().min(3);
            let idx = (((ev.x - sx) / (sw / count as f32)) as usize).min(count - 1);
            self.active.push(ActivePointer {
                id: ev.id,
                start_key_idx: None,
                key_idx: None,
                start_x: ev.x,
                start_y: ev.y,
                last_x: ev.x,
                down_at: ev.t,
                long_fired: false,
                moved_away: false,
                last_repeat: ev.t,
                cursor_scrubbed: false,
                word_swiped: false,
                suggestion_idx: Some(idx),
            });
        }
    }

    fn finish_glide(&mut self, layout: &KeyLayout, path: &[(f32, f32)], cmds: &mut Vec<ImeCmd>) -> bool {
        let candidates = crate::glide::decode(layout, path, &self.dict);
        let Some(top_raw) = candidates.first() else { return false };
        let shift = self.shift;
        let fmt = |w: &str| match shift {
            ShiftMode::CapsLock => w.to_uppercase(),
            ShiftMode::Once => {
                let mut ch = w.chars();
                match ch.next() {
                    Some(c) => c.to_uppercase().to_string() + ch.as_str(),
                    None => String::new(),
                }
            }
            ShiftMode::Lower => w.to_string(),
        };
        let top = fmt(top_raw);
        let prefix_space = if self.last_committed_alnum && self.current_word.is_empty() { " " } else { "" };
        self.commit_boundary_word(cmds);
        cmds.push(ImeCmd::Commit(format!("{prefix_space}{top}")));
        if self.settings.haptics {
            cmds.push(ImeCmd::Vibrate);
        }
        if self.settings.sound {
            cmds.push(ImeCmd::PlaySound(SoundKind::Standard));
        }
        if !self.learning_disabled() {
            self.dict.learn(top_raw, self.prev_word.as_deref());
            cmds.push(ImeCmd::PersistDict);
            self.prev_word = Some(top_raw.clone());
        } else {
            self.prev_word = None;
        }
        self.current_word.clear();
        self.last_glide_chars = top.chars().count();
        self.last_committed_alnum = true;
        if self.shift == ShiftMode::Once {
            self.shift = ShiftMode::Lower;
        }
        self.suggestions = candidates.iter().map(|w| fmt(w)).collect();
        true
    }

    fn apply_suggestion(&mut self, idx: usize, cmds: &mut Vec<ImeCmd>) {
        let Some(word) = self.suggestions.get(idx).cloned() else { return };
        let del = if !self.current_word.is_empty() {
            self.current_word.chars().count()
        } else {
            self.last_glide_chars
        };
        if del > 0 {
            cmds.push(ImeCmd::DeleteChars(del));
        }
        let trailing = if self.last_glide_chars > 0 && self.current_word.is_empty() { "" } else { " " };
        cmds.push(ImeCmd::Commit(format!("{word}{trailing}")));
        if self.settings.haptics {
            cmds.push(ImeCmd::Vibrate);
        }
        if self.settings.sound {
            cmds.push(ImeCmd::PlaySound(SoundKind::Standard));
        }
        if !self.learning_disabled() {
            self.dict.learn(&word, self.prev_word.as_deref());
            cmds.push(ImeCmd::PersistDict);
            self.prev_word = Some(word);
        } else {
            self.prev_word = None;
        }
        self.current_word.clear();
        self.last_glide_chars = 0;
        self.last_committed_alnum = trailing.is_empty();
        if self.shift == ShiftMode::Once {
            self.shift = ShiftMode::Lower;
        }
        self.refresh_suggestions();
    }

    fn fire_key(&mut self, layout: &KeyLayout, kidx: usize, long_pressed: bool, now: Instant, cmds: &mut Vec<ImeCmd>) {
        self.last_glide_chars = 0;
        let Some(key) = layout.keys.get(kidx) else { return };
        if long_pressed && let Some(alt) = key.long_press {
            self.commit_boundary_word(cmds);
            cmds.push(ImeCmd::Commit(alt.to_string()));
            self.last_committed_alnum = alt.chars().all(char::is_alphanumeric);
            self.refresh_suggestions();
            return;
        }

        match &key.action {
            KeyAction::Char(s) => {
                let is_word_ch = s.chars().all(|c| c.is_alphabetic() || c == '\'');
                if is_word_ch {
                    self.current_word.push_str(s);
                    self.last_committed_alnum = true;
                } else {
                    self.commit_boundary_word(cmds);
                    self.last_committed_alnum = s.chars().all(char::is_alphanumeric);
                }
                cmds.push(ImeCmd::Commit(s.clone()));
                if self.page == Page::Alpha && self.shift == ShiftMode::Once && is_word_ch {
                    self.shift = ShiftMode::Lower;
                }
                self.last_space_tap = None;
                self.refresh_suggestions();
            }
            KeyAction::Shift => {
                let double = self.last_shift_tap.is_some_and(|t| now.duration_since(t) <= Duration::from_millis(DOUBLE_TAP_MS));
                self.shift = match self.shift {
                    ShiftMode::Lower => ShiftMode::Once,
                    ShiftMode::Once if double => ShiftMode::CapsLock,
                    ShiftMode::Once => ShiftMode::Lower,
                    ShiftMode::CapsLock => ShiftMode::Lower,
                };
                self.last_shift_tap = Some(now);
            }
            KeyAction::Backspace => {
                cmds.push(ImeCmd::DeleteChars(1));
                self.current_word.pop();
                self.last_space_tap = None;
                self.refresh_suggestions();
            }
            KeyAction::Space => {
                // Gboard double-space for period.
                let double_space = self.settings.double_space_period
                    && !self.suggestions_disabled()
                    && self.last_space_tap.is_some_and(|t| now.duration_since(t) <= Duration::from_millis(DOUBLE_TAP_MS))
                    && self.current_word.is_empty()
                    && self.last_committed_alnum;
                if double_space {
                    cmds.push(ImeCmd::DeleteChars(1));
                    cmds.push(ImeCmd::Commit(". ".into()));
                    self.last_space_tap = None;
                    self.last_committed_alnum = false;
                    if self.auto_cap_enabled() && self.shift != ShiftMode::CapsLock {
                        self.shift = ShiftMode::Once;
                    }
                } else {
                    let had_word = !self.current_word.is_empty();
                    self.commit_boundary_word(cmds);
                    cmds.push(ImeCmd::Commit(" ".into()));
                    self.last_space_tap = if had_word || self.last_committed_alnum { Some(now) } else { None };
                    if self.page != Page::Alpha && (self.input_flags & INPUT_FLAG_NUMERIC) == 0 {
                        self.page = Page::Alpha;
                    }
                }
                self.refresh_suggestions();
            }
            KeyAction::Enter => {
                self.commit_boundary_word(cmds);
                cmds.push(ImeCmd::EnterAction);
                self.last_space_tap = None;
                self.last_committed_alnum = false;
                if self.auto_cap_enabled() && self.shift != ShiftMode::CapsLock {
                    self.shift = ShiftMode::Once;
                }
                self.refresh_suggestions();
            }
            KeyAction::SwitchPage(p) => {
                self.page = *p;
                self.last_space_tap = None;
            }
            KeyAction::ToggleEmoji => {
                self.panel = Panel::Emoji;
                self.emoji_scroll = 0.0;
            }
        }
    }

    fn commit_boundary_word(&mut self, cmds: &mut Vec<ImeCmd>) {
        if self.learning_disabled() {
            self.current_word.clear();
            self.prev_word = None;
            return;
        }
        if self.current_word.chars().count() >= 2 {
            let w = std::mem::take(&mut self.current_word);
            self.dict.learn(&w, self.prev_word.as_deref());
            self.prev_word = Some(w);
            cmds.push(ImeCmd::PersistDict);
        } else {
            self.current_word.clear();
        }
    }

    fn tap_clipboard(&mut self, layout: &KeyLayout, x: f32, y: f32, now: Instant, cmds: &mut Vec<ImeCmd>) {
        let d = layout.d;
        let (bx, by, bw, _) = layout.body;
        let bar_h = 38.0 * d;
        if y < by + bar_h + 6.0 * d {
            // 4 action buttons: COPY | CUT | PASTE | CLEAR
            let part = bw / 4.0;
            match (((x - bx) / part) as usize).min(3) {
                0 => {
                    cmds.push(ImeCmd::CopySelection);
                    self.toast = Some(("Copied selection".into(), now));
                }
                1 => {
                    cmds.push(ImeCmd::CutSelection);
                    self.toast = Some(("Cut selection".into(), now));
                }
                2 => {
                    cmds.push(ImeCmd::PasteClipboard);
                    self.panel = Panel::Keys;
                }
                _ => {
                    self.clips.clear_unpinned();
                    cmds.push(ImeCmd::PersistClips);
                    self.toast = Some(("Cleared unpinned clips".into(), now));
                }
            }
            if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
            return;
        }

        let list_y = by + bar_h + 10.0 * d;
        let row_h = 52.0 * d;
        let idx = ((y - list_y + self.clip_scroll) / row_h).floor() as isize;
        if idx < 0 || idx as usize >= self.clips.items().len() {
            return;
        }
        let item = self.clips.items()[idx as usize].clone();
        if x >= bx + bw - 42.0 * d {
            self.clips.remove(item.id);
            cmds.push(ImeCmd::PersistClips);
        } else if x >= bx + bw - 84.0 * d {
            self.clips.toggle_pin(item.id);
            cmds.push(ImeCmd::PersistClips);
        } else {
            self.commit_boundary_word(cmds);
            cmds.push(ImeCmd::Commit(item.text));
            self.panel = Panel::Keys;
        }
        if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
    }

    pub fn current_emoji_list(&self) -> Vec<String> {
        match self.emoji_cat {
            EmojiCategory::Recent => self.recent_emoji.items().to_vec(),
            other => other.static_items().iter().map(|s| (*s).to_string()).collect(),
        }
    }

    fn tap_emoji(&mut self, layout: &KeyLayout, x: f32, y: f32, cmds: &mut Vec<ImeCmd>) {
        let d = layout.d;
        let (bx, by, bw, bh) = layout.body;
        let cat_h = 36.0 * d;
        let foot_h = 40.0 * d;

        if y < by + cat_h {
            let n = EmojiCategory::ALL.len();
            let idx = (((x - bx) / (bw / n as f32)) as usize).min(n - 1);
            self.emoji_cat = EmojiCategory::ALL[idx];
            self.emoji_scroll = 0.0;
            if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
            return;
        }
        if y >= by + bh - foot_h {
            if x < bx + bw * 0.5 {
                self.panel = Panel::Keys;
            } else {
                cmds.push(ImeCmd::DeleteChars(1));
            }
            if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
            return;
        }

        let cols = emoji_cols(layout);
        let cell_w = bw / cols as f32;
        let cell_h = 44.0 * d;
        let col = ((x - bx) / cell_w).floor() as isize;
        let row = ((y - (by + cat_h) + self.emoji_scroll) / cell_h).floor() as isize;
        if col >= 0 && (col as usize) < cols && row >= 0 {
            let idx = row as usize * cols + col as usize;
            let list = self.current_emoji_list();
            if let Some(em) = list.get(idx) {
                self.commit_boundary_word(cmds);
                cmds.push(ImeCmd::Commit(em.clone()));
                self.recent_emoji.record(em);
                cmds.push(ImeCmd::PersistEmoji);
                if self.settings.haptics { cmds.push(ImeCmd::Vibrate); }
            }
        }
    }
}

pub fn emoji_cols(layout: &KeyLayout) -> usize {
    ((layout.body.2 / (46.0 * layout.d)).floor() as usize).clamp(6, 12)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_and_suggestion_completion_learns_words() {
        let mut st = KeyboardState::new(Settings::default(), LocalDict::default(), ClipboardStore::default(), RecentEmoji::default());
        st.dict.learn("keyboard", None);
        st.on_start_input(0, 0, "");
        let lay = KeyLayout::build(1080.0, 780.0, 3.0, 0.0, st.settings, st.page, st.shift, st.enter);
        let t0 = Instant::now();
        // Tap 'k' (key index 17: 10 in row0 + 7 in row1)
        let k_rect = lay.keys[17].rect;
        let cx = k_rect.0 + k_rect.2 * 0.5;
        let cy = k_rect.1 + k_rect.3 * 0.5;
        st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Down, x: cx, y: cy, t: t0 });
        let cmds = st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Up, x: cx, y: cy, t: t0 + Duration::from_millis(40) });
        assert!(cmds.contains(&ImeCmd::Commit("K".into())));
        assert_eq!(st.suggestions[0], "Keyboard");
    }

    #[test]
    fn long_press_top_row_inserts_digit() {
        let mut st = KeyboardState::new(Settings::default(), LocalDict::default(), ClipboardStore::default(), RecentEmoji::default());
        st.on_start_input(0, 0, "abc ");
        let lay = KeyLayout::build(1080.0, 780.0, 3.0, 0.0, st.settings, st.page, st.shift, st.enter);
        let q = lay.keys[0].rect;
        let t0 = Instant::now();
        st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Down, x: q.0 + q.2 / 2.0, y: q.1 + q.3 / 2.0, t: t0 });
        st.tick(&lay, t0 + Duration::from_millis(320));
        // After non-Backspace long-press has fired, no repeat timer should keep waking the thread.
        assert_eq!(st.next_timer_ms(Some(&lay), t0 + Duration::from_millis(320)), None);
        let cmds = st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Up, x: q.0 + q.2 / 2.0, y: q.1 + q.3 / 2.0, t: t0 + Duration::from_millis(350) });
        assert!(cmds.contains(&ImeCmd::Commit("1".into())));
    }

    #[test]
    fn window_hidden_clears_timers_and_active_touches() {
        let mut st = KeyboardState::new(Settings::default(), LocalDict::default(), ClipboardStore::default(), RecentEmoji::default());
        st.on_start_input(0, 0, "");
        let lay = KeyLayout::build(1080.0, 780.0, 3.0, 0.0, st.settings, st.page, st.shift, st.enter);
        let q = lay.keys[0].rect;
        let t0 = Instant::now();
        st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Down, x: q.0 + q.2 / 2.0, y: q.1 + q.3 / 2.0, t: t0 });
        assert!(st.next_timer_ms(Some(&lay), t0).is_some());
        st.on_window_hidden();
        assert_eq!(st.next_timer_ms(Some(&lay), t0), None);
        assert!(st.pressed_keys().is_empty());
    }

    #[test]
    fn password_field_disables_autocap_suggestions_and_learning() {
        let mut st = KeyboardState::new(Settings::default(), LocalDict::default(), ClipboardStore::default(), RecentEmoji::default());
        st.dict.learn("secret", None);
        let flags = INPUT_FLAG_NO_LEARNING | INPUT_FLAG_NO_SUGGESTIONS | INPUT_FLAG_NO_AUTO_CAP;
        st.on_start_input(0, flags, "");
        assert_eq!(st.shift, ShiftMode::Lower);
        assert!(st.suggestions.is_empty());

        let lay = KeyLayout::build(1080.0, 780.0, 3.0, 0.0, st.settings, st.page, st.shift, st.enter);
        let t0 = Instant::now();
        // Tap 'q' (key index 0) twice then space — must commit lowercase 'q' and never learn or suggest.
        let q = lay.keys[0].rect;
        let qx = q.0 + q.2 * 0.5;
        let qy = q.1 + q.3 * 0.5;
        st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Down, x: qx, y: qy, t: t0 });
        let c1 = st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Up, x: qx, y: qy, t: t0 + Duration::from_millis(30) });
        assert!(c1.contains(&ImeCmd::Commit("q".into())));
        assert!(st.suggestions.is_empty());

        st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Down, x: qx, y: qy, t: t0 + Duration::from_millis(60) });
        let _ = st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Up, x: qx, y: qy, t: t0 + Duration::from_millis(90) });

        let space = lay.keys.iter().find(|k| k.action == KeyAction::Space).unwrap().rect;
        let sx = space.0 + space.2 * 0.5;
        let sy = space.1 + space.3 * 0.5;
        st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Down, x: sx, y: sy, t: t0 + Duration::from_millis(120) });
        let c_sp = st.pointer(&lay, PointerEvent { id: 0, kind: TouchKind::Up, x: sx, y: sy, t: t0 + Duration::from_millis(150) });
        assert!(!c_sp.contains(&ImeCmd::PersistDict));
        assert!(!st.dict.to_text().contains("qq"));
    }

    #[test]
    fn numeric_field_opens_symbol_number_page() {
        let mut st = KeyboardState::new(Settings::default(), LocalDict::default(), ClipboardStore::default(), RecentEmoji::default());
        let flags = INPUT_FLAG_NUMERIC | INPUT_FLAG_NO_SUGGESTIONS | INPUT_FLAG_NO_AUTO_CAP;
        st.on_start_input(6, flags, "");
        assert_eq!(st.page, Page::Sym1);
        assert_eq!(st.shift, ShiftMode::Lower);
        assert!(st.suggestions.is_empty());
    }
}
