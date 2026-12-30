//! What one line of a vendor CLI's NDJSON event stream is: the engine's own record, a line
//! somebody else printed into the stream (a log line, a warning with colour codes), or a record
//! of the engine that is broken or cut.
//!
//! A vendor CLI that loses its network may print its own log lines to STDOUT after it has
//! answered completely (measured: mcode 0.8.8, `exec.completed` followed by a few hundred
//! `[02:31:20.162] WARN: ...` lines with colour codes). Such a line is skipped, counted and named
//! in a warning (number and first line, never the text); it never throws the reply away. A broken
//! record of the engine itself (`{"type":` cut in the middle) is still malformed.
//!
//! The run that copies the old PowerShell plugin (`C3_PLUGIN_COMPAT=1`) keeps the strict rule: a
//! line that is not a record is damaged, and nothing is stripped.

use serde_json::Value;

/// The kind of one non-blank line of an event stream.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StreamLine {
    /// A JSON object: the engine's own record.
    Record(Value),
    /// Not a record and not the engine's own: a log line somebody printed into the stream.
    Foreign,
    /// Starts like a record (`{`) but is not a JSON object: a broken or cut record of the engine.
    Damaged,
}

/// Classify one line (see the module doc), for the current spelling of the run.
pub(crate) fn stream_line(raw: &str) -> StreamLine {
    stream_line_in(raw, c3_core::spelling::plugin())
}

/// [`stream_line`] with the plugin mode given: `plugin == true` has no `Foreign` and strips
/// nothing, so whatever is not a record is `Damaged`, as the old strict rule had it.
pub(crate) fn stream_line_in(raw: &str, plugin: bool) -> StreamLine {
    if plugin {
        return match serde_json::from_str::<Value>(raw.trim()) {
            Ok(v) if v.is_object() => StreamLine::Record(v),
            _ => StreamLine::Damaged,
        };
    }
    let rest = strip_leading_noise(raw);
    match serde_json::from_str::<Value>(rest) {
        Ok(v) if v.is_object() => StreamLine::Record(v),
        _ if rest.starts_with('{') => StreamLine::Damaged,
        _ => StreamLine::Foreign,
    }
}

/// The record a line holds, `None` for a blank, foreign or damaged one: what a reader takes that only
/// looks for records and leaves the count of the others to somebody else.
pub(crate) fn record(raw: &str) -> Option<Value> {
    match stream_line(raw) {
        StreamLine::Record(v) => Some(v),
        _ => None,
    }
}

/// The numbers (1-based) of the damaged lines of a stream. `cut_allowed`: the last record line may be
/// cut (an attempt that was stopped or failed) and is not counted.
pub(crate) fn damaged_lines(text: &str, cut_allowed: bool) -> Vec<usize> {
    let lines = stream_lines(text);
    let last = last_record_line(&lines).filter(|_| cut_allowed);
    (0..lines.len())
        .filter(|i| Some(*i) != last)
        .filter(|i| !lines[*i].trim().is_empty() && stream_line(lines[*i]) == StreamLine::Damaged)
        .map(|i| i + 1)
        .collect()
}

/// The time of a stream's last event (`ts`/`timestamp`/`time`/`created_at`/`at` of its last record),
/// `""` when there is none. A log line or a cut record after it does not hide it; the plugin's
/// spelling looks at the last line only.
pub(crate) fn last_event_time(text: &str) -> String {
    last_event_time_in(text, c3_core::spelling::plugin())
}

/// [`last_event_time`] with the plugin mode given.
fn last_event_time_in(text: &str, plugin: bool) -> String {
    let looked_at = if plugin { 1 } else { usize::MAX };
    let last = stream_lines(text)
        .into_iter()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(looked_at)
        .find_map(|l| match stream_line_in(l, plugin) {
            StreamLine::Record(v) => Some(v),
            _ => None,
        });
    ["ts", "timestamp", "time", "created_at", "at"]
        .iter()
        .filter_map(|k| last.as_ref()?.get(k)?.as_str())
        .find(|s| !s.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// The line the live reader hands a tracker of tool calls: stripped as [`stream_line`] strips it
/// before a record, so whatever the final reader reads, the stall timer sees too (F33-5 of
/// release-0.2.24). The plugin's spelling strips nothing but whitespace, as its strict rule has it.
pub(crate) fn live_line(raw: &str) -> &str {
    live_line_in(raw, c3_core::spelling::plugin())
}

/// [`live_line`] with the plugin mode given.
pub(crate) fn live_line_in(raw: &str, plugin: bool) -> &str {
    if plugin {
        raw.trim()
    } else {
        strip_leading_noise(raw)
    }
}

/// Surrounding whitespace, a leading BOM and leading ANSI CSI sequences (ESC `[` ... up to a final
/// byte 0x40..=0x7e), repeatedly.
fn strip_leading_noise(raw: &str) -> &str {
    let mut s = raw;
    loop {
        let t = s.trim().trim_start_matches('\u{feff}').trim_start();
        let t = t.trim_end();
        if let Some(after) = t.strip_prefix("\x1b[") {
            s = match after.find(|c: char| ('\u{40}'..='\u{7e}').contains(&c)) {
                Some(p) => &after[p + 1..],
                None => "",
            };
            continue;
        }
        return t;
    }
}

/// The physical lines of a stream: `\n`, `\r\n` or a lone `\r` ends one, so the number of a line is the
/// one an editor shows (F02-13 of release-0.2.24).
pub(crate) fn stream_lines(text: &str) -> Vec<&str> {
    text.split('\n')
        .flat_map(|l| l.strip_suffix('\r').unwrap_or(l).split('\r'))
        .collect()
}

/// The index of the last line that is not blank and not [`StreamLine::Foreign`]: the line that may
/// be a cut last record (`allow_partial_last`) even when log lines follow it.
pub(crate) fn last_record_line(lines: &[&str]) -> Option<usize> {
    lines
        .iter()
        .rposition(|l| !l.trim().is_empty() && stream_line(l) != StreamLine::Foreign)
}

/// The warning for the lines skipped as foreign: `None` for none. It names the number and the
/// first line, NEVER the content of a skipped line (it may hold private data).
pub(crate) fn skipped_warning(engine: &str, count: usize, first: usize) -> Option<String> {
    if count == 0 {
        return None;
    }
    Some(format!(
        "{count} line(s) of the {engine} event stream are not the engine's records (first: line {first}) and were skipped"
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // (F02-13) A CRLF ends one line, not two.
    #[test]
    fn a_line_is_counted_as_an_editor_does() {
        assert_eq!(stream_lines("a\r\nb\nc\rd\r\n"), ["a", "b", "c", "d", ""]);
        assert_eq!(stream_lines("a\r\n\r\nb"), ["a", "", "b"]);
        let events = format!("{{\"type\":\"x\"}}\r\n{}\r\n", log_line());
        let foreign = |l: &&str| stream_line(l) == StreamLine::Foreign;
        assert_eq!(stream_lines(&events).iter().position(foreign), Some(1));
        let read = crate::engines::mcode::read_mcode_events(&events, true);
        assert_eq!((read.skipped, read.first_skipped), (1, 2));
    }

    // (F33-5) The live line is stripped as the final reader strips it; the plugin's spelling stays
    // strict, so a prefixed record opens nothing there.
    #[test]
    fn f33_5_the_live_line_is_stripped_but_not_in_the_plugin_spelling() {
        let started = r#"{"type":"item.started","item":{"id":"c1","type":"tool_call","toolCall":{"id":"c1","name":"glob","status":4}}}"#;
        let opens = |l: &str| crate::engines::mcode::mcode_tool_flight(l).delta();
        for prefix in ["\x1b[39m", "\u{feff}"] {
            let raw = format!("{prefix}{started}\r\n");
            assert_eq!(live_line_in(&raw, false), started, "{prefix:?}");
            assert_eq!(opens(live_line_in(&raw, false)), 1, "{prefix:?}");
            assert_eq!(opens(live_line_in(&raw, true)), 0, "{prefix:?}");
        }
        assert_eq!(live_line_in(&format!(" {started} \n"), true), started);
    }

    /// The real log lines mcode 0.8.8 printed into its event stream (real ESC bytes).
    pub(crate) const LOG_LINES: &str = "[02:31:20.162] \x1b[33mWARN\x1b[39m: \x1b[36m[] [eval-capture] local eval_steps upload failed {\"sessionId\":\"mvs_x\",\"error\":\"The operation was aborted due to timeout\"}\n\x1b[39m[02:31:20.164] \x1b[33mWARN\x1b[39m: \x1b[36m[] [eval-capture] local eval_steps upload failed {\"sessionId\":\"mvs_x\"}\n\x1b[39m\n";

    /// One log line of [`LOG_LINES`] (the first).
    pub(crate) fn log_line() -> &'static str {
        LOG_LINES.lines().next().unwrap()
    }

    /// `clean` (a good stream) with one real log line between its first two lines and the real log
    /// lines appended. Returns the text, the number of foreign lines in it and the 1-based number
    /// of the first one.
    pub(crate) fn with_log_lines(clean: &str) -> (String, usize, usize) {
        let clean = clean.replace("\r\n", "\n");
        let mut out = String::new();
        let mut first = 0;
        for (i, l) in clean.split_inclusive('\n').enumerate() {
            out.push_str(l);
            if first == 0 && !l.trim().is_empty() {
                if !l.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(log_line());
                out.push('\n');
                first = i + 2;
            }
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(LOG_LINES);
        (out, 1 + LOG_LINES.lines().count(), first)
    }

    /// `clean` with a record of the engine cut in the middle (`{"type":`) after its first line.
    /// Returns the text and the 1-based number of the damaged line.
    pub(crate) fn with_damaged_record(clean: &str) -> (String, usize) {
        let clean = clean.replace("\r\n", "\n");
        let mut out = String::new();
        let mut at = 0;
        for (i, l) in clean.split_inclusive('\n').enumerate() {
            out.push_str(l);
            if at == 0 && !l.trim().is_empty() {
                if !l.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("{\"type\":\n");
                at = i + 2;
            }
        }
        (out, at)
    }

    /// `clean` with its last record cut in the middle and the real log lines after it.
    pub(crate) fn with_cut_last_record_then_logs(clean: &str) -> String {
        let clean = clean.replace("\r\n", "\n");
        let mut lines: Vec<&str> = clean.lines().filter(|l| !l.trim().is_empty()).collect();
        let last = lines.pop().expect("a stream with a record");
        let mut k = last.len() / 2;
        while !last.is_char_boundary(k) {
            k -= 1;
        }
        let cut = &last[..k];
        format!("{}\n{cut}\n{LOG_LINES}", lines.join("\n"))
    }

    #[test]
    fn a_record_is_a_record() {
        assert_eq!(
            stream_line_in("  {\"a\":1}  ", false),
            StreamLine::Record(serde_json::json!({"a": 1}))
        );
    }

    #[test]
    fn a_record_behind_escape_sequences_or_a_bom_is_a_record() {
        let want = StreamLine::Record(serde_json::json!({"a": 1}));
        assert_eq!(stream_line_in("\x1b[39m{\"a\":1}", false), want);
        assert_eq!(stream_line_in("\x1b[1m\x1b[39;2m{\"a\":1}", false), want);
        assert_eq!(stream_line_in("\u{feff}{\"a\":1}", false), want);
        assert_eq!(stream_line_in("\u{feff}\x1b[0m {\"a\":1}", false), want);
    }

    #[test]
    fn the_real_log_line_is_foreign() {
        assert_eq!(stream_line_in(log_line(), false), StreamLine::Foreign);
        for l in LOG_LINES.lines() {
            assert_eq!(stream_line_in(l, false), StreamLine::Foreign, "{l:?}");
        }
    }

    #[test]
    fn a_cut_or_broken_record_is_damaged() {
        assert_eq!(stream_line_in("{\"a\":", false), StreamLine::Damaged);
        assert_eq!(
            stream_line_in("\x1b[39m{\"a\":", false),
            StreamLine::Damaged
        );
        assert_eq!(stream_line_in("{not json}", false), StreamLine::Damaged);
    }

    #[test]
    fn a_non_object_and_plain_text_are_foreign() {
        assert_eq!(stream_line_in("[1,2]", false), StreamLine::Foreign);
        assert_eq!(stream_line_in("42", false), StreamLine::Foreign);
        assert_eq!(stream_line_in("\"s\"", false), StreamLine::Foreign);
        assert_eq!(stream_line_in("hello", false), StreamLine::Foreign);
    }

    #[test]
    fn only_escape_sequences_or_whitespace_is_foreign() {
        assert_eq!(stream_line_in("\x1b[39m", false), StreamLine::Foreign);
        assert_eq!(
            stream_line_in(" \x1b[0m \x1b[39m ", false),
            StreamLine::Foreign
        );
        assert_eq!(stream_line_in("\x1b[", false), StreamLine::Foreign);
        assert_eq!(stream_line_in("", false), StreamLine::Foreign);
        assert_eq!(stream_line_in("   ", false), StreamLine::Foreign);
    }

    #[test]
    fn the_plugin_mode_has_no_foreign_and_strips_nothing() {
        assert_eq!(stream_line_in(log_line(), true), StreamLine::Damaged);
        assert_eq!(
            stream_line_in("\x1b[39m{\"a\":1}", true),
            StreamLine::Damaged
        );
        assert_eq!(
            stream_line_in("\u{feff}{\"a\":1}", true),
            StreamLine::Damaged
        );
        assert_eq!(stream_line_in("[1,2]", true), StreamLine::Damaged);
        assert_eq!(stream_line_in("{\"a\":", true), StreamLine::Damaged);
        assert_eq!(
            stream_line_in(" {\"a\":1} ", true),
            StreamLine::Record(serde_json::json!({"a": 1}))
        );
    }

    #[test]
    fn the_last_record_line_skips_foreign_and_blank_lines() {
        let log = log_line();
        assert_eq!(last_record_line(&[]), None);
        assert_eq!(last_record_line(&["", "  "]), None);
        assert_eq!(
            last_record_line(&["{\"a\":1}", "", log, "\x1b[39m", ""]),
            Some(0)
        );
        assert_eq!(
            last_record_line(&["{\"a\":1}", log, "{\"b\":", log]),
            Some(2)
        );
        assert_eq!(last_record_line(&[log, log]), None);
    }

    /// (@983) What follows the last record - a log line, a colour code in front, a cut record - does
    /// not hide its time.
    #[test]
    fn the_time_of_the_last_event_is_the_last_records() {
        let first = r#"{"type":"a","ts":"T1"}"#;
        let last = r#"{"type":"b","timestamp":"T2"}"#;
        for tail in ["", log_line(), "{\"type\":", "\x1b[39m"] {
            let text = format!("{first}\n{last}\n{tail}\n");
            assert_eq!(last_event_time_in(&text, false), "T2", "{tail:?}");
        }
        let prefixed = format!("{first}\n\x1b[39m{last}\n");
        assert_eq!(last_event_time_in(&prefixed, false), "T2");
        assert_eq!(last_event_time_in("", false), "");
        assert_eq!(last_event_time_in("{\"type\":\"a\"}\n", false), "");
        // the plugin's rule: the last line, as it is
        assert_eq!(last_event_time_in(&format!("{last}\n"), true), "T2");
        let noisy = format!("{last}\n{}\n", log_line());
        assert_eq!(last_event_time_in(&noisy, true), "");
    }

    #[test]
    fn the_damaged_lines_are_numbered_as_an_editor_does() {
        let text = format!("{{\"a\":1}}\r\n{{\"b\":\r\n{}\n{{\"c\":\n", log_line());
        assert_eq!(damaged_lines(&text, false), [2, 4]);
        assert_eq!(damaged_lines(&text, true), [2]);
        assert!(damaged_lines("", false).is_empty());
    }

    #[test]
    fn the_skipped_warning_names_the_number_and_the_first_line_only() {
        assert_eq!(skipped_warning("mcode", 0, 0), None);
        assert_eq!(
            skipped_warning("mcode", 3, 7).as_deref(),
            Some("3 line(s) of the mcode event stream are not the engine's records (first: line 7) and were skipped")
        );
    }
}
