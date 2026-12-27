//! The build's own tables as the votes name a player by them (E9, K10): the closed lists of
//! [`crate::telemetry::classes`] and nothing else - no published or downloaded list of models. They
//! belong to the rules number ([`c3_votes_client::RULES`], R19): the test below pins them to it.
//! What the events learnt after rules 1 is taken out here.

use std::sync::OnceLock;

use c3_votes_client::cases::{Tables, VendorRow};

use crate::telemetry::classes::{Vendor, ENGINES, OPENROUTER, OPENROUTER_VENDORS, VENDORS};

/// The engine the events have learnt since rules 1. The votes do not know it: another naming needs
/// another rules number, and the hub has to accept that one first. Until then a review through it is
/// `other` in a vote's reading, as an older build reads the same ledger; the events name it.
const ENGINE_SINCE_RULES_1: &str = "qwen";
/// The hosts that came with it.
const HOSTS_SINCE_RULES_1: [&str; 2] = ["qianwenaiapi.com", "qwencloudapi.com"];

fn row(v: &Vendor) -> VendorRow<'static> {
    static ALIBABA: OnceLock<Vec<&'static str>> = OnceLock::new();
    let newer = |h: &&str| HOSTS_SINCE_RULES_1.contains(h);
    VendorRow {
        class: v.class,
        hosts: if v.hosts.iter().any(|h| newer(&h)) {
            ALIBABA.get_or_init(|| v.hosts.iter().copied().filter(|h| !newer(&h)).collect())
        } else {
            v.hosts
        },
        engine: if v.engine == ENGINE_SINCE_RULES_1 {
            ""
        } else {
            v.engine
        },
        builtin: v.builtin,
        models: v.models,
    }
}

/// The closed lists of this build as rules 1 has them.
pub fn tables() -> Tables<'static> {
    static ROWS: OnceLock<Vec<VendorRow<'static>>> = OnceLock::new();
    static NAMED: OnceLock<Vec<&'static str>> = OnceLock::new();
    Tables {
        engines: NAMED.get_or_init(|| {
            let mut e = ENGINES.to_vec();
            e.retain(|x| *x != ENGINE_SINCE_RULES_1);
            e
        }),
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
                    RULES,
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
    // stage 1 makes the outcome.
    #[test]
    fn the_closed_lists_and_the_counting_are_those_of_rules_1() {
        const WHAT_TO_DO: &str = "\n\nThis build names players or counts cases differently from the \
builds whose votes carry this rules number. Votes of two countings under one number cannot be told \
apart at the hub, so the change needs, in this order: (1) the hub (xelth.com) accepts the next \
number and is deployed; (2) RULES in crates/c3-votes-client/src/lib.rs is raised to it; (3) the new \
digest is written here. A new model in a closed list is such a change. If neither the lists nor the \
counting changed and only a vector was added, write the new digest here alone.\n";
        assert_eq!(RULES, 1, "{WHAT_TO_DO}");
        let pinned = [
            (
                "the closed lists of crates/c3/src/telemetry/classes.rs",
                tables().digest(),
                "f41065d6b9f40ff5f710e3e1ca800dfb026c11e9be95a6b5aa43f7f935776093",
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

    // What came after rules 1 has no name in a vote; the same model on the older routes keeps its own.
    #[test]
    fn what_came_after_rules_1_is_other_in_a_vote() {
        let named = |engine: &str, url: &str| {
            let entry: LedgerEntry = serde_json::from_value(json!({"reviewer": {
                "engine": engine, "model": "qwen4-max", "provider_config": {"base_url": url}}}))
            .unwrap();
            tables().reviewer_token(&entry)
        };
        let plan = "https://token-plan.ap-southeast-1.maas.aliyuncs.com/v1";
        assert_eq!(named("claude", plan), "qwen4-max");
        assert_eq!(named("qwen", plan), "other");
        assert_eq!(named("qwen", ""), "other");
        for host in HOSTS_SINCE_RULES_1 {
            assert_eq!(named("claude", &format!("https://{host}/v1")), "other");
        }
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
                    .filter(|h| !HOSTS_SINCE_RULES_1.contains(*h))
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
