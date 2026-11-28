//! 100% local previously-used-word dictionary & next-word bigram predictor.
//! Learns strictly on-device from what the user types, persisted as plain text.

use std::collections::HashMap;

use crate::common_words::COMMON_WORDS;

const MAX_WORDS: usize = 4000;
const MAX_BIGRAMS: usize = 4000;

#[derive(Clone, Debug, Default)]
pub struct LocalDict {
    /// Lowercase word -> (count, last_seq)
    words: HashMap<String, (u32, u64)>,
    /// (prev_lower, next_lower) -> (count, last_seq)
    bigrams: HashMap<(String, String), (u32, u64)>,
    seq: u64,
}

impl LocalDict {
    pub fn from_text(text: &str) -> LocalDict {
        let mut d = LocalDict::default();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["w", word, count, seq] => {
                    if let (Ok(c), Ok(s)) = (count.parse::<u32>(), seq.parse::<u64>()) {
                        d.words.insert((*word).to_string(), (c, s));
                        d.seq = d.seq.max(s);
                    }
                }
                ["b", prev, next, count, seq] => {
                    if let (Ok(c), Ok(s)) = (count.parse::<u32>(), seq.parse::<u64>()) {
                        d.bigrams.insert(((*prev).to_string(), (*next).to_string()), (c, s));
                        d.seq = d.seq.max(s);
                    }
                }
                _ => {}
            }
        }
        d
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        let mut words: Vec<(&String, &(u32, u64))> = self.words.iter().collect();
        words.sort_by(|a, b| b.1.cmp(a.1));
        for (w, (c, s)) in words.into_iter().take(MAX_WORDS) {
            out.push_str(&format!("w\t{w}\t{c}\t{s}\n"));
        }
        let mut bigs: Vec<(&(String, String), &(u32, u64))> = self.bigrams.iter().collect();
        bigs.sort_by(|a, b| b.1.cmp(a.1));
        for ((p, n), (c, s)) in bigs.into_iter().take(MAX_BIGRAMS) {
            out.push_str(&format!("b\t{p}\t{n}\t{c}\t{s}\n"));
        }
        out
    }

    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    pub fn all_words(&self) -> impl Iterator<Item = (&str, u32)> {
        self.words.iter().map(|(w, &(c, _))| (w.as_str(), c))
    }

    /// Record a committed word (and optional previous word for next-word prediction).
    pub fn learn(&mut self, word: &str, prev_word: Option<&str>) {
        let clean = sanitize(word);
        if clean.chars().count() < 2 {
            return;
        }
        self.seq += 1;
        let entry = self.words.entry(clean.clone()).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(1);
        entry.1 = self.seq;

        if let Some(prev) = prev_word {
            let pclean = sanitize(prev);
            if pclean.chars().count() >= 2 && pclean != clean {
                let be = self.bigrams.entry((pclean, clean)).or_insert((0, 0));
                be.0 = be.0.saturating_add(1);
                be.1 = self.seq;
            }
        }
        if self.words.len() > MAX_WORDS + 200 {
            self.prune();
        }
    }

    /// Forget a single word (e.g. user long-pressed a suggestion to remove it).
    pub fn forget(&mut self, word: &str) {
        let clean = sanitize(word);
        self.words.remove(&clean);
        self.bigrams.retain(|(p, n), _| p != &clean && n != &clean);
    }

    pub fn clear(&mut self) {
        self.words.clear();
        self.bigrams.clear();
        self.seq = 0;
    }

    /// Per-letter spatial target boost `[0.0 ..= 1.0]` for `a..z` given the current
    /// word prefix — used strictly for invisible border-seam hitbox expansion (NOT autocorrect!).
    /// Uses clean offline English+Indonesian vocabulary + a dictionary-free character-bigram
    /// fallback so accidental repeated typos in `words.txt` can never poison key hitboxes.
    pub fn next_char_weights(&self, prefix: &str) -> [f32; 26] {
        let mut w = [0.0f32; 26];
        let low = sanitize(prefix);
        if low.is_empty() || !low.is_ascii() {
            return w;
        }
        let n = low.len();
        let mut any_prefix_match = false;
        // 1. Built-in offline English & Indonesian common words (frequency + short-word ranked!)
        for (rank, &word) in COMMON_WORDS.iter().enumerate() {
            if word.len() > n && word.starts_with(&low) {
                let b = word.as_bytes()[n];
                if b.is_ascii_lowercase() {
                    let rank_w: f32 = if rank < 100 {
                        1.0
                    } else if rank < 250 {
                        0.88
                    } else if rank < 500 {
                        0.76
                    } else {
                        0.64
                    };
                    // Slightly favor shorter/completing words (e.g. "bad"/"over" over "basically"/"october")
                    let len_bonus: f32 = if word.len() == n + 1 { 0.10 } else { 0.0 };
                    let boost = (rank_w + len_bonus).min(1.0);
                    let slot = &mut w[(b - b'a') as usize];
                    *slot = slot.max(boost);
                    any_prefix_match = true;
                }
            }
        }
        // 2. Dictionary-free character-bigram fallback (for words not in COMMON_WORDS!)
        if !any_prefix_match
            && let Some(&last) = low.as_bytes().last()
            && last.is_ascii_lowercase()
        {
            for &ch in common_followers(last).as_bytes() {
                if ch.is_ascii_lowercase() {
                    let slot = &mut w[(ch - b'a') as usize];
                    *slot = slot.max(0.65);
                }
            }
        }
        w
    }

    /// Return up to 3 suggestions for the current `prefix` and `prev_word`
    /// strictly from the user's locally learned previously-used words.
    pub fn suggest(&self, prefix: &str, prev_word: Option<&str>) -> Vec<String> {
        let low = sanitize(prefix);
        let mut out: Vec<String> = Vec::with_capacity(3);

        if !low.is_empty() {
            let prev = prev_word.map(sanitize).filter(|p| !p.is_empty());
            let mut scored: Vec<(&str, i64, u64)> = Vec::new();
            for (w, &(cnt, seq)) in &self.words {
                if w.starts_with(&low) {
                    let bigram_boost = prev
                        .as_ref()
                        .and_then(|p| self.bigrams.get(&(p.clone(), w.clone())))
                        .map_or(0i64, |(bc, _)| (*bc as i64) * 20);
                    let exact = if w == &low { 30 } else { 0 };
                    scored.push((w.as_str(), cnt as i64 * 4 + bigram_boost + exact, seq));
                }
            }
            scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
            for (w, _, _) in scored.into_iter().take(3) {
                out.push(match_case(prefix, w));
            }
            if out.is_empty() {
                out.push(prefix.to_string());
            }
            return out;
        }

        // Empty prefix: next-word bigram suggestions first, then top used words.
        if let Some(prev) = prev_word.map(sanitize).filter(|p| p.chars().count() >= 2) {
            let mut nexts: Vec<(&str, u32, u64)> = self
                .bigrams
                .iter()
                .filter(|((p, _), _)| p == &prev)
                .map(|((_, n), &(c, s))| (n.as_str(), c, s))
                .collect();
            nexts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
            for (w, _, _) in nexts.into_iter().take(3) {
                out.push(w.to_string());
            }
        }
        if out.len() < 3 {
            let mut top: Vec<(&str, u32, u64)> = self
                .words
                .iter()
                .map(|(w, &(c, s))| (w.as_str(), c, s))
                .collect();
            top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
            for (w, _, _) in top {
                let s = w.to_string();
                if !out.contains(&s) {
                    out.push(s);
                    if out.len() == 3 {
                        break;
                    }
                }
            }
        }
        out
    }

    fn prune(&mut self) {
        let mut all: Vec<(String, (u32, u64))> = self.words.drain().collect();
        all.sort_by(|a, b| b.1.cmp(&a.1));
        all.truncate(MAX_WORDS);
        self.words = all.into_iter().collect();

        let mut bigs: Vec<((String, String), (u32, u64))> = self.bigrams.drain().collect();
        bigs.sort_by(|a, b| b.1.cmp(&a.1));
        bigs.truncate(MAX_BIGRAMS);
        self.bigrams = bigs.into_iter().collect();
    }
}

fn match_case(sample: &str, word: &str) -> String {
    let cap_first = sample.chars().next().is_some_and(char::is_uppercase);
    let all_caps = sample.chars().count() >= 2 && sample.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());
    if all_caps {
        word.to_uppercase()
    } else if cap_first {
        let mut ch = word.chars();
        match ch.next() {
            Some(c) => c.to_uppercase().to_string() + ch.as_str(),
            None => String::new(),
        }
    } else {
        word.to_string()
    }
}

fn sanitize(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| c.is_alphabetic() || *c == '\'' || *c == '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Compact dictionary-free English + Indonesian common next-letter table for unseen words.
fn common_followers(prev: u8) -> &'static str {
    match prev {
        b'a' => "nrstldkimpbgcuy",
        b'b' => "aeuiorly",
        b'c' => "aeohikrutl",
        b'd' => "aeiouryn",
        b'e' => "rnstldamcpkvg",
        b'f' => "aeiouorlft",
        b'g' => "aeuiorhgn",
        b'h' => "aeiouyrt",
        b'i' => "nstlrcmdkagp",
        b'j' => "auoei",
        b'k' => "aeiunorlsk",
        b'l' => "aeioultyd",
        b'm' => "aeiuobp",
        b'n' => "gtdesaikoyc",
        b'o' => "nrutmlwspvdkx",
        b'p' => "aeiourlpt",
        b'q' => "u",
        b'r' => "aeioustydkmn",
        b's' => "aeiutphckmol",
        b't' => "heaioruysw",
        b'u' => "nrstldmkpgc",
        b'v' => "eiaou",
        b'w' => "haeiolr",
        b'x' => "tpceai",
        b'y' => "aoeius",
        b'z' => "aeiouy",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_and_predicts_previously_used_words_and_bigrams() {
        let mut d = LocalDict::default();
        d.learn("hello", None);
        d.learn("world", Some("hello"));
        d.learn("holo", None);
        d.learn("holo", None);
        d.learn("keyboard", Some("holo"));

        let s = d.suggest("h", None);
        assert_eq!(s[0], "holo");
        assert!(s.contains(&"hello".to_string()));

        let next = d.suggest("", Some("holo"));
        assert_eq!(next[0], "keyboard");

        let caps = d.suggest("Ho", None);
        assert_eq!(caps[0], "Holo");

        let rt = LocalDict::from_text(&d.to_text());
        assert_eq!(rt.suggest("h", None)[0], "holo");
        assert_eq!(rt.suggest("", Some("holo"))[0], "keyboard");
    }

    #[test]
    fn forget_removes_word_and_bigrams() {
        let mut d = LocalDict::default();
        d.learn("secret", None);
        d.learn("token", Some("secret"));
        d.forget("secret");
        assert!(!d.suggest("sec", None).contains(&"secret".to_string()));
    }
}
