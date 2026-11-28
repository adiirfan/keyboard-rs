//! 100% pure-Rust spatial swipe-to-type (glide typing) decoder.
//! Matches a drawn finger trajectory across QWERTY key centers against both
//! the user's learned `LocalDict` words and the bundled offline `COMMON_WORDS`.

use crate::common_words::COMMON_WORDS;
use crate::dict::LocalDict;
use crate::layout::{KeyAction, KeyLayout};

/// Decode top 3 candidate words for a finger glide trajectory on `layout`.
pub fn decode(layout: &KeyLayout, path: &[(f32, f32)], dict: &LocalDict) -> Vec<String> {
    if path.len() < 3 {
        return Vec::new();
    }
    // Build a..z key center lookup table + average key width.
    let mut centers = [(0.0f32, 0.0f32, false); 26];
    let mut kw_sum = 0.0f32;
    let mut kw_cnt = 0.0f32;
    for k in &layout.keys {
        if let KeyAction::Char(s) = &k.action
            && s.len() == 1
        {
            let b = s.as_bytes()[0].to_ascii_lowercase();
            if b.is_ascii_lowercase() {
                let idx = (b - b'a') as usize;
                centers[idx] = (k.rect.0 + k.rect.2 * 0.5, k.rect.1 + k.rect.3 * 0.5, true);
                kw_sum += k.rect.2;
                kw_cnt += 1.0;
            }
        }
    }
    if kw_cnt == 0.0 {
        return Vec::new();
    }
    let unit = (kw_sum / kw_cnt).max(16.0);

    // Resample path to ~28 evenly spaced points for fast, resolution-independent scoring.
    let sampled = resample(path, 28);
    let start = sampled[0];
    let end = *sampled.last().unwrap();

    // Candidate pool: user's personal words (higher weight) + offline common words.
    let mut best: Vec<(String, f32)> = Vec::new();
    let max_endpoint_dist = unit * 1.65;

    let mut score_word = |word: &str, freq_bonus: f32| {
        let bytes: Vec<usize> = word
            .bytes()
            .filter(|b| b.is_ascii_lowercase())
            .map(|b| (b - b'a') as usize)
            .collect();
        if bytes.len() < 2 {
            return;
        }
        let first = centers[bytes[0]];
        let last = centers[*bytes.last().unwrap()];
        if !first.2 || !last.2 {
            return;
        }
        let d_start = dist(start, (first.0, first.1));
        let d_end = dist(end, (last.0, last.1));
        if d_start > max_endpoint_dist || d_end > max_endpoint_dist {
            return;
        }

        // Deduplicate consecutive identical letters (e.g. "hello" -> h-e-l-o on the path)
        // because a finger doesn't lift between double letters during a glide.
        let mut seq: Vec<usize> = Vec::with_capacity(bytes.len());
        for &b in &bytes {
            if seq.last() != Some(&b) {
                seq.push(b);
            }
        }

        // Dynamic programming alignment of `seq` letters onto `sampled` path points.
        // Monotonic cursor along `sampled` finding the closest point for each letter.
        let n = sampled.len();
        let m = seq.len();
        let mut cursor = 0usize;
        let mut total_err = d_start * 1.4 + d_end * 1.4;
        for (li, &letter) in seq.iter().enumerate() {
            let c = centers[letter];
            if !c.2 {
                return;
            }
            // Look ahead along the path, keeping room for remaining letters.
            let max_i = n.saturating_sub(1);
            let mut best_d = f32::MAX;
            let mut best_i = cursor;
            let search_end = if li + 1 == m { max_i } else { (cursor + (n / m.max(1)) + 8).min(max_i) };
            for i in cursor..=search_end {
                let d = dist(sampled[i], (c.0, c.1));
                if d < best_d {
                    best_d = d;
                    best_i = i;
                }
            }
            if best_d > unit * 2.1 {
                return;
            }
            total_err += best_d;
            cursor = best_i;
        }

        // Penalize leftover unconsumed path after matching the final letter.
        let leftover = (n - 1 - cursor) as f32 / n as f32;
        let avg_err = (total_err / (m as f32 + 2.8)) / unit;
        let score = avg_err + leftover * 0.45 - freq_bonus;
        if score < 1.35 {
            if let Some(existing) = best.iter_mut().find(|(w, _)| w == word) {
                if score < existing.1 {
                    existing.1 = score;
                }
            } else {
                best.push((word.to_string(), score));
            }
        }
    };

    for (w, cnt) in dict.all_words() {
        let bonus = ((cnt as f32).ln_1p() * 0.08).min(0.28);
        score_word(w, bonus);
    }
    for (rank, &w) in COMMON_WORDS.iter().enumerate() {
        let bonus = if rank < 120 { 0.10 } else if rank < 350 { 0.05 } else { 0.0 };
        score_word(w, bonus);
    }

    best.sort_by(|a, b| a.1.total_cmp(&b.1));
    best.into_iter().take(3).map(|(w, _)| w).collect()
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn resample(pts: &[(f32, f32)], target: usize) -> Vec<(f32, f32)> {
    let mut total = 0.0f32;
    for w in pts.windows(2) {
        total += dist(w[0], w[1]);
    }
    if total < 1.0 {
        return vec![pts[0]; target];
    }
    let step = total / (target - 1) as f32;
    let mut out = Vec::with_capacity(target);
    out.push(pts[0]);
    let mut acc = 0.0f32;
    let mut prev = pts[0];
    for &p in &pts[1..] {
        let mut seg = dist(prev, p);
        while acc + seg >= step && out.len() < target {
            let t = (step - acc) / seg.max(1e-5);
            let nx = prev.0 + (p.0 - prev.0) * t;
            let ny = prev.1 + (p.1 - prev.1) * t;
            out.push((nx, ny));
            prev = (nx, ny);
            seg = dist(prev, p);
            acc = 0.0;
        }
        acc += seg;
        prev = p;
    }
    while out.len() < target {
        out.push(*pts.last().unwrap());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{EnterKind, Page, ShiftMode};
    use crate::settings::Settings;

    fn key_center(lay: &KeyLayout, ch: char) -> (f32, f32) {
        let s = ch.to_string();
        let k = lay.keys.iter().find(|k| k.label.eq_ignore_ascii_case(&s)).unwrap();
        (k.rect.0 + k.rect.2 * 0.5, k.rect.1 + k.rect.3 * 0.5)
    }

    #[test]
    fn decodes_swipe_for_hello_and_rust() {
        let lay = KeyLayout::build(1080.0, 960.0, 3.0, 144.0, Settings::default(), Page::Alpha, ShiftMode::Lower, EnterKind::Enter);
        let dict = LocalDict::default();
        let path_hello: Vec<(f32, f32)> = "helo".chars().map(|c| key_center(&lay, c)).collect();
        let res = decode(&lay, &path_hello, &dict);
        assert!(res.contains(&"hello".to_string()), "got {res:?}");

        let path_rust: Vec<(f32, f32)> = "rust".chars().map(|c| key_center(&lay, c)).collect();
        let res2 = decode(&lay, &path_rust, &dict);
        assert_eq!(res2.first().map(String::as_str), Some("rust"), "got {res2:?}");
    }
}
