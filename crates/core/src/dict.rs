//! 100% local previously-used-word dictionary & next-word bigram predictor.
//! Learns strictly on-device from what the user types, persisted as plain text.

use std::collections::HashMap;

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

    /// Return up to 3 suggestions for the current `prefix` and `prev_word`.
    pub fn suggest(&self, prefix: &str, prev_word: Option<&str>) -> Vec<String> {
        let low = sanitize(prefix);
        let cap_first = prefix.chars().next().is_some_and(char::is_uppercase);
        let all_caps = prefix.chars().count() >= 2 && prefix.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());

        let fmt = |w: &str| -> String {
            if all_caps {
                w.to_uppercase()
            } else if cap_first {
                let mut ch = w.chars();
                match ch.next() {
                    Some(c) => c.to_uppercase().to_string() + ch.as_str(),
                    None => String::new(),
                }
            } else {
                w.to_string()
            }
        };

        let mut out: Vec<String> = Vec::with_capacity(3);
        if !low.is_empty() {
            // Boost words that also match the previous word's bigram.
            let prev = prev_word.map(sanitize).filter(|p| !p.is_empty());
            let mut scored: Vec<(&str, u64, u64)> = self
                .words
                .iter()
                .filter(|(w, _)| w.starts_with(&low))
                .map(|(w, &(cnt, seq))| {
                    let bigram_boost = prev
                        .as_ref()
                        .and_then(|p| self.bigrams.get(&(p.clone(), w.clone())))
                        .map_or(0u64, |(bc, _)| (*bc as u64) * 5);
                    let exact_boost = if w == &low { 2 } else { 0 };
                    (w.as_str(), cnt as u64 + bigram_boost + exact_boost, seq)
                })
                .collect();
            scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
            for (w, _, _) in scored.into_iter().take(3) {
                out.push(fmt(w));
            }
            // Keep the user's exact typed text selectable if not already present.
            if out.is_empty() && prefix.chars().count() >= 1 {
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
                out.push(fmt(w));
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
                let s = fmt(w);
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

fn sanitize(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| c.is_alphabetic() || *c == '\'' || *c == '-')
        .flat_map(char::to_lowercase)
        .collect()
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
