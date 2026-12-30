//! The effort a consultation asks for and the level each reviewer is really sent.
//!
//! A reviewer thinks at its highest level by default (`max`, see [`super::prompt::presets::effort`]):
//! the panel exists to find what the coordinator missed, so nothing is saved on how hard a model
//! thinks. Every vendor names its levels differently, and some name them per model. The table in
//! [`vocabulary_map`] holds what EVERY model of a vocabulary takes; where the vendor's own program
//! keeps a list of its models on this machine (Codex, Vibe), [`sent_level`] reads the highest level
//! of the one model from that list, so a new model needs no release of C3. Kimi's `config.toml` is
//! such a list too, and there it decides alone: a model it names no levels for is sent none
//! ([`kimi_levels`], [`kimi_level`]).

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The values `--effort` takes, lowest first.
pub const LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The levels a vendor's model list may name, lowest first. A name that is not here is never chosen:
/// Codex lists `ultra` (it starts sub-agents by itself, which a reviewer must not do) and
/// `persistent` (it keeps working on its own) above `max`.
const LISTED_LEVELS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// `(mapping label, sent value)` of a requested level in a caps-v1 vocabulary
/// (`$script:EffortVocabularies`), or `None` for an unknown vocabulary or level.
pub(crate) fn vocabulary_map(vocab: &str, requested: &str) -> Option<(&'static str, &'static str)> {
    let (label, low, medium, high, xhigh, max) = match vocab {
        // `max` is in Codex's list for the models that take it ([`sent_level`]); the http engine
        // shares this vocabulary and has no such list.
        "openai" => ("openai", "low", "medium", "high", "xhigh", "xhigh"),
        "zai" => ("zai-v1", "low", "high", "high", "max", "max"),
        "mimo" => ("mimo-v1", "low", "medium", "high", "high", "high"),
        "ark" => ("ark-v1", "low", "medium", "high", "high", "high"),
        "kimi" => ("kimi-v1", "low", "high", "high", "max", "max"),
        "alibaba" => ("alibaba-v1", "low", "medium", "high", "xhigh", "xhigh"),
        // muse 'exec --reasoning-effort' takes none|minimal|low|medium|high|xhigh|max|ultra
        // (measured 2026-12-20: it refuses any other word).
        "muse" => ("muse-v1", "low", "medium", "high", "xhigh", "max"),
        "claude" => ("claude-v1", "low", "medium", "high", "xhigh", "max"),
        // grok's --reasoning-effort takes low/medium/high for every model; the models that take `xhigh`
        // are named by Grok's own list ([`sent_level`], asked for `xhigh` and `max`).
        "grok" => ("grok-v1", "low", "medium", "high", "high", "high"),
        // vibe's --thinking takes low/high across all Vibe catalog models (deepseek-v4-1-flash-1017
        // and zai-glm-5-3* reject medium with HTTP 400 code 3051; mistral-large-4-0 rejects max).
        // `max` comes from Vibe's catalog for the models that take it ([`sent_level`]).
        "vibe" => ("vibe-v1", "low", "high", "high", "high", "high"),
        // mcode's `--effort` takes low/medium/high/xhigh/max for MiniMax-M4 (measured 2026-12-20:
        // it refuses any other word and prints this list).
        "mcode" => ("mcode-v1", "low", "medium", "high", "xhigh", "max"),
        // zcode's `defaultModelSelection.options.reasoningLevel` for GLM-5.3/5.4 uses low/high/max.
        "zcode" => ("zcode-v1", "low", "high", "high", "max", "max"),
        // qwen's `model.reasoningEffort` takes low/medium/high/xhigh/max for every model and lowers a
        // level the model does not have by itself (measured on 0.31.0, 2026-12-27).
        "qwen" => ("qwen-v1", "low", "medium", "high", "xhigh", "max"),
        _ => return None,
    };
    let sent = match requested {
        "low" => low,
        "medium" => medium,
        "high" => high,
        "xhigh" => xhigh,
        "max" => max,
        _ => return None,
    };
    Some((label, sent))
}

/// What one reviewer is sent: the mapping's label, the level, and the vendor list that named the
/// level (`None` when the table did).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SentLevel {
    pub(crate) mapping: &'static str,
    pub(crate) sent: String,
    pub(crate) list: Option<&'static str>,
}

/// The level `requested` becomes for `model` on the caps key `host`. Only `max` (and Grok's
/// `xhigh`) asks the vendor's list; a model the list does not name, or a missing or unreadable list, leaves the table's value.
pub(crate) fn sent_level(
    host: &str,
    vocab: &str,
    model: &str,
    requested: &str,
) -> Option<SentLevel> {
    sent_level_in(
        host,
        vocab,
        model,
        requested,
        &PathBuf::from(crate::providers::get_codex_home()),
        vibe_home().as_deref(),
        grok_home().as_deref(),
    )
}

fn sent_level_in(
    host: &str,
    vocab: &str,
    model: &str,
    requested: &str,
    codex_home: &Path,
    vibe_home: Option<&Path>,
    grok_home: Option<&Path>,
) -> Option<SentLevel> {
    let (mapping, sent) = vocabulary_map(vocab, requested)?;
    let listed = match (requested, host) {
        ("max", "builtin:openai") => read_json(&codex_home.join("models_cache.json"))
            .and_then(|v| codex_top(&v, model))
            .map(|l| (l, "Codex's model list")),
        ("max", "engine:vibe") => vibe_home
            .and_then(|h| read_json(&h.join("model_catalog_cache.json")))
            .and_then(|v| vibe_top(&v, model))
            .map(|l| (l, "Vibe's model catalog")),
        ("max" | "xhigh", "engine:grok") => grok_home
            .and_then(|h| read_json(&h.join("models_cache.json")))
            .and_then(|v| grok_top(&v, model))
            .map(|l| (l, "Grok's model list")),
        _ => None,
    };
    Some(match listed {
        Some((level, list)) => SentLevel {
            mapping,
            sent: level.to_string(),
            list: Some(list),
        },
        None => SentLevel {
            mapping,
            sent: sent.to_string(),
            list: None,
        },
    })
}

/// Vibe's own folder: `VIBE_HOME`, else `.vibe` in the user's home.
pub(crate) fn vibe_home() -> Option<PathBuf> {
    let set = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
    set("VIBE_HOME").map(PathBuf::from).or_else(|| {
        set(crate::engines::claude_auth::home_var(cfg!(windows)))
            .map(|h| PathBuf::from(h).join(".vibe"))
    })
}

/// Grok's own folder: `GROK_HOME`, else `.grok` in the user's home.
fn grok_home() -> Option<PathBuf> {
    let set = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
    set("GROK_HOME").map(PathBuf::from).or_else(|| {
        set(crate::engines::claude_auth::home_var(cfg!(windows)))
            .map(|h| PathBuf::from(h).join(".grok"))
    })
}

/// Kimi's own folder: `KIMI_CODE_HOME`, else `.kimi-code` in the user's home.
pub(crate) fn kimi_home() -> Option<PathBuf> {
    let set = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
    set("KIMI_CODE_HOME").map(PathBuf::from).or_else(|| {
        set(crate::engines::claude_auth::home_var(cfg!(windows)))
            .map(|h| PathBuf::from(h).join(".kimi-code"))
    })
}

/// The levels Kimi's `config.toml` declares for `model` (`support_efforts` of its `[models."<id>"]`
/// table), as written there; empty when it declares none or cannot be read. A level the model does
/// not take ends the turn with an API error, so an empty list means: send nothing.
pub(crate) fn kimi_levels(model: &str) -> Vec<String> {
    kimi_home()
        .and_then(|h| c3_core::run_fs::read_bounded_text(h.join("config.toml")).ok())
        .map(|t| kimi_listed(&t, model))
        .unwrap_or_default()
}

fn kimi_listed(config: &str, model: &str) -> Vec<String> {
    let scanned = c3_core::config::scan_config_text("config.toml", config);
    let Some(entry) = scanned
        .tables()
        .find(|t| {
            matches!(t.segments.as_slice(), [m, id] if m == "models" && id.eq_ignore_ascii_case(model))
        })
        .and_then(|t| t.entry("support_efforts"))
        .filter(|e| e.kind == "array")
    else {
        return Vec::new();
    };
    // the scanner names the array's line and leaves its members to the reader
    let rest: Vec<&str> = config.lines().skip(entry.line - 1).collect();
    let rest = rest.join("\n");
    let Some((_, members)) = rest.split_once('[') else {
        return Vec::new();
    };
    quoted_members(members)
        .into_iter()
        .filter(|m| !m.is_empty() && m.bytes().all(|b| b.is_ascii_alphanumeric()))
        .collect()
}

/// The strings of a TOML array from behind its `[` to its `]`; what a comment holds is none.
fn quoted_members(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['"', '\'', '#', ']']) {
        let (mark, after) = (rest.as_bytes()[at], &rest[at + 1..]);
        rest = match mark {
            b']' => break,
            b'#' => after.split_once('\n').map_or("", |(_, r)| r),
            quote => match after.split_once(quote as char) {
                Some((member, r)) => {
                    out.push(member.to_string());
                    r
                }
                None => break,
            },
        };
    }
    out
}

/// The level `requested` becomes for a Kimi model with these `levels`: the highest one for `max`,
/// the level itself when the model has it, else the nearest below the table's value (above, when
/// there is none below). `None`: the model has no level C3 knows, nothing is sent.
pub(crate) fn kimi_level(levels: &[String], requested: &str) -> Option<String> {
    let top = top_of(levels.iter().map(String::as_str))?;
    if requested == "max" {
        return Some(top.to_string());
    }
    if levels.iter().any(|l| l == requested) {
        return Some(requested.to_string());
    }
    let rank = |l: &str| LISTED_LEVELS.iter().position(|x| *x == l);
    let wanted = rank(vocabulary_map("kimi", requested)?.1)?;
    let mut known: Vec<usize> = levels
        .iter()
        .filter_map(|l| rank(l))
        .filter(|i| *i > 0)
        .collect();
    known.sort_unstable();
    known
        .iter()
        .rev()
        .find(|i| **i <= wanted)
        .or(known.first())
        .map(|i| LISTED_LEVELS[*i].to_string())
}

fn read_json(path: &Path) -> Option<Value> {
    let text = c3_core::run_fs::read_bounded_text(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// The highest of the levels C3 knows among the names a list gives; `None` when it names none above
/// `none` (a model without a reasoning level keeps the table's value).
fn top_of<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'static str> {
    names
        .filter_map(|n| LISTED_LEVELS.iter().position(|l| *l == n))
        .max()
        .filter(|i| *i > 0)
        .map(|i| LISTED_LEVELS[i])
}

/// `models_cache.json` of Codex: `models[].slug`, `models[].supported_reasoning_levels[].effort`.
fn codex_top(cache: &Value, model: &str) -> Option<&'static str> {
    let m = cache["models"].as_array()?.iter().find(|m| {
        m["slug"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(model))
    })?;
    top_of(
        m["supported_reasoning_levels"]
            .as_array()?
            .iter()
            .filter_map(|l| l["effort"].as_str().or_else(|| l.as_str())),
    )
}

/// `models_cache.json` of Grok: `models.<id>.info.reasoning_efforts[].id`.
fn grok_top(cache: &Value, model: &str) -> Option<&'static str> {
    let (_, m) = cache["models"]
        .as_object()?
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(model))?;
    top_of(
        m["info"]["reasoning_efforts"]
            .as_array()?
            .iter()
            .filter_map(|l| l["id"].as_str()),
    )
}

/// `model_catalog_cache.json` of Vibe: one entry per account and server, each with
/// `payload.models[]` (`id`, `aliases`, `parameters.reasoning`). The newest entry that names the
/// model answers.
fn vibe_top(cache: &Value, model: &str) -> Option<&'static str> {
    let is_model = |v: &Value| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(model));
    let (_, m) = cache
        .as_object()?
        .values()
        .filter_map(|entry| {
            let m = entry["payload"]["models"].as_array()?.iter().find(|m| {
                is_model(&m["id"])
                    || m["aliases"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(is_model))
            })?;
            Some((entry["stored_at_timestamp"].as_f64().unwrap_or(0.0), m))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    top_of(
        m["parameters"]["reasoning"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn codex_list() -> Value {
        let levels =
            |l: &[&str]| -> Vec<Value> { l.iter().map(|e| json!({"effort": e})).collect() };
        json!({"models": [
            {"slug": "gpt-6.3-astra", "supported_reasoning_levels":
                levels(&["low", "medium", "high", "xhigh", "max", "ultra", "persistent"])},
            {"slug": "gpt-small", "supported_reasoning_levels": levels(&["low", "high"])},
            {"slug": "gpt-silent", "supported_reasoning_levels": []},
        ]})
    }

    fn vibe_list() -> Value {
        let model = |id: &str, alias: &str, r: &[&str]| json!({"id": id, "aliases": [alias], "parameters": {"reasoning": r}});
        json!({
            "old": {"stored_at_timestamp": 1.0, "payload": {"models": [
                model("mistral-5-0-flash", "mistral-5-flash", &["low", "high"])]}},
            "new": {"stored_at_timestamp": 2.0, "payload": {"models": [
                model("mistral-5-0-flash", "mistral-5-flash", &["low", "high", "max"]),
                model("mistral-large-4-0", "mistral-large-4", &["low", "medium", "high"])]}},
        })
    }

    #[test]
    fn every_vocabulary_maps_every_level_and_max_is_never_below_xhigh() {
        for vocab in [
            "openai", "zai", "mimo", "ark", "kimi", "alibaba", "muse", "claude", "grok", "vibe",
            "mcode", "zcode", "qwen",
        ] {
            let rank = |l: &str| {
                let sent = vocabulary_map(vocab, l)
                    .unwrap_or_else(|| panic!("{vocab} {l}"))
                    .1;
                LISTED_LEVELS
                    .iter()
                    .position(|x| *x == sent)
                    .expect("a known level")
            };
            for w in LEVELS.windows(2) {
                assert!(rank(w[0]) <= rank(w[1]), "{vocab}: {} above {}", w[0], w[1]);
            }
        }
        assert_eq!(vocabulary_map("openai", "ultra"), None);
        assert_eq!(vocabulary_map("nobody", "max"), None);
    }

    #[test]
    fn the_codex_list_names_the_top_level_and_never_one_that_starts_sub_agents() {
        let v = codex_list();
        assert_eq!(codex_top(&v, "gpt-6.3-astra"), Some("max"));
        assert_eq!(codex_top(&v, "GPT-6.3-Astra"), Some("max"));
        assert_eq!(codex_top(&v, "gpt-small"), Some("high"));
        assert_eq!(codex_top(&v, "gpt-silent"), None);
        assert_eq!(codex_top(&v, "gpt-unlisted"), None);
        assert_eq!(
            codex_top(&json!({"models": "no list"}), "gpt-6.3-astra"),
            None
        );
    }

    #[test]
    fn the_vibe_catalog_is_asked_by_id_or_alias_and_its_newest_entry_answers() {
        let v = vibe_list();
        assert_eq!(vibe_top(&v, "mistral-5-flash"), Some("max"));
        assert_eq!(vibe_top(&v, "mistral-5-0-flash"), Some("max"));
        assert_eq!(vibe_top(&v, "mistral-large-4"), Some("high"));
        assert_eq!(vibe_top(&v, "mistral-unlisted"), None);
        assert_eq!(vibe_top(&json!([]), "mistral-5-flash"), None);
    }

    #[test]
    fn a_kimi_model_takes_only_the_levels_its_config_declares() {
        let config = concat!(
            "default_model = \"kimi-code/k3\"\n\n",
            "[models.\"kimi-code/k3.1-pro\"]\nmodel = \"k3.1-pro\"\n",
            "support_efforts = [ \"low\", \"high\", \"max\" ]\ndefault_effort = \"high\"\n\n",
            "[models.\"kimi-code/two\"]\nsupport_efforts = [\n  \"low\", # \"max\" [not yet], it's dear\n  'high' # the top\n]\n\n",
            "[models.\"kimi-code/kimi-for-coding-highspeed\"]\ncapabilities = [ \"thinking\" ]\n",
        );
        let pro = kimi_listed(config, "kimi-code/k3.1-pro");
        assert_eq!(pro, ["low", "high", "max"]);
        assert_eq!(kimi_level(&pro, "max").as_deref(), Some("max"));
        assert_eq!(kimi_level(&pro, "xhigh").as_deref(), Some("max"));
        assert_eq!(kimi_level(&pro, "medium").as_deref(), Some("high"));
        assert_eq!(kimi_level(&pro, "low").as_deref(), Some("low"));
        let two = kimi_listed(config, "kimi-code/two");
        assert_eq!(two, ["low", "high"]);
        assert_eq!(kimi_level(&two, "max").as_deref(), Some("high"));
        assert_eq!(kimi_level(&two, "xhigh").as_deref(), Some("high"));
        // no levels declared, a model the file does not name, no file: nothing is sent
        for text in [config, "", "[models"] {
            let none = kimi_listed(text, "kimi-code/kimi-for-coding-highspeed");
            assert!(none.is_empty(), "{none:?}");
        }
        assert!(kimi_listed(config, "kimi-code/k9").is_empty());
        assert_eq!(kimi_level(&[], "max"), None);
        let high = ["high".to_string()];
        assert_eq!(kimi_level(&high, "low").as_deref(), Some("high"));
    }

    #[test]
    fn only_max_asks_a_list_and_a_missing_list_leaves_the_table() {
        let d = std::env::temp_dir().join(format!("c3-effort-{}", uuid::Uuid::new_v4()));
        let (codex, vibe, grok) = (d.join("codex"), d.join("vibe"), d.join("grok"));
        let sent = |host: &str, vocab: &str, model: &str, level: &str| {
            let homes = (Some(vibe.as_path()), Some(grok.as_path()));
            let s = sent_level_in(host, vocab, model, level, &codex, homes.0, homes.1).unwrap();
            (s.sent, s.list.is_some())
        };
        let astra = |level: &str| sent("builtin:openai", "openai", "gpt-6.3-astra", level);
        let flash = |level: &str| sent("engine:vibe", "vibe", "mistral-5-flash", level);
        assert_eq!(astra("max"), ("xhigh".into(), false));
        assert_eq!(flash("max"), ("high".into(), false));
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::create_dir_all(&vibe).unwrap();
        std::fs::write(codex.join("models_cache.json"), codex_list().to_string()).unwrap();
        std::fs::write(
            vibe.join("model_catalog_cache.json"),
            vibe_list().to_string(),
        )
        .unwrap();
        assert_eq!(astra("max"), ("max".into(), true));
        assert_eq!(astra("high"), ("high".into(), false));
        assert_eq!(flash("max"), ("max".into(), true));
        assert_eq!(flash("medium"), ("high".into(), false));
        let xai = |model: &str, level: &str| sent("engine:grok", "grok", model, level);
        assert_eq!(xai("grok-4.7", "max"), ("high".into(), false));
        std::fs::create_dir_all(&grok).unwrap();
        let ids = |l: &[&str]| -> Vec<Value> { l.iter().map(|e| json!({"id": e})).collect() };
        let list = json!({"models": {
            "grok-4.7": {"info": {"reasoning_efforts": ids(&["xhigh", "high", "medium", "low"])}},
            "grok-4.5": {"info": {"reasoning_efforts": ids(&["high", "medium", "low"])}},
        }});
        std::fs::write(grok.join("models_cache.json"), list.to_string()).unwrap();
        assert_eq!(xai("grok-4.7", "max"), ("xhigh".into(), true));
        assert_eq!(xai("grok-4.7", "xhigh"), ("xhigh".into(), true));
        assert_eq!(xai("grok-4.7", "high"), ("high".into(), false));
        assert_eq!(xai("grok-4.5", "max"), ("high".into(), true));
        assert_eq!(xai("grok-unlisted", "max"), ("high".into(), false));
        // the http engine shares the vocabulary, not Codex's list
        assert_eq!(
            sent("engine:http", "openai", "gpt-6.3-astra", "max"),
            ("xhigh".into(), false)
        );
        std::fs::write(codex.join("models_cache.json"), "{").unwrap();
        assert_eq!(astra("max"), ("xhigh".into(), false));
        let _ = std::fs::remove_dir_all(&d);
    }
}
