//! The build's own tables as the votes name a player by them (E9, K10): the closed lists of
//! [`crate::telemetry::classes`] and nothing else - no published or downloaded list of models. They
//! belong to the rules number ([`c3_votes_client::RULES`], R19): the test below pins them to it.
//! `docs/arena-names.json` lists every name they can give; the hub (xelth.com) holds a copy and has a
//! row for each.

use std::sync::OnceLock;

use c3_votes_client::cases::{Tables, VendorRow};

use crate::telemetry::classes::{Vendor, ENGINES, OPENROUTER, OPENROUTER_VENDORS, VENDORS};

fn row(v: &Vendor) -> VendorRow<'static> {
    VendorRow {
        class: v.class,
        hosts: v.hosts,
        engine: v.engine,
        builtin: v.builtin,
        models: v.models,
    }
}

/// The closed lists of this build.
pub fn tables() -> Tables<'static> {
    static ROWS: OnceLock<Vec<VendorRow<'static>>> = OnceLock::new();
    Tables {
        engines: &ENGINES,
        vendors: ROWS.get_or_init(|| VENDORS.iter().map(row).collect()),
        openrouter: row(&OPENROUTER),
        openrouter_vendors: &OPENROUTER_VENDORS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::classes::{model_token_with, vendor_of_reviewer};
    use c3_core::ledger::LedgerEntry;
    use c3_votes::Payload;
    use c3_votes_client::cases::{read_task, snapshot, Snapshot};
    use c3_votes_client::{Key, RULES};
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};
    use std::collections::{BTreeMap, BTreeSet};

    const WHAT_TO_DO: &str = "\n\nThis build names players or counts cases differently from the \
builds whose votes carry this rules number. Votes of two countings under one number cannot be told \
apart at the hub, so the change needs, in this order: (1) the hub (xelth.com) accepts the next \
number and is deployed; (2) RULES in crates/c3-votes-client/src/lib.rs is raised to it; (3) the new \
digest is written here; (4) docs/arena-names.json is written again (C3_WRITE_ARENA_NAMES=1 cargo test \
-p c3 --lib the_names_file) and copied to xelth.com, whose test asks for a row of every new name. A \
new model in a closed list is such a change. If neither the lists nor the counting changed and only \
a vector was added, write the new digest here alone.\n";

    /// The rules number the corpora were made with. It stands in every message, so the counting is
    /// measured under it whatever [`RULES`] is.
    const CORPUS_RULES: u64 = 1;

    /// What stage 1 counts in the accepted corpus and the client's own (87 tasks): for every case
    /// its stage-1 result, its sent outcome and its snapshot, under one key.
    fn counting_digest() -> String {
        let key = Key::from_seed(std::array::from_fn(|i| i as u8));
        let mut h = Sha256::new();
        for corpus in [
            include_str!("../../../../c3-votes/vectors/ledger.json"),
            include_str!("../../../../c3-votes-client/vectors/ledger2.json"),
        ] {
            let corpus: Value = serde_json::from_str(corpus).unwrap();
            for v in corpus["vectors"].as_array().unwrap() {
                let read = read_task(
                    v["task"].as_str().unwrap(),
                    &v["sessions_json"],
                    &v["findings_json"],
                    &key,
                    CORPUS_RULES,
                    &tables(),
                    &crate::arena::LocalIdentity,
                );
                h.update(v["name"].as_str().unwrap());
                let Ok(cases) = read else {
                    h.update(b"unread");
                    continue;
                };
                for c in cases {
                    h.update(&c.digest);
                    let vote = c.stage1.as_ref().and_then(c3_core::arena::case_vote);
                    h.update(format!("{vote:?}"));
                    h.update(c.outcome.wire_bytes());
                    if let Snapshot::Message(m) = snapshot(&c) {
                        h.update(Payload::Case(m).encode());
                    }
                }
            }
        }
        c3_votes::hex::encode(&h.finalize())
    }

    // R19: what the hub counts under one rules number means one thing. The lists name the players,
    // stage 1 makes the outcome. The counting's digest is the one of rules 1: rules 2 only added
    // names, so the hub counts the cases of both numbers in one table.
    #[test]
    fn the_closed_lists_and_the_counting_are_those_of_rules_2() {
        assert_eq!(RULES, 2, "{WHAT_TO_DO}");
        let pinned = [
            (
                "the closed lists of crates/c3/src/telemetry/classes.rs",
                tables().digest(),
                "54f73548f9c2a5cabda28db9a3dea454ece598727db731e053fae258b56afcb4",
            ),
            (
                "stage 1's counting (crates/c3-core/src/arena.rs), or the corpus it is measured on,",
                counting_digest(),
                "6c93172b121fc18b914fb543f40036fd56823a30d969e3b94998dd65740f6ac3",
            ),
        ];
        let changed: Vec<String> = pinned
            .iter()
            .filter(|(_, now, then)| now != then)
            .map(|(what, now, then)| format!("{what} changed: {then} -> {now}"))
            .collect();
        assert!(changed.is_empty(), "{}{WHAT_TO_DO}", changed.join("\n"));
    }

    /// `docs/arena-names.json` as this build's tables give it: every player key a vote can carry
    /// with the tokens that make it, the aliases left out (E9). OpenRouter's tokens
    /// (`<slug>/<token>`) make the same keys.
    fn names_file() -> String {
        let mut keys: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for token in VENDORS.iter().flat_map(|v| v.models) {
            if c3_core::claude::is_alias(token) {
                continue;
            }
            let key = c3_core::arena::player_key(token);
            assert!(c3_votes::Model::new(&key).is_ok(), "{token} -> {key}");
            keys.entry(key).or_default().insert(token);
        }
        let rows: Vec<String> = keys
            .iter()
            .map(|(key, tokens)| format!("  {}", json!({ "key": key, "tokens": tokens })))
            .collect();
        format!(
            "{{\n \"about\": {},\n \"rules\": {RULES},\n \"tables\": \"{}\",\n \"names\": [\n{}\n ]\n}}\n",
            json!("Every model name a vote of the C3 arena can carry. Written by C3 from its closed lists (crates/c3/src/telemetry/votes/names.rs); xelth.com holds the same bytes."),
            tables().digest(),
            rows.join(",\n")
        )
    }

    // The hub shows a model only when its own list has a row for it. It tests that list against its
    // copy of this file, so a model added here alone fails there once the copy is refreshed.
    #[test]
    fn the_names_file_is_what_the_tables_give() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs")
            .join("arena-names.json");
        let want = names_file();
        if std::env::var_os("C3_WRITE_ARENA_NAMES").is_some() {
            std::fs::write(&path, &want).unwrap();
        }
        let held = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            held == want,
            "docs/arena-names.json is not what this build's lists give.{WHAT_TO_DO}"
        );
    }

    // What rules 2 brought has its name in a vote: the engine, the two hosts, the models.
    #[test]
    fn what_rules_2_brought_is_named_in_a_vote() {
        let named = |engine: &str, url: &str, model: &str| {
            let entry: LedgerEntry = serde_json::from_value(json!({"reviewer": {
                "engine": engine, "model": model, "provider_config": {"base_url": url}}}))
            .unwrap();
            tables().reviewer_token(&entry)
        };
        let plan = "https://token-plan.ap-southeast-1.maas.aliyuncs.com/v1";
        let kimi = "https://api.kimi.ai/coding/";
        for (engine, url, model) in [
            ("claude", plan, "qwen4-max"),
            ("qwen", plan, "qwen4-max"),
            ("qwen", "", "qwen4-max"),
            ("claude", "https://api.qianwenaiapi.com/v1", "qwen4-max"),
            ("claude", "https://api.qwencloudapi.com/v1", "qwen4-max"),
            ("claude", plan, "glm-5.4"),
            ("claude", plan, "deepseek-v4.1-flash-1214"),
            ("claude", kimi, "k3.1-pro-highspeed"),
            ("claude", kimi, "k3.2-flash"),
            ("kimi", "", "kimi-code/k3.2-flash"),
        ] {
            assert_eq!(named(engine, url, model), model, "{engine} {url}");
        }
        assert_eq!(named("qwen", "", "private-model"), "other");
    }

    // Every model C3 declares for a host of a listed vendor (the effort tables) has a name there: a
    // model added to those lists alone would play without a name.
    #[test]
    fn every_declared_model_has_a_name() {
        let mut seen = 0;
        for host in c3_core::effort::DECLARED_HOSTS {
            let Some(c3_core::effort::Models::List(models)) =
                c3_core::effort::caps(host).map(|c| c.models)
            else {
                continue;
            };
            for model in models {
                let entry: LedgerEntry = serde_json::from_value(json!({"reviewer": {
                    "engine": "claude", "model": model,
                    "provider_config": {"base_url": format!("https://{host}/v1")}}}))
                .unwrap();
                assert_eq!(tables().reviewer_token(&entry), *model, "{host}");
                seen += 1;
            }
        }
        assert!(seen > 40, "{seen}");
    }

    // The tables give the very name the events carry, with nothing published: every engine, every
    // listed model in three spellings, every vendor's host, OpenRouter's slugs, and outsiders.
    #[test]
    fn the_names_are_those_of_the_events_with_nothing_published() {
        let empty = Default::default();
        let t = tables();
        let mut models: Vec<String> = VENDORS
            .iter()
            .flat_map(|v| v.models.iter())
            .flat_map(|m| {
                [
                    m.to_string(),
                    format!("{}[1M]", m.to_uppercase()),
                    m.replace('-', "."),
                ]
            })
            .collect();
        for (slug, class) in OPENROUTER_VENDORS {
            for v in VENDORS.iter().filter(|v| v.class == class) {
                models.extend(v.models.iter().map(|m| format!("{slug}/{m}")));
            }
        }
        models.extend(["", " ", "private-model", "x/y"].map(String::from));
        let few: Vec<String> = VENDORS
            .iter()
            .filter_map(|v| v.models.first())
            .map(|m| m.to_string())
            .chain(["", "private-model"].map(String::from))
            .collect();
        let mut configs = vec![json!({}), json!({"base_url": "https://private.example/v1"})];
        for v in VENDORS.iter().chain([&OPENROUTER]) {
            configs.extend(
                v.hosts
                    .iter()
                    .map(|h| json!({"base_url": format!("https://api.{h}/v1")})),
            );
        }
        let mut engines: Vec<&str> = t.engines.to_vec();
        engines.extend(["", "nobody"]);
        let mut listed = 0;
        for engine in engines {
            for config in &configs {
                // every model on the engine that reads the vendor from the host; on the others the first
                // of each vendor and the outsiders
                let all = engine == "codex";
                for model in models.iter().filter(|m| all || few.contains(*m)) {
                    let entry: LedgerEntry = serde_json::from_value(json!({
                        "reviewer": {"engine": engine, "model": model, "provider_config": config}
                    }))
                    .unwrap();
                    let e = if engine.is_empty() { "codex" } else { engine };
                    let vendor = ENGINES
                        .contains(&e)
                        .then(|| vendor_of_reviewer(e, &entry.reviewer.provider_config))
                        .flatten();
                    let want = model_token_with(vendor, model, &empty);
                    assert_eq!(t.reviewer_token(&entry), want, "{engine} {config} {model}");
                    listed += usize::from(want != "other" && want != "unknown");
                }
            }
        }
        assert!(listed > 500, "{listed}");
    }
}
