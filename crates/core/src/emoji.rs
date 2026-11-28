//! Offline color emoji catalog + local MRU recent-emoji store.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiCategory {
    Recent,
    Smileys,
    Gestures,
    Hearts,
    Animals,
    Food,
    Objects,
}

impl EmojiCategory {
    pub const ALL: [EmojiCategory; 7] = [
        EmojiCategory::Recent,
        EmojiCategory::Smileys,
        EmojiCategory::Gestures,
        EmojiCategory::Hearts,
        EmojiCategory::Animals,
        EmojiCategory::Food,
        EmojiCategory::Objects,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EmojiCategory::Recent => "REC",
            EmojiCategory::Smileys => "😀",
            EmojiCategory::Gestures => "👍",
            EmojiCategory::Hearts => "❤️",
            EmojiCategory::Animals => "🐱",
            EmojiCategory::Food => "🍔",
            EmojiCategory::Objects => "💻",
        }
    }

    pub fn static_items(self) -> &'static [&'static str] {
        match self {
            EmojiCategory::Recent => &[],
            EmojiCategory::Smileys => &[
                "😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂",
                "🙂", "🙃", "😉", "😊", "😇", "🥰", "😍", "🤩",
                "😘", "😗", "😚", "😋", "😛", "😜", "🤪", "😝",
                "🤗", "🤭", "🤫", "🤔", "🤐", "🤨", "😐", "😑",
                "😶", "😏", "😒", "🙄", "😬", "😌", "😔", "😪",
                "😴", "😷", "🤒", "🤕", "🤢", "🤮", "🤧", "🥵",
                "🥶", "🥴", "😵", "🤯", "🤠", "🥳", "😎", "🤓",
                "😕", "😟", "🙁", "😮", "😯", "😲", "😳", "🥺",
                "😦", "😢", "😭", "😱", "😖", "😣", "😞", "😓",
                "😩", "😫", "😤", "😡", "😠", "🤬", "😈", "💀",
            ],
            EmojiCategory::Gestures => &[
                "👍", "👎", "👌", "🤌", "🤏", "✌️", "🤞", "🤟",
                "🤘", "🤙", "👈", "👉", "👆", "👇", "☝️", "✋",
                "🤚", "🖐️", "🖖", "👋", "👏", "🙌", "🫶", "👐",
                "🤲", "🤝", "🙏", "✍️", "💪", "🫡", "👀", "🧠",
            ],
            EmojiCategory::Hearts => &[
                "❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "🤍",
                "🤎", "💔", "❤️‍🔥", "❣️", "💕", "💞", "💓", "💗",
                "💖", "💘", "💝", "🔥", "✨", "⭐", "🌟", "💫",
                "⚡", "💥", "💯", "💢", "💬", "💭", "✅", "❌",
                "⚠️", "❓", "❗", "🔒", "🔓", "🎉", "🎊", "🏆",
            ],
            EmojiCategory::Animals => &[
                "🐶", "🐱", "🐭", "🐹", "🐰", "🦊", "🐻", "🐼",
                "🐨", "🐯", "🦁", "🐮", "🐷", "🐸", "🐵", "🐔",
                "🐧", "🐦", "🦆", "🦅", "🦉", "🦇", "🐺", "🐝",
                "🦋", "🐌", "🐞", "🐢", "🐍", "🐙", "🐬", "🐳",
                "🌸", "🌹", "🌻", "🌿", "🍀", "🌲", "🌈", "☀️",
            ],
            EmojiCategory::Food => &[
                "🍎", "🍊", "🍋", "🍌", "🍉", "🍇", "🍓", "🍒",
                "🍑", "🥭", "🍍", "🥥", "🥑", "🍅", "🌽", "🥕",
                "🍞", "🥐", "🧀", "🥚", "🥞", "🥓", "🍔", "🍟",
                "🍕", "🌭", "🥪", "🌮", "🍜", "🍣", "🍤", "🍦",
                "🍩", "🍪", "🎂", "🍰", "🍫", "☕", "🍵", "🍺",
            ],
            EmojiCategory::Objects => &[
                "📱", "💻", "⌨️", "🖥️", "🖨️", "🖱️", "💾", "💿",
                "📷", "📸", "📹", "🎥", "📺", "📻", "🎙️", "🎧",
                "🔋", "🔌", "💡", "🔦", "🔧", "🔨", "⚙️", "🔑",
                "📌", "📎", "📋", "📁", "📂", "📝", "📅", "🔍",
                "📦", "✉️", "🚀", "✈️", "🚗", "🏠", "⏰", "💰",
            ],
        }
    }
}

const DEFAULT_RECENT: &[&str] = &[
    "😀", "😂", "👍", "❤️", "🔥", "🙏", "😎", "✨",
    "👌", "😭", "🤔", "🎉", "🚀", "💯", "👀", "💻",
];

#[derive(Clone, Debug)]
pub struct RecentEmoji {
    items: Vec<String>,
}

impl Default for RecentEmoji {
    fn default() -> RecentEmoji {
        RecentEmoji { items: DEFAULT_RECENT.iter().map(|s| (*s).to_string()).collect() }
    }
}

impl RecentEmoji {
    pub fn items(&self) -> &[String] {
        &self.items
    }

    pub fn record(&mut self, emoji: &str) {
        self.items.retain(|e| e != emoji);
        self.items.insert(0, emoji.to_string());
        self.items.truncate(32);
    }

    pub fn to_text(&self) -> String {
        self.items.join("\n")
    }

    pub fn from_text(text: &str) -> RecentEmoji {
        let items: Vec<String> = text.lines().map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        if items.is_empty() {
            RecentEmoji::default()
        } else {
            RecentEmoji { items }
        }
    }
}
