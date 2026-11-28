//! Pure-Rust SHARK²-inspired dual-channel swipe-to-type (glide typing) decoder.
//! Compares the user's resampled finger trajectory against each candidate word's
//! ideal keyboard polyline across:
//!   1. Endpoint proximity (first & last letter centers)
//!   2. Location channel (windowed point-to-point distance on 24 resampled points)
//!   3. Shape / direction channel (cosine similarity of segment tangents)
//!   4. Path-length ratio (prevents short words matching long zig-zag swipes)
//!   5. Personal frequency boost from `LocalDict` + offline `COMMON_WORDS` rank.

use crate::common_words::COMMON_WORDS;
use crate::dict::LocalDict;
use crate::layout::{KeyAction, KeyLayout};

const SAMPLES: usize = 24;

/// Decode top 3 candidate words for a finger glide trajectory on `layout`.
pub fn decode(layout: &KeyLayout, path: &[(f32, f32)], dict: &LocalDict) -> Vec<String> {
    if path.len() < 2 {
        return Vec::new();
    }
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

    let user_len = poly_len(path);
    if user_len < unit * 0.5 {
        return Vec::new();
    }
    let user_pts = resample(path, SAMPLES);
    let user_dirs = tangents(&user_pts);
    let start = user_pts[0];
    let end = user_pts[SAMPLES - 1];
    let max_end_dist = unit * 1.55;

    let mut best: Vec<(String, f32)> = Vec::new();

    let mut score_word = |word: &str, freq_bonus: f32| {
        let mut pts_raw: Vec<(f32, f32)> = Vec::with_capacity(word.len());
        for b in word.bytes() {
            let bl = b.to_ascii_lowercase();
            if bl.is_ascii_lowercase() {
                let c = centers[(bl - b'a') as usize];
                if !c.2 {
                    return;
                }
                let pt = (c.0, c.1);
                if pts_raw.last() != Some(&pt) {
                    pts_raw.push(pt);
                }
            }
        }
        if pts_raw.len() < 2 {
            return;
        }

        let d_start = dist(start, pts_raw[0]);
        let d_end = dist(end, *pts_raw.last().unwrap());
        if d_start > max_end_dist || d_end > max_end_dist {
            return;
        }

        let ideal_len = poly_len(&pts_raw);
        let len_ratio = (user_len - ideal_len).abs() / user_len.max(ideal_len).max(unit);
        if len_ratio > 0.65 {
            return;
        }

        let ideal_pts = resample(&pts_raw, SAMPLES);
        let ideal_dirs = tangents(&ideal_pts);

        // 1. Windowed location error (allows natural finger acceleration/deceleration).
        let mut loc_sum = 0.0f32;
        for i in 0..SAMPLES {
            let lo = i.saturating_sub(2);
            let hi = (i + 2).min(SAMPLES - 1);
            let mut m = f32::MAX;
            for j in lo..=hi {
                let d = dist(user_pts[i], ideal_pts[j]);
                if d < m {
                    m = d;
                }
            }
            loc_sum += m;
        }
        let loc_err = (loc_sum / SAMPLES as f32) / unit;

        // 2. Symmetric check: every key in the candidate word must actually be visited closely!
        let mut key_miss = 0.0f32;
        for &kp in &pts_raw {
            let mut min_d = f32::MAX;
            for &up in &user_pts {
                let d = dist(kp, up);
                if d < min_d {
                    min_d = d;
                }
            }
            key_miss += min_d;
        }
        let key_err = (key_miss / pts_raw.len() as f32) / unit;

        // 3. Shape / tangent direction error (0 = identical direction, 1 = orthogonal, 2 = opposite).
        let mut dir_sum = 0.0f32;
        for i in 0..user_dirs.len() {
            let dot = (user_dirs[i].0 * ideal_dirs[i].0 + user_dirs[i].1 * ideal_dirs[i].1).clamp(-1.0, 1.0);
            dir_sum += 1.0 - dot;
        }
        let dir_err = dir_sum / user_dirs.len().max(1) as f32;

        let end_err = (d_start + d_end) / (2.0 * unit);
        let score = loc_err * 0.45 + key_err * 0.35 + end_err * 0.55 + dir_err * 0.35 + len_ratio * 0.50 - freq_bonus;

        if score < 1.45 {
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
        let bonus = ((cnt as f32).ln_1p() * 0.07).min(0.22);
        score_word(w, bonus);
    }
    for (rank, &w) in COMMON_WORDS.iter().enumerate() {
        let bonus = if rank < 100 { 0.09 } else if rank < 350 { 0.04 } else { 0.0 };
        score_word(w, bonus);
    }

    best.sort_by(|a, b| a.1.total_cmp(&b.1));
    best.into_iter().take(3).map(|(w, _)| w).collect()
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn poly_len(pts: &[(f32, f32)]) -> f32 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

fn tangents(pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    pts.windows(2)
        .map(|w| {
            let dx = w[1].0 - w[0].0;
            let dy = w[1].1 - w[0].1;
            let len = dx.hypot(dy);
            if len > 1e-4 { (dx / len, dy / len) } else { (0.0, 0.0) }
        })
        .collect()
}

fn resample(pts: &[(f32, f32)], target: usize) -> Vec<(f32, f32)> {
    let total = poly_len(pts);
    if total < 1e-3 {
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

    fn swipe_word(lay: &KeyLayout, word: &str, dict: &LocalDict) -> Vec<String> {
        let pts: Vec<(f32, f32)> = word.chars().map(|c| key_center(lay, c)).collect();
        decode(lay, &pts, dict)
    }

    #[test]
    fn decodes_english_and_indonesian_swipes_accurately() {
        let lay = KeyLayout::build(1080.0, 1020.0, 3.0, 144.0, Settings::default(), Page::Alpha, ShiftMode::Lower, EnterKind::Enter);
        let dict = LocalDict::default();
        for w in ["hello", "world", "rust", "keyboard", "swipe", "thanks", "tidak", "bisa", "sudah", "anda"] {
            let res = swipe_word(&lay, w, &dict);
            assert_eq!(res.first().map(String::as_str), Some(w), "word={w} got={res:?}");
        }
    }
}
