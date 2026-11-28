//! Local clipboard history manager (pinned + recent copied snippets).

const MAX_CLIPS: usize = 30;
const MAX_CLIP_CHARS: usize = 4000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipItem {
    pub id: u64,
    pub text: String,
    pub pinned: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ClipboardStore {
    items: Vec<ClipItem>,
    next_id: u64,
}

impl ClipboardStore {
    pub fn items(&self) -> &[ClipItem] {
        &self.items
    }

    pub fn push(&mut self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        let clipped: String = text.chars().take(MAX_CLIP_CHARS).collect();
        // If identical clip already exists, preserve pin state and promote it.
        let was_pinned = if let Some(pos) = self.items.iter().position(|c| c.text == clipped) {
            let p = self.items[pos].pinned;
            self.items.remove(pos);
            p
        } else {
            false
        };
        self.next_id += 1;
        let item = ClipItem { id: self.next_id, text: clipped, pinned: was_pinned };
        if was_pinned {
            self.items.insert(0, item);
        } else {
            let insert_at = self.items.iter().take_while(|c| c.pinned).count();
            self.items.insert(insert_at, item);
        }
        // Keep bounded while never evicting pinned items.
        while self.items.len() > MAX_CLIPS {
            if let Some(last_unpinned) = self.items.iter().rposition(|c| !c.pinned) {
                self.items.remove(last_unpinned);
            } else {
                break;
            }
        }
        true
    }

    pub fn toggle_pin(&mut self, id: u64) {
        let Some(pos) = self.items.iter().position(|c| c.id == id) else { return };
        let mut item = self.items.remove(pos);
        item.pinned = !item.pinned;
        if item.pinned {
            self.items.insert(0, item);
        } else {
            let insert_at = self.items.iter().take_while(|c| c.pinned).count();
            self.items.insert(insert_at, item);
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|c| c.id != id);
    }

    pub fn clear_unpinned(&mut self) {
        self.items.retain(|c| c.pinned);
    }

    pub fn clear_all(&mut self) {
        self.items.clear();
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for c in &self.items {
            let esc = c.text.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t");
            out.push_str(&format!("{}\t{}\t{}\n", c.id, if c.pinned { 1 } else { 0 }, esc));
        }
        out
    }

    pub fn from_text(text: &str) -> ClipboardStore {
        let mut store = ClipboardStore::default();
        for line in text.lines() {
            let mut it = line.splitn(3, '\t');
            let (Some(id_s), Some(pin_s), Some(raw)) = (it.next(), it.next(), it.next()) else { continue };
            let Ok(id) = id_s.parse::<u64>() else { continue };
            let pinned = pin_s == "1";
            let unesc = unescape(raw);
            store.next_id = store.next_id.max(id);
            store.items.push(ClipItem { id, text: unesc, pinned });
        }
        store
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(o) => { out.push('\\'); out.push(o); }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_pin_dedupe_and_roundtrip() {
        let mut c = ClipboardStore::default();
        c.push("first\nline");
        c.push("second");
        let id = c.items()[1].id;
        c.toggle_pin(id);
        assert!(c.items()[0].pinned);
        assert_eq!(c.items()[0].text, "first\nline");
        c.clear_unpinned();
        assert_eq!(c.items().len(), 1);
        let rt = ClipboardStore::from_text(&c.to_text());
        assert_eq!(rt.items(), c.items());
    }
}
