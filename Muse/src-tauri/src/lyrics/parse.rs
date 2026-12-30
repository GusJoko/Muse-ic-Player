//! Pure lyric format parsers: LRC, TTML, QRC, LyricsPlus JSON, plain text.
//! No I/O here; every parser returns `Vec<LyricsLine>` sorted by timestamp.

use quick_xml::Reader;
use quick_xml::events::Event;

use super::model::{LyricsLine, LyricsWord};

/// Collapse every run of whitespace into one space and trim.
fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalize internal whitespace runs into a single ASCII space while preserving
/// one leading/trailing space so adjacent syllable/word spans join cleanly.
fn normalize_word_piece(text: &str) -> String {
    let lead = text.chars().next().is_some_and(char::is_whitespace);
    let trail = text.chars().last().is_some_and(char::is_whitespace);
    let core = collapse(text);
    if core.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(core.len() + usize::from(lead) + usize::from(trail));
    if lead {
        out.push(' ');
    }
    out.push_str(&core);
    if trail {
        out.push(' ');
    }
    out
}

/// Fill missing word durations from the gap to the next word start.
fn fill_word_durations(words: &mut [LyricsWord]) {
    for i in 0..words.len() {
        if words[i].d.is_none()
            && let Some(next) = words.get(i + 1)
            && next.t >= words[i].t
        {
            words[i].d = Some(next.t - words[i].t);
        }
    }
}

/// `[mm:ss]`, `[mm:ss.xx]`, or `[mm:ss.xxx]` → milliseconds. `None` for anything
/// else (metadata tags, `[bad]`, text).
fn lrc_stamp_ms(inner: &str) -> Option<u64> {
    let (minutes, rest) = inner.split_once(':')?;
    let minutes: u64 = minutes.trim().parse().ok()?;
    let (seconds, frac) = match rest.split_once('.') {
        Some((s, f)) => (s, Some(f)),
        None => (rest, None),
    };
    let seconds: u64 = seconds.trim().parse().ok()?;
    let millis = match frac {
        None => 0,
        Some(f) if f.chars().all(|c| c.is_ascii_digit()) && !f.is_empty() => {
            let padded = format!("{f:0<3}");
            padded[..3].parse::<u64>().ok()?
        }
        Some(_) => return None,
    };
    Some(minutes * 60_000 + seconds * 1_000 + millis)
}

/// LRC (`[mm:ss.xx]text`, LRCLIB and KuGou). Applies `[offset:±ms]`, strips
/// enhanced `<mm:ss.xx>` word tags, drops blank lines and metadata.
pub fn parse_lrc(input: &str) -> Vec<LyricsLine> {
    let mut offset_ms: i64 = 0;
    // The offset header can appear anywhere above the first lyric; scan once for it.
    for line in input.lines() {
        let trimmed = line.trim();
        if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
            && let Some(value) = inner.strip_prefix("offset:")
            && let Ok(parsed) = value.trim().parse::<i64>()
        {
            offset_ms = parsed;
        }
    }

    let mut lines = Vec::new();
    for raw in input.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some((inner, after)) = after_open.split_once(']') else {
                break;
            };
            match lrc_stamp_ms(inner) {
                Some(ms) => {
                    stamps.push(ms);
                    rest = after;
                }
                None => break,
            }
        }
        if stamps.is_empty() {
            continue;
        }
        let (text, raw_words) = parse_enhanced_words(rest);
        if text.is_empty() {
            continue;
        }
        let base_stamp = stamps[0] as i64;
        for stamp in stamps {
            let line_shift = stamp as i64 - base_stamp;
            let t = (stamp as i64 + offset_ms).max(0) as u64;
            let words = raw_words.as_ref().map(|items| {
                items
                    .iter()
                    .map(|w| LyricsWord {
                        t: (w.t as i64 + offset_ms + line_shift).max(0) as u64,
                        d: w.d,
                        s: w.s.clone(),
                    })
                    .collect()
            });
            lines.push(LyricsLine {
                t,
                s: text.clone(),
                words,
                agent: None,
            });
        }
    }
    lines.sort_by_key(|line| line.t);
    lines
}

/// Parse enhanced LRC word markers like `<00:15.00>Word <00:15.50>timed`.
/// Returns collapsed plain text plus optional timed words when tags exist.
fn parse_enhanced_words(text: &str) -> (String, Option<Vec<LyricsWord>>) {
    let mut plain = String::with_capacity(text.len());
    let mut current_word = String::new();
    let mut current_t: Option<u64> = None;
    let mut words: Vec<LyricsWord> = Vec::new();
    let mut saw_tag = false;

    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut lookahead = String::new();
            let mut closed = false;
            for next in chars.by_ref() {
                if next == '>' {
                    closed = true;
                    break;
                }
                lookahead.push(next);
                if lookahead.len() > 24 {
                    break;
                }
            }
            if closed
                && lookahead.contains(':')
                && let Some(ms) = lrc_stamp_ms(&lookahead)
            {
                saw_tag = true;
                if let Some(prev_t) = current_t.take() {
                    let s = normalize_word_piece(&current_word);
                    if !s.is_empty() {
                        words.push(LyricsWord {
                            t: prev_t,
                            d: None,
                            s,
                        });
                    }
                }
                current_word.clear();
                current_t = Some(ms);
                continue;
            }
            plain.push('<');
            plain.push_str(&lookahead);
            if closed {
                plain.push('>');
            }
            if current_t.is_some() {
                current_word.push('<');
                current_word.push_str(&lookahead);
                if closed {
                    current_word.push('>');
                }
            }
        } else {
            plain.push(c);
            if current_t.is_some() {
                current_word.push(c);
            }
        }
    }

    if let Some(last_t) = current_t {
        let s = normalize_word_piece(&current_word);
        if !s.is_empty() {
            words.push(LyricsWord {
                t: last_t,
                d: None,
                s,
            });
        }
    }

    let collapsed = collapse(&plain);
    if !saw_tag || words.is_empty() {
        (collapsed, None)
    } else {
        fill_word_durations(&mut words);
        (collapsed, Some(words))
    }
}

/// TTML time: `HH:MM:SS.mmm`, `MM:SS.mmm` (with optional fractional part), or
/// `SS.mmm`. Returns total milliseconds.
fn ttml_time_ms(raw: &str) -> Option<u64> {
    let parts: Vec<&str> = raw.trim().split(':').collect();
    let parse_seconds = |part: &str| -> Option<u64> {
        let (whole, frac) = match part.split_once('.') {
            Some((w, f)) => (w, f),
            None => (part, ""),
        };
        let whole: u64 = whole.trim().parse().ok()?;
        let millis = if frac.is_empty() {
            0
        } else {
            let padded = format!("{frac:0<3}");
            padded.get(..3)?.parse::<u64>().ok()?
        };
        Some(whole * 1_000 + millis)
    };
    match parts.as_slice() {
        [h, m, s] => {
            let h: u64 = h.trim().parse().ok()?;
            let m: u64 = m.trim().parse().ok()?;
            Some(h * 3_600_000 + m * 60_000 + parse_seconds(s)?)
        }
        [m, s] => {
            let m: u64 = m.trim().parse().ok()?;
            Some(m * 60_000 + parse_seconds(s)?)
        }
        [s] => parse_seconds(s),
        _ => None,
    }
}

/// TTML (`<p begin="…">`, lrc.red, BiniLyrics, BetterLyrics, Unison). Concatenates
/// descendant span text, collapses whitespace, accepts three time shapes.
pub fn parse_ttml(input: &str) -> Vec<LyricsLine> {
    if input.trim().is_empty() {
        return Vec::new();
    }
    let mut reader = Reader::from_str(input);
    reader.config_mut().trim_text(false);

    let mut lines = Vec::new();
    let mut in_p = false;
    let mut begin_ms: Option<u64> = None;
    let mut line_agent: Option<String> = None;
    let mut depth_inside_p: usize = 0;
    let mut buffer = String::new();
    let mut in_timed_span = false;
    let mut span_begin: Option<u64> = None;
    let mut span_end: Option<u64> = None;
    let mut span_buf = String::new();
    let mut span_words: Vec<LyricsWord> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                let name = element.local_name();
                if name.as_ref() == "p" && !in_p {
                    in_p = true;
                    depth_inside_p = 0;
                    buffer.clear();
                    span_words.clear();
                    in_timed_span = false;
                    span_begin = None;
                    span_end = None;
                    span_buf.clear();
                    begin_ms = attr_time_ms(&element, "begin");
                    line_agent = attr_local_value(&element, "agent");
                } else if in_p {
                    if name.as_ref() == "span" && depth_inside_p == 0 {
                        let b = attr_time_ms(&element, "begin");
                        if let Some(t) = b {
                            in_timed_span = true;
                            span_begin = Some(t);
                            span_end = attr_time_ms(&element, "end");
                            span_buf.clear();
                        }
                    }
                    depth_inside_p += 1;
                }
            }
            Ok(Event::Empty(element)) => {
                // `<p .../>` carries no text; nothing to collect.
                if in_p && element.local_name().as_ref() == "p" {
                    begin_ms = None;
                }
            }
            Ok(Event::End(element)) => {
                if in_p && element.local_name().as_ref() == "p" && depth_inside_p == 0 {
                    in_p = false;
                    if let Some(t) = begin_ms.take() {
                        let text = collapse(&buffer);
                        if !text.is_empty() {
                            let words = if span_words.is_empty() {
                                None
                            } else {
                                fill_word_durations(&mut span_words);
                                Some(std::mem::take(&mut span_words))
                            };
                            lines.push(LyricsLine {
                                t,
                                s: text,
                                words,
                                agent: line_agent.take(),
                            });
                        }
                    }
                    line_agent = None;
                    span_words.clear();
                    in_timed_span = false;
                    span_begin = None;
                    span_end = None;
                    span_buf.clear();
                } else if in_p && depth_inside_p > 0 {
                    if in_timed_span
                        && depth_inside_p == 1
                        && element.local_name().as_ref() == "span"
                    {
                        if let Some(t) = span_begin.take() {
                            let s = normalize_word_piece(&span_buf);
                            if !s.is_empty() {
                                let d = span_end.take().map(|e| e.saturating_sub(t));
                                span_words.push(LyricsWord { t, d, s });
                            } else if span_buf.chars().any(char::is_whitespace)
                                && let Some(last) = span_words.last_mut()
                                && !last.s.ends_with(' ')
                            {
                                last.s.push(' ');
                            }
                        }
                        in_timed_span = false;
                        span_end = None;
                        span_buf.clear();
                    }
                    depth_inside_p -= 1;
                }
            }
            Ok(Event::Text(text)) => {
                if in_p && begin_ms.is_some() {
                    let inner = text.into_inner();
                    buffer.push_str(&inner);
                    if in_timed_span {
                        span_buf.push_str(&inner);
                    } else if inner.chars().any(char::is_whitespace)
                        && let Some(last) = span_words.last_mut()
                        && !last.s.ends_with(' ')
                    {
                        // Whitespace between `<span>`s separates words; keep it on
                        // the previous word so karaoke text doesn't run together.
                        last.s.push(' ');
                    }
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                // quick-xml 0.42 emits `&amp;` etc. as their own events.
                if in_p && begin_ms.is_some() {
                    if let Ok(Some(ch)) = reference.resolve_char_ref() {
                        buffer.push(ch);
                        if in_timed_span {
                            span_buf.push(ch);
                        }
                    } else if let Some(replacement) = match reference.as_ref() {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => None,
                    } {
                        buffer.push(replacement);
                        if in_timed_span {
                            span_buf.push(replacement);
                        }
                    }
                }
            }
            Ok(Event::CData(data)) => {
                if in_p && begin_ms.is_some() {
                    let inner = data.into_inner();
                    buffer.push_str(&inner);
                    if in_timed_span {
                        span_buf.push_str(&inner);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }

    lines.sort_by_key(|line| line.t);
    lines
}

fn attr_local_value(element: &quick_xml::events::BytesStart<'_>, local: &str) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|attr| attr.key.local_name().as_ref() == local)
        .and_then(|attr| {
            attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn attr_time_ms(element: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<u64> {
    element
        .try_get_attribute(name)
        .ok()
        .flatten()
        .and_then(|attr| {
            attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
        })
        .and_then(|value| ttml_time_ms(&value))
}

/// Parse `[start,dur]` at the start of a QRC line. Returns `(start, rest)`.
fn qrc_line_head(line: &str) -> Option<(u64, &str)> {
    let rest = line.strip_prefix('[')?;
    let (inside, after) = rest.split_once(']')?;
    let (start, duration) = inside.split_once(',')?;
    if duration.trim().is_empty() {
        // `[start,dur]`: both must be digits.
        return None;
    }
    let start: u64 = start.trim().parse().ok()?;
    let _duration: u64 = duration.trim().parse().ok()?;
    Some((start, after))
}

/// QRC (`[start,dur]word(s,d) word(s,d)…`, BetterLyrics Portato). Line time is
/// the line start; credit lines are dropped.
pub fn parse_qrc(input: &str) -> Vec<LyricsLine> {
    const CREDIT_PREFIXES: [&str; 5] = [
        "lyrics by",
        "composed by",
        "written by",
        "produced by",
        "arranged by",
    ];
    let mut lines = Vec::new();
    for raw in input.lines() {
        let line = raw.trim();
        let Some((start, remainder)) = qrc_line_head(line) else {
            continue;
        };
        let (text, words) = qrc_words_timed(remainder);
        let collapsed = collapse(&text);
        if collapsed.is_empty() {
            continue;
        }
        let lower = collapsed.to_lowercase();
        if CREDIT_PREFIXES
            .iter()
            .any(|prefix| lower.starts_with(prefix))
        {
            continue;
        }
        lines.push(LyricsLine {
            t: start,
            s: collapsed,
            words,
            agent: None,
        });
    }
    lines.sort_by_key(|line| line.t);
    lines
}

/// Split a QRC word body into literal text and optional timed words from
/// `(start,dur)` groups. Literal parentheses in the lyric survive because only
/// a group of `(digits,digits)` is treated as a timing.
fn qrc_words_timed(body: &str) -> (String, Option<Vec<LyricsWord>>) {
    let bytes = body.as_bytes();
    let mut out = String::with_capacity(body.len());
    let mut segment = String::new();
    let mut words = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            // Is this `(digits,digits)`?
            let mut j = i + 1;
            let digit_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > digit_start && j < bytes.len() && bytes[j] == b',' {
                let start_str = &body[digit_start..j];
                j += 1;
                let dur_start = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > dur_start && j < bytes.len() && bytes[j] == b')' {
                    let dur_str = &body[dur_start..j];
                    if let (Ok(t), Ok(d)) = (start_str.parse::<u64>(), dur_str.parse::<u64>()) {
                        let s = normalize_word_piece(&segment);
                        if !s.is_empty() {
                            words.push(LyricsWord { t, d: Some(d), s });
                        }
                        segment.clear();
                    }
                    // Drop the timing group from the display string.
                    i = j + 1;
                    continue;
                }
            }
            // Not a timing group: keep the literal `(` and retry after it.
            out.push('(');
            segment.push('(');
            i += 1;
        } else {
            // Copy one UTF-8 char's bytes.
            let ch_len = utf8_len(bytes[i]);
            let ch = &body[i..(i + ch_len).min(body.len())];
            out.push_str(ch);
            segment.push_str(ch);
            i += ch_len;
        }
    }
    let words = (!words.is_empty()).then_some(words);
    (out, words)
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else if first >> 3 == 0b11110 {
        4
    } else {
        1
    }
}

/// LyricsPlus JSON (`lyrics[].time` ms + `.text`). Untimed entries are dropped.
pub fn parse_lyrics_plus(json: &str) -> Vec<LyricsLine> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(items) = value.get("lyrics").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for item in items {
        let Some(t) = item.get("time").and_then(|v| v.as_u64()) else {
            continue;
        };
        let text = item
            .get("text")
            .and_then(|v| v.as_str())
            .map(collapse)
            .unwrap_or_default();
        if text.is_empty() {
            continue;
        }
        let words = item
            .get("syllabus")
            .and_then(|v| v.as_array())
            .map(|syllabus| {
                let mut list = Vec::new();
                for entry in syllabus {
                    let Some(wt) = entry.get("time").and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let wd = entry.get("duration").and_then(|v| v.as_u64());
                    let ws = entry
                        .get("text")
                        .and_then(|v| v.as_str())
                        .map(normalize_word_piece)
                        .unwrap_or_default();
                    if !ws.is_empty() {
                        list.push(LyricsWord {
                            t: wt,
                            d: wd,
                            s: ws,
                        });
                    }
                }
                list
            })
            .filter(|list| !list.is_empty());
        lines.push(LyricsLine {
            t,
            s: text,
            words,
            agent: None,
        });
    }
    lines.sort_by_key(|line| line.t);
    lines
}

/// Plain unsynced text: one line per non-empty row, every line `t = 0`.
pub fn parse_plain(input: &str) -> Vec<LyricsLine> {
    input
        .lines()
        .map(collapse)
        .filter(|line| !line.is_empty())
        .map(|s| LyricsLine {
            t: 0,
            s,
            words: None,
            agent: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LRC: &str = include_str!("../../tests/fixtures/lyrics/sample.lrc");
    const TTML: &str = include_str!("../../tests/fixtures/lyrics/sample.ttml");
    const QRC: &str = include_str!("../../tests/fixtures/lyrics/portato.qrc");
    const LP: &str = include_str!("../../tests/fixtures/lyrics/lyricsplus.json");

    fn times(lines: &[LyricsLine]) -> Vec<u64> {
        lines.iter().map(|l| l.t).collect()
    }

    #[test]
    fn lrc_parses_stamps_offset_and_repeats() {
        let lines = parse_lrc(LRC);
        // [offset:-250] shifts every stamp 250 ms earlier; the blank [00:18.00] is dropped.
        assert_eq!(times(&lines), vec![750, 5250, 9873, 14750, 18750, 19750]);
        assert_eq!(lines[0].s, "First synthetic line");
        assert_eq!(lines[1].s, "Repeated chorus line");
        assert_eq!(lines[2].s, "Third line with millis");
        assert_eq!(lines[3].s, "Word timed line");
    }

    #[test]
    fn lrc_drops_metadata_blank_lines_and_keeps_parentheses() {
        let lines = parse_lrc(LRC);
        assert!(
            lines
                .iter()
                .all(|l| !l.s.starts_with("[ti:") && !l.s.is_empty())
        );
        assert!(lines.iter().any(|l| l.s == "Line with (parentheses) kept"));
    }

    #[test]
    fn lrc_handles_crlf_and_garbage() {
        let input = "[00:01.00]One\r\nnot a lyric line\r\n[00:02.00]Two\r\n[bad]x\r\n";
        assert_eq!(times(&parse_lrc(input)), vec![1000, 2000]);
        assert!(parse_lrc("").is_empty());
        assert!(parse_lrc("no stamps at all").is_empty());
    }

    #[test]
    fn ttml_joins_spans_and_collapses_whitespace() {
        let lines = parse_ttml(TTML);
        assert_eq!(times(&lines), vec![12_500, 15_500, 21_000]);
        assert_eq!(lines[0].s, "Synthetic line");
        assert_eq!(lines[1].s, "Second spaced line");
        assert_eq!(lines[2].s, "Third & last line");
    }

    #[test]
    fn ttml_rejects_garbage_without_panicking() {
        assert!(parse_ttml("<tt><body><p begin=\"00:01.0\">Unclosed").len() <= 1);
        assert!(parse_ttml("not xml at all").is_empty());
        assert!(parse_ttml("").is_empty());
    }

    #[test]
    fn ttml_accepts_all_three_time_shapes() {
        let doc = r#"<tt><body><div>
            <p begin="00:00:05.000">A</p><p begin="00:06.000">B</p><p begin="7.5">C</p>
        </div></body></tt>"#;
        assert_eq!(times(&parse_ttml(doc)), vec![5_000, 6_000, 7_500]);
    }

    #[test]
    fn qrc_uses_line_start_and_rebuilds_text() {
        let lines = parse_qrc(QRC);
        assert_eq!(times(&lines), vec![19_311, 23_031]);
        assert_eq!(lines[0].s, "We're no strangers");
        assert_eq!(lines[1].s, "Keep these (brackets) here");
    }

    #[test]
    fn qrc_drops_credit_lines() {
        assert!(
            parse_qrc(QRC)
                .iter()
                .all(|l| !l.s.to_lowercase().contains("lyrics by"))
        );
        assert_eq!(
            parse_qrc("[0,100]Composed by: Someone\n[1,100]Real line").len(),
            1
        );
    }

    #[test]
    fn qrc_survives_malformed_input() {
        assert!(parse_qrc("").is_empty());
        assert!(parse_qrc("[abc]no offsets").is_empty());
        assert_eq!(parse_qrc("[100,50]plain text no words").len(), 1);
    }

    #[test]
    fn lrc_extracts_enhanced_word_timings() {
        let lines = parse_lrc(LRC);
        let words = lines[3].words.as_ref().expect("enhanced LRC words");
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].s, "Word ");
        assert_eq!(words[0].t, 14_750);
        assert_eq!(words[0].d, Some(500));
        assert_eq!(words[1].s, "timed ");
        assert_eq!(words[1].t, 15_250);
        assert_eq!(words[1].d, Some(500));
        assert_eq!(words[2].s, "line");
        assert_eq!(words[2].t, 15_750);
        assert_eq!(words[2].d, None);
        assert!(lines[0].words.is_none());
    }

    #[test]
    fn ttml_extracts_span_word_timings() {
        let lines = parse_ttml(TTML);
        let words = lines[0].words.as_ref().expect("TTML span words");
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].s, "Syn");
        assert_eq!(words[0].t, 12_500);
        assert_eq!(words[0].d, Some(300));
        assert_eq!(words[1].s, "thetic ");
        assert_eq!(words[1].t, 12_800);
        assert_eq!(words[1].d, Some(300));
        assert_eq!(words[2].s, "line");
        assert_eq!(words[2].t, 13_100);
        assert_eq!(lines[0].agent.as_deref(), Some("v1"));
        assert!(lines[1].agent.is_none());
        assert!(lines[1].words.is_none());
    }

    #[test]
    fn ttml_keeps_spaces_between_word_spans() {
        let doc = r#"<tt><body><div><p begin="1.0"><span begin="1.0" end="1.4">Atau</span> <span begin="1.4" end="1.8">pun</span> <span begin="1.8" end="2.2">saat</span></p></div></body></tt>"#;
        let lines = parse_ttml(doc);
        let words = lines[0].words.as_ref().expect("words");
        let joined: String = words.iter().map(|w| w.s.as_str()).collect();
        assert_eq!(joined.trim_end(), "Atau pun saat");
        assert_eq!(lines[0].s, "Atau pun saat");
    }

    #[test]
    fn qrc_extracts_word_timings_and_keeps_literal_brackets() {
        let lines = parse_qrc(QRC);
        let w0 = lines[0].words.as_ref().expect("QRC words");
        assert_eq!(w0.len(), 3);
        assert_eq!(w0[0].s, "We're ");
        assert_eq!(w0[0].t, 19_311);
        assert_eq!(w0[0].d, Some(228));
        assert_eq!(w0[2].s, "strangers ");

        let w1 = lines[1].words.as_ref().expect("QRC words with brackets");
        assert!(w1.iter().any(|w| w.s.contains("(brackets)")));
    }

    #[test]
    fn lyrics_plus_reads_time_and_text_and_drops_untimed() {
        let lines = parse_lyrics_plus(LP);
        assert_eq!(times(&lines), vec![27_395, 29_000]);
        assert_eq!(lines[0].s, "First synthetic line");
        let w0 = lines[0].words.as_ref().expect("LyricsPlus syllabus");
        assert_eq!(w0.len(), 1);
        assert_eq!(w0[0].t, 27_395);
        assert_eq!(w0[0].d, Some(154));
        assert_eq!(w0[0].s, "First ");
        assert!(lines[1].words.is_none());
        assert!(parse_lyrics_plus("{}").is_empty());
        assert!(parse_lyrics_plus("not json").is_empty());
    }

    #[test]
    fn plain_marks_every_line_at_zero() {
        let lines = parse_plain("One\n\n  Two  \nThree\n");
        assert_eq!(times(&lines), vec![0, 0, 0]);
        assert_eq!(lines[1].s, "Two");
    }
}
