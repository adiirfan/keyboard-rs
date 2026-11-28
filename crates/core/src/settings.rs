//! Local Holo Keyboard settings, persisted as plain `set <key> <value>` lines.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    Blue,
    Purple,
    Green,
    Orange,
}

impl Accent {
    pub const ALL: [Accent; 4] = [Accent::Blue, Accent::Purple, Accent::Green, Accent::Orange];

    pub fn rgb(self) -> u32 {
        match self {
            Accent::Blue => 0x33B5E5,
            Accent::Purple => 0xAA66CC,
            Accent::Green => 0x99CC00,
            Accent::Orange => 0xFFBB33,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Accent::Blue => "blue",
            Accent::Purple => "purple",
            Accent::Green => "green",
            Accent::Orange => "orange",
        }
    }

    pub fn from_word(s: &str) -> Option<Accent> {
        Accent::ALL.into_iter().find(|a| a.word() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeightPreset {
    Compact,
    Normal,
    Tall,
}

impl HeightPreset {
    pub fn key_row_dp(self) -> f32 {
        match self {
            HeightPreset::Compact => 37.0,
            HeightPreset::Normal => 41.0,
            HeightPreset::Tall => 46.0,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            HeightPreset::Compact => "compact",
            HeightPreset::Normal => "normal",
            HeightPreset::Tall => "tall",
        }
    }

    pub fn from_word(s: &str) -> Option<HeightPreset> {
        match s {
            "compact" => Some(HeightPreset::Compact),
            "normal" => Some(HeightPreset::Normal),
            "tall" => Some(HeightPreset::Tall),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub accent: Accent,
    pub height: HeightPreset,
    /// Dedicated number row above letters (OFF by default, Gboard-style).
    pub number_row: bool,
    /// Split thumb layout on wide / unfolded screens (>= 600dp wide).
    pub split_wide: bool,
    pub haptics: bool,
    pub sound: bool,
    pub glide_typing: bool,
    pub auto_cap: bool,
    pub double_space_period: bool,
    pub key_popups: bool,
    pub cursor_swipe: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            accent: Accent::Blue,
            height: HeightPreset::Normal,
            number_row: false,
            split_wide: true,
            haptics: true,
            sound: true,
            glide_typing: true,
            auto_cap: true,
            double_space_period: true,
            key_popups: true,
            cursor_swipe: true,
        }
    }
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        _ => None,
    }
}

impl Settings {
    pub fn to_text(&self) -> String {
        format!(
            "set accent {}\nset height {}\nset number_row {}\nset split_wide {}\nset haptics {}\nset sound {}\nset glide_typing {}\nset auto_cap {}\nset double_space_period {}\nset key_popups {}\nset cursor_swipe {}\n",
            self.accent.word(),
            self.height.word(),
            on_off(self.number_row),
            on_off(self.split_wide),
            on_off(self.haptics),
            on_off(self.sound),
            on_off(self.glide_typing),
            on_off(self.auto_cap),
            on_off(self.double_space_period),
            on_off(self.key_popups),
            on_off(self.cursor_swipe),
        )
    }

    pub fn from_text(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some("set"), Some(k), Some(v), None) = (it.next(), it.next(), it.next(), it.next()) else { continue };
            match k {
                "accent" => if let Some(a) = Accent::from_word(v) { s.accent = a; },
                "height" => if let Some(h) = HeightPreset::from_word(v) { s.height = h; },
                "number_row" => if let Some(b) = parse_bool(v) { s.number_row = b; },
                "split_wide" => if let Some(b) = parse_bool(v) { s.split_wide = b; },
                "haptics" => if let Some(b) = parse_bool(v) { s.haptics = b; },
                "sound" => if let Some(b) = parse_bool(v) { s.sound = b; },
                "glide_typing" => if let Some(b) = parse_bool(v) { s.glide_typing = b; },
                "auto_cap" => if let Some(b) = parse_bool(v) { s.auto_cap = b; },
                "double_space_period" => if let Some(b) = parse_bool(v) { s.double_space_period = b; },
                "key_popups" => if let Some(b) = parse_bool(v) { s.key_popups = b; },
                "cursor_swipe" => if let Some(b) = parse_bool(v) { s.cursor_swipe = b; },
                _ => {}
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_settings() {
        let s = Settings {
            accent: Accent::Orange,
            height: HeightPreset::Tall,
            number_row: true,
            split_wide: false,
            haptics: false,
            sound: false,
            glide_typing: false,
            auto_cap: false,
            double_space_period: false,
            key_popups: false,
            cursor_swipe: true,
        };
        assert_eq!(Settings::from_text(&s.to_text()), s);
    }

    #[test]
    fn defaults_hide_number_row() {
        assert!(!Settings::default().number_row);
    }
}
