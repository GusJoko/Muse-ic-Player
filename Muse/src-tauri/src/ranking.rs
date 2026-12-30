//! Semantic normalization, deduplication, search relevance re-ranking, and
//! Like/Skip/Completed affinity feedback for recommendations & shuffle.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, RwLock};

use crate::database::now_ms;

static GLOBAL_AFFINITIES: OnceLock<AffinityStore> = OnceLock::new();

/// Shared process-wide affinity cache populated from SQLite at startup and updated live
/// on every Like, completed listen, or early skip (< 15s).
pub fn global_affinities() -> &'static AffinityStore {
    GLOBAL_AFFINITIES.get_or_init(AffinityStore::new)
}

/// Cooldown window during which a track skipped < 15s receives a strong penalty.
pub const SKIP_COOLDOWN_MS: i64 = 24 * 60 * 60 * 1000; // 24 hours

/// Version/variant keywords penalized in search unless the user explicitly typed them.
const PENALTY_KEYWORDS: &[(&str, i32)] = &[
    ("nightcore", -95),
    ("sped up", -90),
    ("speed up", -90),
    ("slowed", -90),
    ("reverb", -55),
    ("karaoke", -95),
    ("off vocal", -90),
    ("instrumental", -80),
    ("8d audio", -95),
    ("8d ", -80),
    ("cover", -85),
    ("tribute", -85),
    ("piano version", -75),
    ("guitar version", -75),
    ("music box", -80),
    ("lullaby", -75),
    ("remix", -65),
    ("bootleg", -75),
    ("mashup", -75),
    ("live", -55),
    ("concert", -55),
    ("tv size", -55),
    ("short ver", -55),
    ("1 hour", -95),
    ("10 hours", -95),
    ("looped", -85),
    ("reaction", -95),
    ("tutorial", -95),
    ("chord", -80),
];

/// Parenthetical/bracketed release/video noise stripped for semantic deduplication.
const STRIP_BRACKET_TERMS: &[&str] = &[
    "official video",
    "official music video",
    "official audio",
    "official lyric video",
    "official lyrics",
    "official mv",
    "official visualizer",
    "music video",
    "lyric video",
    "lyrics",
    "visualizer",
    "audio",
    "mv",
    "m/v",
    "pv",
    "hd",
    "hq",
    "4k",
    "remaster",
    "remastered",
    "deluxe",
    "bonus track",
    "explicit",
    "clean",
    "radio edit",
    "album version",
    "single version",
    "full version",
    "full ver",
    "original",
    "topic",
    "feat.",
    "feat ",
    "ft.",
    "ft ",
    "featuring",
    "with ",
];

/// Trailing `- ...` suffixes stripped for semantic deduplication.
const STRIP_DASH_TERMS: &[&str] = &[
    "remaster",
    "remastered",
    "official video",
    "official audio",
    "official music video",
    "official mv",
    "lyric video",
    "music video",
    "deluxe",
    "single version",
    "album version",
    "radio edit",
    "from ",
    "audio",
];

/// Cleans a single title into its canonical core form (lowercase, stripped of
/// `(Official Video)`, `[MV]`, `- Remastered`, `feat. ...`, extra punctuation/spaces).
pub fn normalize_title(raw: &str) -> String {
    let mut s = normalize_fullwidth_and_case(raw);

    // 1) Strip noisy parenthetical / bracketed segments while preserving meaningful subtitles
    //    unless they match known release/video/feature tags.
    s = strip_noisy_brackets(&s, '(', ')');
    s = strip_noisy_brackets(&s, '[', ']');
    s = strip_noisy_brackets(&s, '【', '】');
    s = strip_noisy_brackets(&s, '「', '」');

    // 2) Strip trailing ` - Remastered 2014`, ` - Official Video`, etc.
    for sep in [" - ", " – ", " — ", " | "] {
        if let Some((head, tail)) = s.rsplit_once(sep) {
            let tail_trim = tail.trim();
            if STRIP_DASH_TERMS.iter().any(|term| tail_trim.contains(term)) {
                s = head.to_string();
            }
        }
    }

    // 3) Strip trailing `feat. X` / `ft. X` outside brackets.
    for marker in [" feat. ", " feat ", " ft. ", " ft ", " featuring "] {
        if let Some((head, _)) = s.split_once(marker)
            && !head.trim().is_empty()
        {
            s = head.to_string();
        }
    }

    collapse_alnum(&s)
}

/// Cleans an artist string to its primary canonical form (strips `- Topic`, `VEVO`, collaborations).
pub fn normalize_artist(raw: Option<&str>) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    let mut s = normalize_fullwidth_and_case(raw);
    for suffix in [" - topic", " topic", " vevo", "vevo", " official"] {
        if let Some(stripped) = s.strip_suffix(suffix)
            && !stripped.trim().is_empty()
        {
            s = stripped.to_string();
        }
    }
    // Keep primary artist before collaboration separators so "A, B" matches "A feat. B".
    for sep in [
        ", ", " & ", " feat.", " feat ", " ft.", " ft ", " x ", " × ", " / ",
    ] {
        if let Some((head, _)) = s.split_once(sep)
            && !head.trim().is_empty()
        {
            s = head.to_string();
        }
    }
    collapse_alnum(&s)
}

/// Canonical semantic deduplication key for `(title, artist)`.
/// Two tracks representing Single vs Album vs Official MV produce the exact same key.
pub fn normalize_semantic_key(title: &str, artist: Option<&str>) -> String {
    let t = normalize_title(title);
    let a = normalize_artist(artist);
    if a.is_empty() { t } else { format!("{t}::{a}") }
}

fn normalize_fullwidth_and_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            '\u{3000}' => ' ',
            '’' | '‘' | '`' => '\'',
            '“' | '”' => '"',
            _ => ch,
        };
        for lc in mapped.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

fn strip_noisy_brackets(input: &str, open: char, close: char) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find(open) {
        result.push_str(&rest[..start]);
        let after_open = &rest[start + open.len_utf8()..];
        if let Some(end) = after_open.find(close) {
            let inner = after_open[..end].trim();
            let is_noise = STRIP_BRACKET_TERMS.iter().any(|t| inner.contains(t))
                || (inner.len() == 4 && inner.chars().all(|c| c.is_ascii_digit()));
            if !is_noise {
                result.push(open);
                result.push_str(inner);
                result.push(close);
            }
            rest = &after_open[end + close.len_utf8()..];
        } else {
            result.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    result.push_str(rest);
    result
}

fn collapse_alnum(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

/// Computes a relevance score for one search result against `query`.
/// Higher score = more relevant studio original.
pub fn search_relevance_score(
    query: &str,
    title: &str,
    artist: Option<&str>,
    original_rank: usize,
    is_official_song: bool,
) -> i32 {
    let q_raw = normalize_fullwidth_and_case(query);
    let q_clean = collapse_alnum(&q_raw);
    if q_clean.is_empty() {
        return 0;
    }

    let raw_title_lc = normalize_fullwidth_and_case(title);
    let raw_artist_lc = artist.map(normalize_fullwidth_and_case).unwrap_or_default();
    let norm_title = normalize_title(title);
    let norm_artist = normalize_artist(artist);
    let combined_title_artist = format!("{norm_title} {norm_artist}").trim().to_string();
    let combined_artist_title = format!("{norm_artist} {norm_title}").trim().to_string();

    let mut score: i32 = 0;

    // Preserve a gentle prior from InnerTube's own ranking (top 1 gets +24, decays).
    score += (24_i32 - (original_rank as i32 * 2)).max(0);

    // Official studio song vs video shelf bonus.
    if is_official_song {
        score += 35;
    } else {
        score -= 20;
    }

    // 1) Exact / prefix / contains matching on title + artist.
    if combined_title_artist == q_clean || combined_artist_title == q_clean {
        score += 140;
    } else if norm_title == q_clean {
        score += 115;
    } else if !norm_artist.is_empty() && norm_artist == q_clean {
        score += 95;
    } else if norm_title.starts_with(&q_clean) {
        score += 75;
    } else if norm_title.contains(&q_clean) {
        score += 55;
    } else if combined_title_artist.starts_with(&q_clean)
        || combined_artist_title.starts_with(&q_clean)
    {
        score += 70;
    }

    // 2) Token coverage across title + artist.
    let q_tokens: Vec<&str> = q_clean.split_whitespace().collect();
    if !q_tokens.is_empty() {
        let mut title_hits = 0usize;
        let mut artist_hits = 0usize;
        let mut any_hits = 0usize;
        for tok in &q_tokens {
            let in_t = norm_title.contains(tok) || raw_title_lc.contains(tok);
            let in_a = !norm_artist.is_empty()
                && (norm_artist.contains(tok) || raw_artist_lc.contains(tok));
            if in_t {
                title_hits += 1;
            }
            if in_a {
                artist_hits += 1;
            }
            if in_t || in_a {
                any_hits += 1;
            }
        }
        if any_hits == q_tokens.len() {
            score += 65;
            if title_hits > 0 && artist_hits > 0 {
                // Both song title AND artist tokens matched!
                score += 45;
            }
        } else {
            score += ((any_hits * 36) / q_tokens.len()) as i32;
        }
    }

    // 3) Automatic penalty for covers / karaoke / nightcore / sped up / slowed / remix / live
    //    UNLESS the user explicitly included that keyword in their query.
    let candidate_text = format!("{raw_title_lc} {raw_artist_lc}");
    for &(kw, penalty) in PENALTY_KEYWORDS {
        let kw_trim = kw.trim();
        let query_asked = q_raw.contains(kw_trim);
        if !query_asked && contains_word_or_phrase(&candidate_text, kw_trim) {
            score += penalty;
        }
    }

    // Extra penalty if artist looks like a cover channel ("... covers", "karaoke", etc.)
    if !q_raw.contains("cover")
        && (raw_artist_lc.contains("cover") || raw_artist_lc.contains("karaoke"))
    {
        score -= 60;
    }

    score
}

fn contains_word_or_phrase(haystack: &str, needle: &str) -> bool {
    if needle.contains(' ') {
        return haystack.contains(needle);
    }
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !haystack[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        let after_idx = abs + needle.len();
        let after_ok = after_idx >= haystack.len()
            || !haystack[after_idx..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        start = after_idx;
    }
    false
}

/// Re-ranks a list of search tracks in-place by relevance score and removes
/// lower-scoring semantic duplicates (same normalized title + artist).
pub fn rerank_and_dedupe<T>(query: &str, items: Vec<(T, String, Option<String>, bool)>) -> Vec<T> {
    let mut scored: Vec<(i32, usize, T, String)> = items
        .into_iter()
        .enumerate()
        .map(|(idx, (item, title, artist, is_official))| {
            let s = search_relevance_score(query, &title, artist.as_deref(), idx, is_official);
            let key = normalize_semantic_key(&title, artist.as_deref());
            (s, idx, item, key)
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(scored.len());
    for (_, _, item, key) in scored {
        if key.is_empty() || seen_keys.insert(key) {
            out.push(item);
        }
    }
    out
}

/// Broad writing-system family used to keep autoplay radio seeds & shuffle
/// cohesive (e.g. never dragging Indonesian/Latin tracks into a Japanese queue).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptFamily {
    Japanese,
    Korean,
    Cyrillic,
    Arabic,
    Latin,
    Other,
}

/// Classifies the dominant script of `(title, artist)`.
pub fn track_script_family(title: &str, artist: Option<&str>) -> ScriptFamily {
    let mut has_jp = false;
    let mut has_kr = false;
    let mut has_cyr = false;
    let mut has_ar = false;
    let mut has_lat = false;
    for ch in title.chars().chain(artist.into_iter().flat_map(str::chars)) {
        match ch as u32 {
            0x3040..=0x30FF | 0x4E00..=0x9FFF => has_jp = true,
            0xAC00..=0xD7AF | 0x1100..=0x11FF => has_kr = true,
            0x0400..=0x04FF => has_cyr = true,
            0x0600..=0x06FF => has_ar = true,
            _ if ch.is_ascii_alphabetic() => has_lat = true,
            _ => {}
        }
    }
    if has_jp {
        ScriptFamily::Japanese
    } else if has_kr {
        ScriptFamily::Korean
    } else if has_cyr {
        ScriptFamily::Cyrillic
    } else if has_ar {
        ScriptFamily::Arabic
    } else if has_lat {
        ScriptFamily::Latin
    } else {
        ScriptFamily::Other
    }
}

/// Returns `true` when two tracks share a compatible script family for radio blending.
/// Prevents a Japanese/Korean/etc. track from inheriting unrelated Latin/Indonesian seeds
/// (and vice versa) when the listener switches mood.
pub fn scripts_compatible(a: ScriptFamily, b: ScriptFamily) -> bool {
    a == b || a == ScriptFamily::Other || b == ScriptFamily::Other
}

/// Candidate item tuple `(item, track_id, title, artist, album)` for recommendation blending.
pub type RecommendationCandidate<T> = (T, i64, String, Option<String>, Option<String>);

/// Weighted pool `(seed_weight, candidates)` fed into [`blend_and_diversify_recommendations`].
pub type RecommendationPool<T> = (f32, Vec<RecommendationCandidate<T>>);

/// Blends multi-seed recommendation pools with recency decay (e.g. seed 0 = 1.0,
/// seed 1 = 0.45, seed 2 = 0.30), deduplicates semantically by normalized `(title, artist)`,
/// factors in `AffinityStore` (Like / Completed / Skip), and enforces artist & album diversity
/// so autoplay transitions feel natural without sticking to one artist or album.
pub fn blend_and_diversify_recommendations<T>(
    pools: Vec<RecommendationPool<T>>,
    exclude_semantic_keys: &HashSet<String>,
    seed_artist: Option<&str>,
    limit: usize,
) -> Vec<T> {
    struct Entry<T> {
        item: T,
        artist_key: String,
        album_key: String,
        score: f32,
    }

    let affinities = global_affinities();
    let mut seen_keys: HashSet<String> = exclude_semantic_keys.clone();
    let mut merged: Vec<Entry<T>> = Vec::new();

    for (decay_weight, pool) in pools {
        for (pos, (item, id, title, artist, album)) in pool.into_iter().enumerate() {
            let sem_key = normalize_semantic_key(&title, artist.as_deref());
            if !sem_key.is_empty() && !seen_keys.insert(sem_key) {
                continue;
            }
            let artist_key = normalize_artist(artist.as_deref());
            let album_key = album.as_deref().map(normalize_title).unwrap_or_default();
            // Position prior within the seed's radio list * recency decay + bounded personal affinity.
            // Positive affinity lifts matching songs gently (+14 max) without letting old seeds hijack
            // slot #2 from the active seed; negative skips/cooldowns still suppress strongly (-40).
            let base = (52.0 - (pos as f32 * 2.0)).max(8.0) * decay_weight;
            let affinity = (affinities.score_delta(id, &title, artist.as_deref()) as f32 * 0.22)
                .clamp(-40.0, 14.0);
            merged.push(Entry {
                item,
                artist_key,
                album_key,
                score: base + affinity,
            });
        }
    }

    // Greedy diversity selection: pick highest effective score at each step while penalizing
    // repeated artists (cap 2 per batch) and back-to-back same artist / same album.
    let mut out = Vec::with_capacity(limit.min(merged.len()));
    let mut artist_counts: HashMap<String, usize> = HashMap::new();
    let mut last_artist = normalize_artist(seed_artist);
    let mut last_album = String::new();

    while out.len() < limit && !merged.is_empty() {
        let mut best_idx = 0usize;
        let mut best_score = f32::NEG_INFINITY;

        for (i, entry) in merged.iter().enumerate() {
            let mut s = entry.score;
            if !entry.artist_key.is_empty() {
                let count = *artist_counts.get(&entry.artist_key).unwrap_or(&0);
                if count >= 2 {
                    s -= 90.0 + (count as f32 * 25.0);
                } else if count == 1 {
                    s -= 18.0;
                }
                if entry.artist_key == last_artist {
                    s -= 18.0;
                }
            }
            if !entry.album_key.is_empty() && entry.album_key == last_album {
                s -= 20.0;
            }
            if s > best_score {
                best_score = s;
                best_idx = i;
            }
        }

        let chosen = merged.swap_remove(best_idx);
        if !chosen.artist_key.is_empty() {
            *artist_counts.entry(chosen.artist_key.clone()).or_insert(0) += 1;
            last_artist = chosen.artist_key;
        } else {
            last_artist.clear();
        }
        last_album = chosen.album_key;
        out.push(chosen.item);
    }

    out
}

/// Per-track feedback affinity aggregated from SQLite (`favorites`, `stream_favorites`, `track_stats`).
#[derive(Debug, Clone, Default)]
pub struct TrackAffinity {
    pub liked: bool,
    pub completed_count: i64,
    pub skip_count: i64,
    pub last_skipped_at: Option<i64>,
}

/// Thread-safe in-memory cache of listening affinities read by `audio::similarity_weight`
/// on the audio thread (zero SQLite I/O on the audio thread!).
#[derive(Debug, Clone, Default)]
pub struct AffinityStore {
    inner: Arc<RwLock<AffinityMap>>,
}

#[derive(Debug, Default)]
struct AffinityMap {
    by_track_id: HashMap<i64, TrackAffinity>,
    by_semantic_key: HashMap<String, TrackAffinity>,
}

impl AffinityStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the entire snapshot (called once on startup from SQLite).
    pub fn replace_all(
        &self,
        by_track_id: HashMap<i64, TrackAffinity>,
        by_semantic_key: HashMap<String, TrackAffinity>,
    ) {
        if let Ok(mut guard) = self.inner.write() {
            guard.by_track_id = by_track_id;
            guard.by_semantic_key = by_semantic_key;
        }
    }

    pub fn record_like(
        &self,
        track_id: i64,
        title: Option<&str>,
        artist: Option<&str>,
        liked: bool,
    ) {
        if let Ok(mut guard) = self.inner.write() {
            guard.by_track_id.entry(track_id).or_default().liked = liked;
            if let Some(t) = title {
                let key = normalize_semantic_key(t, artist);
                if !key.is_empty() {
                    guard.by_semantic_key.entry(key).or_default().liked = liked;
                }
            }
        }
    }

    pub fn record_completed(&self, track_id: i64, title: &str, artist: Option<&str>) {
        if let Ok(mut guard) = self.inner.write() {
            guard
                .by_track_id
                .entry(track_id)
                .or_default()
                .completed_count += 1;
            let key = normalize_semantic_key(title, artist);
            if !key.is_empty() {
                guard
                    .by_semantic_key
                    .entry(key)
                    .or_default()
                    .completed_count += 1;
            }
        }
    }

    pub fn record_skip(
        &self,
        track_id: i64,
        title: &str,
        artist: Option<&str>,
        skipped_at_ms: i64,
    ) {
        if let Ok(mut guard) = self.inner.write() {
            let e = guard.by_track_id.entry(track_id).or_default();
            e.skip_count += 1;
            e.last_skipped_at = Some(skipped_at_ms);
            let key = normalize_semantic_key(title, artist);
            if !key.is_empty() {
                let ke = guard.by_semantic_key.entry(key).or_default();
                ke.skip_count += 1;
                ke.last_skipped_at = Some(skipped_at_ms);
            }
        }
    }

    /// Computes a signed affinity delta for `similarity_weight` & radio ranking:
    /// - Liked ❤️: +48
    /// - Completed listens: +10 each (up to +40)
    /// - Early skips (< 15s): -28 each (up to -84)
    /// - Skipped within last 24h (cooldown): extra -70
    pub fn score_delta(&self, track_id: i64, title: &str, artist: Option<&str>) -> i32 {
        let Ok(guard) = self.inner.read() else {
            return 0;
        };
        let key = normalize_semantic_key(title, artist);
        let aff = guard
            .by_track_id
            .get(&track_id)
            .or_else(|| guard.by_semantic_key.get(&key));
        let Some(aff) = aff else {
            return 0;
        };
        let mut delta: i32 = 0;
        if aff.liked {
            delta += 48;
        }
        delta += (aff.completed_count.min(4) as i32) * 10;
        delta -= (aff.skip_count.min(3) as i32) * 28;
        if let Some(last_skip) = aff.last_skipped_at
            && now_ms().saturating_sub(last_skip) < SKIP_COOLDOWN_MS
        {
            delta -= 70;
        }
        delta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_normalization_merges_official_mv_single_and_remastered() {
        let k1 = normalize_semantic_key("Sayonara Molten", Some("Yorushika"));
        let k2 = normalize_semantic_key(
            "Sayonara Molten (Official Music Video)",
            Some("Yorushika - Topic"),
        );
        let k3 =
            normalize_semantic_key("Sayonara Molten [MV] - Remastered 2024", Some("Yorushika"));
        assert_eq!(k1, k2);
        assert_eq!(k1, k3);
    }

    #[test]
    fn search_reranking_prefers_studio_original_over_cover_and_nightcore() {
        let items = vec![
            (
                "cover",
                "Hitchcock (Acoustic Cover)".to_string(),
                Some("Random Cover Channel".to_string()),
                false,
            ),
            (
                "nightcore",
                "Hitchcock (Nightcore / Sped Up)".to_string(),
                Some("NightcoreZone".to_string()),
                true,
            ),
            (
                "original",
                "Hitchcock".to_string(),
                Some("Yorushika".to_string()),
                true,
            ),
        ];
        let ranked = rerank_and_dedupe("Hitchcock Yorushika", items);
        assert_eq!(ranked[0], "original");
    }

    #[test]
    fn search_reranking_allows_cover_when_user_asks_for_cover() {
        let score_asked = search_relevance_score(
            "Hitchcock cover",
            "Hitchcock (Cover)",
            Some("Artist"),
            0,
            true,
        );
        let score_unasked =
            search_relevance_score("Hitchcock", "Hitchcock (Cover)", Some("Artist"), 0, true);
        assert!(score_asked > score_unasked + 60);
    }

    #[test]
    fn affinity_store_rewards_likes_and_penalizes_recent_skips() {
        let store = AffinityStore::new();
        store.record_like(1, Some("Hitchcock"), Some("Yorushika"), true);
        store.record_completed(1, "Hitchcock", Some("Yorushika"));
        assert!(store.score_delta(1, "Hitchcock", Some("Yorushika")) >= 58);

        store.record_skip(2, "Skipped Song", Some("Artist"), now_ms());
        assert!(store.score_delta(2, "Skipped Song", Some("Artist")) <= -90);
    }

    #[test]
    fn script_compatibility_prevents_cross_script_radio_drift() {
        let jp = track_script_family("さよならモルテン", Some("Yorushika"));
        let kr = track_script_family("사랑해", Some("IU"));
        let id_rock = track_script_family("Jefferson", Some("FSTVLST"));
        assert_eq!(jp, ScriptFamily::Japanese);
        assert_eq!(kr, ScriptFamily::Korean);
        assert_eq!(id_rock, ScriptFamily::Latin);
        assert!(!scripts_compatible(jp, id_rock));
        assert!(!scripts_compatible(kr, id_rock));
        assert!(!scripts_compatible(jp, kr));
        assert!(scripts_compatible(jp, ScriptFamily::Japanese));
        assert!(scripts_compatible(id_rock, ScriptFamily::Latin));
    }

    #[test]
    fn blend_keeps_primary_seed_ahead_of_liked_secondary_seed() {
        // Even if a secondary seed track has strong personal affinity (Liked + completed),
        // the active seed's top tracks must hold the opening slots instead of being hijacked.
        global_affinities().record_like(900_001, Some("Jefferson"), Some("FSTVLST"), true);
        for _ in 0..4 {
            global_affinities().record_completed(900_001, "Jefferson", Some("FSTVLST"));
        }

        let primary = vec![
            (
                "jp1",
                101,
                "夏の肖像".to_string(),
                Some("Yorushika".to_string()),
                None,
            ),
            (
                "jp2",
                102,
                "踊り子".to_string(),
                Some("Vaundy".to_string()),
                None,
            ),
        ];
        let secondary = vec![(
            "id1",
            900_001,
            "Jefferson".to_string(),
            Some("FSTVLST".to_string()),
            None,
        )];

        let out = blend_and_diversify_recommendations(
            vec![(1.0, primary), (0.45, secondary)],
            &HashSet::new(),
            Some("Yorushika"),
            3,
        );
        // Primary seed's non-same-artist #2 (Vaundy) takes slot 1, and Yorushika isn't
        // tanked below the secondary seed either — wait: Vaundy = 50, Jefferson <= 23.4 + 14 = 37.4,
        // Yorushika = 52 - 18 = 34.0 (so Vaundy takes slot 0, never letting secondary take #1!).
        assert_eq!(out[0], "jp2");
        assert!(out[..2].contains(&"jp2"));
    }
}
