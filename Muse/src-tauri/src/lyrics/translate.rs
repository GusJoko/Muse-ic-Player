//! Lyrics romanization (Romaji / Hangul RR) and translation (ID / EN) with
//! SQLite caching and offline deterministic fallback for Kana & Hangul.

use std::time::Duration;

use reqwest::blocking::Client;
use serde_json::Value;

use crate::database::Database;
use crate::error::{AppError, ErrorCode};

const USER_AGENT: &str = "Muse/0.1 (Desktop Music Player)";
const BATCH_SIZE: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsAssistMode {
    Romaji,
    Indonesian,
    English,
}

impl LyricsAssistMode {
    pub fn parse(raw: &str) -> Result<Self, AppError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "romaji" => Ok(Self::Romaji),
            "id" | "indonesian" => Ok(Self::Indonesian),
            "en" | "english" => Ok(Self::English),
            _ => Err(AppError::new(
                ErrorCode::InvalidPath,
                "Unsupported lyrics mode (expected romaji, id, or en)",
            )),
        }
    }

    pub fn cache_key(self) -> &'static str {
        match self {
            Self::Romaji => "romaji_v2",
            Self::Indonesian => "id_v3",
            Self::English => "en_v3",
        }
    }
}

/// Returns one sub-line per input lyric line (empty string when no romanization/translation
/// applies, e.g. blank lines or pure-Latin lines in Romaji mode). Cached in SQLite.
pub fn translate_or_romanize(
    db: &Database,
    track_id: i64,
    mode_raw: &str,
    lines: &[String],
) -> Result<Vec<String>, AppError> {
    let mode = LyricsAssistMode::parse(mode_raw)?;
    if lines.is_empty() {
        return Ok(Vec::new());
    }

    // 1) Serve immediately from SQLite cache when line count matches.
    if let Ok(Some(cached)) = db.get_lyrics_translation(track_id, mode.cache_key())
        && cached.len() == lines.len()
    {
        return Ok(cached);
    }

    let result = match mode {
        LyricsAssistMode::Romaji => build_romaji(lines),
        LyricsAssistMode::Indonesian => build_translation(lines, "id")?,
        LyricsAssistMode::English => build_translation(lines, "en")?,
    };

    // Only persist when at least one non-empty line was produced so offline errors aren't cached.
    if result.iter().any(|l| !l.trim().is_empty()) {
        let _ = db.save_lyrics_translation(track_id, mode.cache_key(), &result);
    }
    Ok(result)
}

fn http_client() -> Result<Client, AppError> {
    Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| AppError::new(ErrorCode::ProviderError, format!("HTTP client error: {e}")))
}

fn build_romaji(lines: &[String]) -> Vec<String> {
    let mut out = vec![String::new(); lines.len()];

    // Collect indices that actually contain non-Latin scripts (Kanji, Kana, Hangul, Cyrillic).
    let mut need_api: Vec<usize> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !has_non_latin(trimmed) {
            continue;
        }
        // Pure Kana or Hangul can be romanized locally with 100% accuracy and zero network;
        // Kanji/Hanzi/mixed lines benefit from dictionary-backed transliteration first.
        if contains_kanji_or_hanzi(trimmed) || contains_other_non_latin(trimmed) {
            need_api.push(idx);
        } else {
            out[idx] = romanize_offline(trimmed);
        }
    }

    if !need_api.is_empty()
        && let Ok(client) = http_client()
    {
        for chunk in need_api.chunks(BATCH_SIZE) {
            let chunk_texts: Vec<&str> = chunk.iter().map(|&i| lines[i].trim()).collect();
            if let Ok(translit) = fetch_google_translit(&client, &chunk_texts)
                && translit.len() == chunk.len()
            {
                for (&orig_idx, rom) in chunk.iter().zip(translit) {
                    let cleaned = rom.trim();
                    if !cleaned.is_empty() && cleaned != lines[orig_idx].trim() {
                        out[orig_idx] = cleaned.to_string();
                    }
                }
            }
        }
    }

    // Fallback for any Kanji/Kana/Hangul line that the network couldn't transliterate.
    for (idx, line) in lines.iter().enumerate() {
        if out[idx].is_empty() && has_non_latin(line) {
            let local = romanize_offline(line.trim());
            if !local.is_empty() && local != line.trim() {
                out[idx] = local;
            }
        }
    }

    out
}

fn build_translation(lines: &[String], target_lang: &str) -> Result<Vec<String>, AppError> {
    let client = http_client()?;
    let mut out = vec![String::new(); lines.len()];

    // Deduplicate identical lyric lines (choruses repeat often) while preserving order.
    let mut unique_texts: Vec<String> = Vec::new();
    let mut text_to_indices: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_string();
        let entry = text_to_indices.entry(key.clone());
        if matches!(entry, std::collections::hash_map::Entry::Vacant(_)) {
            unique_texts.push(key);
        }
        entry.or_default().push(i);
    }

    for chunk in unique_texts.chunks(BATCH_SIZE) {
        let chunk_refs: Vec<&str> = chunk.iter().map(String::as_str).collect();
        let translated = fetch_google_translate(&client, &chunk_refs, target_lang)?;
        for (src, tr) in chunk.iter().zip(translated) {
            let cleaned = tr.trim();
            if cleaned.is_empty() || cleaned.eq_ignore_ascii_case(src) {
                continue;
            }
            if let Some(indices) = text_to_indices.get(src) {
                for &orig_idx in indices {
                    out[orig_idx] = cleaned.to_string();
                }
            }
        }
    }

    Ok(out)
}

fn encode_query_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "%{b:02X}");
            }
        }
    }
    out
}

/// Splits a pipe-delimited (`\n|\n`) transliteration string back into per-line romaji.
/// Never jams multiple lines into line 0 if the delimiter was lost.
fn split_delimited_romaji(raw: &str, expected: usize) -> Option<Vec<String>> {
    if expected == 0 {
        return Some(Vec::new());
    }
    if expected == 1 {
        return Some(vec![raw.trim().to_string()]);
    }
    let by_pipe: Vec<String> = raw.split('|').map(|s| s.trim().to_string()).collect();
    if by_pipe.len() == expected {
        return Some(by_pipe);
    }
    let by_fw: Vec<String> = raw
        .split(['|', '｜'])
        .map(|s| s.trim().to_string())
        .collect();
    if by_fw.len() == expected {
        return Some(by_fw);
    }
    let by_nl: Vec<String> = raw.lines().map(|s| s.trim().to_string()).collect();
    if by_nl.len() == expected {
        return Some(by_nl);
    }
    None
}

/// Calls public Google Translate `dt=rm` endpoint to obtain accurate Kanji/Hanzi romanization.
fn fetch_google_translit(client: &Client, batch: &[&str]) -> Result<Vec<String>, AppError> {
    // Use `\n|\n` because `dt=rm` collapses `\n` into spaces but preserves single `|`.
    let joined = batch
        .iter()
        .map(|l| l.replace(['|', '｜'], " "))
        .collect::<Vec<_>>()
        .join("\n|\n");
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=en&dt=rm&q={}",
        encode_query_component(&joined)
    );
    let resp = client.get(&url).send().map_err(|e| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Romaji request failed: {e}"),
        )
    })?;

    if !resp.status().is_success() {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            format!("Romaji endpoint returned HTTP {}", resp.status().as_u16()),
        ));
    }

    let json: Value = resp.json().map_err(|e| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Invalid romaji JSON: {e}"),
        )
    })?;

    let mut romaji_full = String::new();
    if let Some(segments) = json.get(0).and_then(Value::as_array) {
        for seg in segments {
            // Segment index 3 holds source-language transliteration (e.g. Japanese Romaji).
            if let Some(src_rm) = seg.get(3).and_then(Value::as_str) {
                romaji_full.push_str(src_rm);
            }
        }
    }
    if romaji_full.is_empty() {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            "No transliteration returned",
        ));
    }

    if let Some(lines) = split_delimited_romaji(&romaji_full, batch.len()) {
        return Ok(lines);
    }

    // If the batch delimiter was altered, fall back per-line rather than jamming lines into index 0.
    if batch.len() > 1 {
        let mut single_out = Vec::with_capacity(batch.len());
        for line in batch {
            let one =
                fetch_google_translit(client, &[*line]).unwrap_or_else(|_| vec![String::new()]);
            single_out.push(one.into_iter().next().unwrap_or_default());
        }
        return Ok(single_out);
    }

    Err(AppError::new(
        ErrorCode::ProviderError,
        "Could not align romanization lines",
    ))
}

/// Splits a paragraph-delimited (`\n\n`) translation back into one string per lyric line.
/// Returns `None` if the upstream translator merged or split any paragraph, so the caller
/// can safely subdivide the batch instead of silently shifting every subsequent line.
fn split_translated_paragraphs(raw: &str, expected: usize) -> Option<Vec<String>> {
    if expected == 0 {
        return Some(Vec::new());
    }
    let normalized = raw.replace("\r\n", "\n");
    if expected == 1 {
        let one = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
        return Some(vec![one]);
    }
    let by_para: Vec<String> = normalized
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect();
    if by_para.len() == expected {
        return Some(by_para);
    }
    let by_line: Vec<String> = normalized
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect();
    if by_line.len() == expected {
        return Some(by_line);
    }
    None
}

/// Calls public Google Translate `dt=t` endpoint to translate a batch of lyric lines.
/// Uses paragraph breaks (`\n\n`) so neural MT does not merge adjacent lyric lines into
/// one sentence, and automatically bisects any batch whose line count drifts.
fn fetch_google_translate(
    client: &Client,
    batch: &[&str],
    target_lang: &str,
) -> Result<Vec<String>, AppError> {
    if batch.is_empty() {
        return Ok(Vec::new());
    }
    let joined = batch.join("\n\n");
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
        encode_query_component(target_lang),
        encode_query_component(&joined)
    );
    let resp = client.get(&url).send().map_err(|e| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Translation request failed: {e}"),
        )
    })?;

    if !resp.status().is_success() {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            format!(
                "Translation endpoint returned HTTP {}",
                resp.status().as_u16()
            ),
        ));
    }

    let json: Value = resp.json().map_err(|e| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Invalid translation JSON: {e}"),
        )
    })?;

    let mut translated_full = String::new();
    if let Some(segments) = json.get(0).and_then(Value::as_array) {
        for seg in segments {
            if let Some(piece) = seg.get(0).and_then(Value::as_str) {
                translated_full.push_str(piece);
            }
        }
    }

    if let Some(aligned) = split_translated_paragraphs(&translated_full, batch.len()) {
        return Ok(aligned);
    }

    // Never shift subsequent lines when Google merges/splits a sentence across newlines:
    // bisect recursively until every translated line matches its source 1-to-1.
    if batch.len() > 1 {
        let mid = batch.len() / 2;
        let mut left = fetch_google_translate(client, &batch[..mid], target_lang)?;
        let right = fetch_google_translate(client, &batch[mid..], target_lang)?;
        left.extend(right);
        return Ok(left);
    }

    Ok(vec![
        translated_full
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    ])
}

fn has_non_latin(text: &str) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        (0x3040..=0x30FF).contains(&u) // Hiragana + Katakana
            || (0x4E00..=0x9FFF).contains(&u) // CJK Unified Ideographs
            || (0xAC00..=0xD7AF).contains(&u) // Hangul Syllables
            || (0x0400..=0x04FF).contains(&u) // Cyrillic
            || (0x0600..=0x06FF).contains(&u) // Arabic
            || (0x0E00..=0x0E7F).contains(&u) // Thai
    })
}

fn contains_kanji_or_hanzi(text: &str) -> bool {
    text.chars()
        .any(|c| (0x4E00..=0x9FFF).contains(&(c as u32)) || (0x3400..=0x4DBF).contains(&(c as u32)))
}

fn contains_other_non_latin(text: &str) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        (0x0400..=0x04FF).contains(&u)
            || (0x0600..=0x06FF).contains(&u)
            || (0x0E00..=0x0E7F).contains(&u)
    })
}

/// Deterministic offline romanizer for Japanese Kana (Hepburn) and Korean Hangul (RR).
pub fn romanize_offline(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() * 2);
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];

        // Korean Hangul syllable decomposition (U+AC00..=U+D7A3)
        if ('\u{AC00}'..='\u{D7A3}').contains(&ch) {
            out.push_str(&romanize_hangul_syllable(ch));
            i += 1;
            continue;
        }

        // Convert Katakana (U+30A1..=U+30F6) to Hiragana (U+3041..=U+3096) for unified table lookup.
        let hira = to_hiragana(ch);

        // Long vowel mark ー repeats the previous vowel.
        if ch == 'ー' {
            if let Some(last_v) = out
                .chars()
                .rev()
                .find(|c| matches!(c, 'a' | 'i' | 'u' | 'e' | 'o'))
            {
                out.push(last_v);
            }
            i += 1;
            continue;
        }

        // Sokuon (っ / ッ): double the next consonant.
        if hira == 'っ' {
            if i + 1 < chars.len() {
                let next_hira = to_hiragana(chars[i + 1]);
                if let Some(next_rom) = kana_single(next_hira)
                    && let Some(first_c) = next_rom.chars().next()
                    && first_c.is_ascii_alphabetic()
                {
                    out.push(if first_c == 'c' { 't' } else { first_c });
                }
            }
            i += 1;
            continue;
        }

        // Check two-character Kana digraph (きゃ, しゃ, ちゃ, じょ, etc.).
        if i + 1 < chars.len() {
            let next_hira = to_hiragana(chars[i + 1]);
            if let Some(digraph) = kana_digraph(hira, next_hira) {
                out.push_str(digraph);
                i += 2;
                continue;
            }
        }

        if let Some(rom) = kana_single(hira) {
            out.push_str(rom);
        } else {
            out.push(ch);
        }
        i += 1;
    }

    out
}

fn to_hiragana(ch: char) -> char {
    let u = ch as u32;
    if (0x30A1..=0x30F6).contains(&u) {
        char::from_u32(u - 0x60).unwrap_or(ch)
    } else {
        ch
    }
}

fn kana_digraph(a: char, b: char) -> Option<&'static str> {
    match (a, b) {
        ('き', 'ゃ') => Some("kya"),
        ('き', 'ゅ') => Some("kyu"),
        ('き', 'ょ') => Some("kyo"),
        ('ぎ', 'ゃ') => Some("gya"),
        ('ぎ', 'ゅ') => Some("gyu"),
        ('ぎ', 'ょ') => Some("gyo"),
        ('し', 'ゃ') => Some("sha"),
        ('し', 'ゅ') => Some("shu"),
        ('し', 'ょ') => Some("sho"),
        ('し', 'ぇ') => Some("she"),
        ('じ', 'ゃ') => Some("ja"),
        ('じ', 'ゅ') => Some("ju"),
        ('じ', 'ょ') => Some("jo"),
        ('じ', 'ぇ') => Some("je"),
        ('ち', 'ゃ') => Some("cha"),
        ('ち', 'ゅ') => Some("chu"),
        ('ち', 'ょ') => Some("cho"),
        ('ち', 'ぇ') => Some("che"),
        ('に', 'ゃ') => Some("nya"),
        ('に', 'ゅ') => Some("nyu"),
        ('に', 'ょ') => Some("nyo"),
        ('ひ', 'ゃ') => Some("hya"),
        ('ひ', 'ゅ') => Some("hyu"),
        ('ひ', 'ょ') => Some("hyo"),
        ('び', 'ゃ') => Some("bya"),
        ('び', 'ゅ') => Some("byu"),
        ('び', 'ょ') => Some("byo"),
        ('ぴ', 'ゃ') => Some("pya"),
        ('ぴ', 'ゅ') => Some("pyu"),
        ('ぴ', 'ょ') => Some("pyo"),
        ('み', 'ゃ') => Some("mya"),
        ('み', 'ゅ') => Some("myu"),
        ('み', 'ょ') => Some("myo"),
        ('り', 'ゃ') => Some("rya"),
        ('り', 'ゅ') => Some("ryu"),
        ('り', 'ょ') => Some("ryo"),
        ('ふ', 'ぁ') => Some("fa"),
        ('ふ', 'ぃ') => Some("fi"),
        ('ふ', 'ぇ') => Some("fe"),
        ('ふ', 'ぉ') => Some("fo"),
        ('て', 'ぃ') => Some("ti"),
        ('で', 'ぃ') => Some("di"),
        ('ゔ', 'ぁ') => Some("va"),
        ('ゔ', 'ぃ') => Some("vi"),
        ('ゔ', 'ぇ') => Some("ve"),
        ('ゔ', 'ぉ') => Some("vo"),
        _ => None,
    }
}

fn kana_single(c: char) -> Option<&'static str> {
    match c {
        'あ' | 'ぁ' => Some("a"),
        'い' | 'ぃ' => Some("i"),
        'う' | 'ぅ' => Some("u"),
        'え' | 'ぇ' => Some("e"),
        'お' | 'ぉ' => Some("o"),
        'か' => Some("ka"),
        'き' => Some("ki"),
        'く' => Some("ku"),
        'け' => Some("ke"),
        'こ' => Some("ko"),
        'が' => Some("ga"),
        'ぎ' => Some("gi"),
        'ぐ' => Some("gu"),
        'げ' => Some("ge"),
        'ご' => Some("go"),
        'さ' => Some("sa"),
        'し' => Some("shi"),
        'す' => Some("su"),
        'せ' => Some("se"),
        'そ' => Some("so"),
        'ざ' => Some("za"),
        'じ' => Some("ji"),
        'ず' => Some("zu"),
        'ぜ' => Some("ze"),
        'ぞ' => Some("zo"),
        'た' => Some("ta"),
        'ち' => Some("chi"),
        'つ' => Some("tsu"),
        'て' => Some("te"),
        'と' => Some("to"),
        'だ' => Some("da"),
        'ぢ' => Some("ji"),
        'づ' => Some("zu"),
        'で' => Some("de"),
        'ど' => Some("do"),
        'な' => Some("na"),
        'に' => Some("ni"),
        'ぬ' => Some("nu"),
        'ね' => Some("ne"),
        'の' => Some("no"),
        'は' => Some("ha"),
        'ひ' => Some("hi"),
        'ふ' => Some("fu"),
        'へ' => Some("he"),
        'ほ' => Some("ho"),
        'ば' => Some("ba"),
        'び' => Some("bi"),
        'ぶ' => Some("bu"),
        'べ' => Some("be"),
        'ぼ' => Some("bo"),
        'ぱ' => Some("pa"),
        'ぴ' => Some("pi"),
        'ぷ' => Some("pu"),
        'ぺ' => Some("pe"),
        'ぽ' => Some("po"),
        'ま' => Some("ma"),
        'み' => Some("mi"),
        'む' => Some("mu"),
        'め' => Some("me"),
        'も' => Some("mo"),
        'や' | 'ゃ' => Some("ya"),
        'ゆ' | 'ゅ' => Some("yu"),
        'よ' | 'ょ' => Some("yo"),
        'ら' => Some("ra"),
        'り' => Some("ri"),
        'る' => Some("ru"),
        'れ' => Some("re"),
        'ろ' => Some("ro"),
        'わ' | 'ゎ' => Some("wa"),
        'ゐ' => Some("wi"),
        'ゑ' => Some("we"),
        'を' => Some("o"),
        'ん' => Some("n"),
        'ゔ' => Some("vu"),
        _ => None,
    }
}

fn romanize_hangul_syllable(ch: char) -> String {
    const INITIALS: [&str; 19] = [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ];
    const MEDIALS: [&str; 21] = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ];
    const FINALS: [&str; 28] = [
        "", "k", "k", "k", "n", "n", "n", "t", "l", "l", "l", "l", "l", "l", "l", "l", "m", "p",
        "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t",
    ];

    let code = (ch as u32) - 0xAC00;
    let initial = (code / 588) as usize;
    let medial = ((code % 588) / 28) as usize;
    let final_c = (code % 28) as usize;
    format!(
        "{}{}{}",
        INITIALS[initial], MEDIALS[medial], FINALS[final_c]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_kana_hepburn_handles_digraphs_sokuon_and_long_vowels() {
        assert_eq!(romanize_offline("さよなら"), "sayonara");
        assert_eq!(romanize_offline("カプチーノ"), "kapuchiino");
        assert_eq!(romanize_offline("ちょっとまって"), "chottomatte");
        assert_eq!(romanize_offline("ヨルシカ"), "yorushika");
    }

    #[test]
    fn offline_hangul_revised_romanization_works() {
        assert_eq!(romanize_offline("사랑해"), "saranghae");
        assert_eq!(romanize_offline("안녕"), "annyeong");
    }

    #[test]
    fn pipe_delimited_romaji_splits_even_when_newlines_collapse() {
        let collapsed =
            "Karita hon o katate ni motte | Kawazoi no hodou o iku | Yomi owari made ato 2 peeji";
        let lines = split_delimited_romaji(collapsed, 3).unwrap();
        assert_eq!(lines[0], "Karita hon o katate ni motte");
        assert_eq!(lines[1], "Kawazoi no hodou o iku");
        assert_eq!(lines[2], "Yomi owari made ato 2 peeji");
        assert!(split_delimited_romaji("one merged paragraph without delimiter", 3).is_none());
    }

    #[test]
    fn translated_paragraphs_stay_aligned_and_reject_merged_batches() {
        let ok = "Kacamata hitam di dalam ruangan\n\nLampu di lantai dan keringat di dinding\n\nKandang dan tiang";
        let aligned = split_translated_paragraphs(ok, 3).unwrap();
        assert_eq!(aligned[0], "Kacamata hitam di dalam ruangan");
        assert_eq!(aligned[1], "Lampu di lantai dan keringat di dinding");
        assert_eq!(aligned[2], "Kandang dan tiang");

        // When Google merges two lines into one sentence, return None so caller bisects
        // instead of shifting every line below it off by one.
        let merged =
            "Kacamata hitam di dalam ruangan\n\nHentikan pencarian jiwa Anda atau tunda lagi";
        assert!(split_translated_paragraphs(merged, 3).is_none());
    }
}
