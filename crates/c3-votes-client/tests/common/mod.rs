//! Helpers of the client's tests: the accepted corpus of `crates/c3-votes`, a copy of the build's
//! tables, stage 1's identity for the vectors.

#![allow(dead_code)]

use serde_json::Value;

/// A vector file of the accepted corpus (`crates/c3-votes/vectors/`), parsed.
pub fn corpus(text: &str) -> Value {
    serde_json::from_str(text).expect("a vector file of the corpus parses")
}

/// Lowercase or uppercase hex to bytes.
pub fn unhex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex: {s}");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

/// A 32-byte seed from 64 hex.
pub fn seed(s: &str) -> [u8; 32] {
    unhex(s).try_into().expect("32 bytes")
}

/// Key A of the corpus: `000102...1f`.
pub fn seed_a() -> [u8; 32] {
    std::array::from_fn(|i| i as u8)
}

/// Key B of the corpus: `202122...3f`.
pub fn seed_b() -> [u8; 32] {
    std::array::from_fn(|i| 0x20 + i as u8)
}

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{k} is a string in {v}"))
}

#[cfg(feature = "records")]
pub mod tables {
    //! A copy of the build's own tables (`crates/c3/src/telemetry/classes.rs`: `ENGINES`,
    //! `VENDORS`, `OPENROUTER`, `OPENROUTER_VENDORS`, `CLAUDE_MODELS`) as of this crate's first
    //! version. Phase 2 passes the constants themselves; its test of `cases::name` against
    //! `reviewer_class` on an empty published set is the one with the real tables.

    use c3_votes_client::cases::{Tables, VendorRow};

    pub const ENGINES: [&str; 11] = [
        "codex", "agy", "muse", "claude", "grok", "kimi", "vibe", "mcode", "zcode", "mimo", "http",
    ];

    pub const CLAUDE_MODELS: [&str; 17] = [
        "opus",
        "sonnet",
        "haiku",
        "fable",
        "claude-fable-5-2",
        "claude-fable-5-1",
        "claude-fable-5",
        "claude-opus-5-5",
        "claude-opus-5",
        "claude-opus-4-8",
        "claude-opus-4-7",
        "claude-opus-4-6",
        "claude-sonnet-5-5",
        "claude-sonnet-5",
        "claude-sonnet-4-6",
        "claude-haiku-5-5",
        "claude-haiku-4-5",
    ];

    const fn row<'a>(
        class: &'a str,
        hosts: &'a [&'a str],
        engine: &'a str,
        builtin: &'a str,
        models: &'a [&'a str],
    ) -> VendorRow<'a> {
        VendorRow {
            class,
            hosts,
            engine,
            builtin,
            models,
        }
    }

    pub static VENDORS: [VendorRow<'static>; 12] = [
        row(
            "openai",
            &["openai.com", "chatgpt.com"],
            "",
            "openai",
            &[
                "gpt-5.1",
                "gpt-6-astra",
                "gpt-6.1-sol",
                "gpt-6.2-astra",
                "gpt-6.2-sol",
                "o4-mini",
                "gpt-6.3-astra",
            ],
        ),
        row(
            "zai",
            &["z.ai", "bigmodel.cn"],
            "zcode",
            "",
            &[
                "glm-5.4",
                "glm-5.3",
                "glm-5.3-flash",
                "glm-5.3-flashx",
                "glm-5.2",
                "glm-5.1",
                "glm-5",
                "glm-5-turbo",
                "glm-4.7",
                "glm-4.6",
                "glm-4.5",
                "glm-4.5-air",
            ],
        ),
        row(
            "xiaomi",
            &["xiaomimimo.com"],
            "mimo",
            "",
            &[
                "mimo-v2.6-pro",
                "mimo-v2.6-flash",
                "mimo-v2.6-pro-ultraspeed",
                "mimo-v2.5-pro",
                "mimo-v2.5",
            ],
        ),
        row(
            "byteplus",
            &["bytepluses.com"],
            "",
            "",
            &[
                "dola-seed-2.0-pro",
                "dola-seed-2.0-lite",
                "dola-seed-2.0-code",
                "bytedance-seed-code",
                "glm-5.3-flash",
                "glm-5.2",
                "glm-5.1",
                "kimi-k2.5",
                "gpt-oss-120b",
                "deepseek-v4.1-flash",
                "deepseek-v4-flash",
                "deepseek-v4-pro",
                "deepseek-v4-1-flash",
                "deepseek-v4-1-flash-261017",
                "dola-seed-2-0-pro",
            ],
        ),
        row(
            "moonshot",
            &["kimi.ai", "moonshot.ai"],
            "kimi",
            "",
            &[
                "k3",
                "k3-256k",
                "kimi-for-coding",
                "kimi-for-coding-highspeed",
                "kimi-k2.5",
                "kimi-k3",
                "k3.1-pro",
                "kimi-code/k3",
                "kimi-code/k3-256k",
                "kimi-code/k3.1-pro",
                "kimi-code/k3.1-pro-highspeed",
                "kimi-code/kimi-for-coding",
                "kimi-code/kimi-for-coding-highspeed",
            ],
        ),
        row(
            "alibaba",
            &["aliyuncs.com"],
            "",
            "",
            &[
                "qwen3.8-max",
                "qwen3.8-flash",
                "qwen3.7-max",
                "qwen3.7-plus",
                "qwen3.6-flash",
                "deepseek-v4.1-flash",
                "deepseek-v4-pro",
                "deepseek-v4-pro-0813",
                "deepseek-v4-flash-0731",
                "glm-5.3",
                "glm-5.2",
                "qwen4-max",
                "deepseek-v4.1-flash-1017",
            ],
        ),
        row(
            "minimax",
            &["api.minimax.io", "api.minimax.cn"],
            "mcode",
            "",
            &[
                "minimax-m4",
                "minimax-m3.1-flash",
                "minimax-m3",
                "minimax/minimax-m4",
                "minimax/minimax-m3.1-flash",
                "minimax/minimax-m3",
                "deepseek-flash",
            ],
        ),
        row(
            "google",
            &[],
            "agy",
            "",
            &[
                "gemini-3.8-flash-high",
                "gemini-3.8-flash-medium",
                "gemini-3.8-flash-low",
                "gemini-3.1-pro-high",
                "gemini-3.1-pro-low",
                "gemini-4-neon-low",
                "gemini-4-neon-medium",
                "gemini-4-neon-high",
                "gemini-4-neon-xhigh",
                "gemini-4-carbon-low",
                "gemini-4-carbon-medium",
                "gemini-4-carbon-high",
                "gemini-4-carbon-xhigh",
                "gemini-4-hydrogen-low",
                "gemini-4-hydrogen-medium",
                "gemini-4-hydrogen-high",
                "gemini-4-hydrogen-xhigh",
                "gemini-helium-low",
                "gemini-helium-medium",
                "gemini-helium-high",
                "gemini-helium-xhigh",
                "gemini-4-argon-low",
                "gemini-4-argon-medium",
                "gemini-4-argon-high",
                "gemini-4-argon-xhigh",
            ],
        ),
        row(
            "meta",
            &[],
            "muse",
            "",
            &[
                "muse-spark-1.3",
                "muse-spark-1.3-contributor",
                "muse-wonder-1.0",
                "muse-ember-1.1",
            ],
        ),
        row("anthropic", &[], "claude", "", &CLAUDE_MODELS),
        row(
            "xai",
            &["api.x.ai", "grok.com", "x.ai"],
            "grok",
            "",
            &["grok-4.7", "grok-4.7-build-fast", "grok-4.6", "grok-4.5"],
        ),
        row(
            "mistral",
            &["api.mistral.ai", "mistral.ai"],
            "vibe",
            "",
            &[
                "mistral-large-4",
                "mistral-large-4-0",
                "mistral-5-flash",
                "mistral-5-0-flash",
                "mistral-5-nano",
                "mistral-5-0-nano",
                "mistral-medium",
                "mistral-medium-3.5",
                "mistral-medium-latest",
                "devstral-2",
                "devstral-medium",
                "devstral-small",
                "deepseek-v4-1-flash-1017",
                "zai-glm-5-3",
                "zai-glm-5-3-flash",
            ],
        ),
    ];

    pub const OPENROUTER_VENDORS: [(&str, &str); 9] = [
        ("openai", "openai"),
        ("anthropic", "anthropic"),
        ("google", "google"),
        ("z-ai", "zai"),
        ("moonshotai", "moonshot"),
        ("minimax", "minimax"),
        ("xiaomi", "xiaomi"),
        ("qwen", "alibaba"),
        ("meta-llama", "meta"),
    ];

    pub fn build() -> Tables<'static> {
        Tables {
            engines: &ENGINES,
            vendors: &VENDORS,
            openrouter: row("openrouter", &["openrouter.ai"], "", "", &[]),
            openrouter_vendors: &OPENROUTER_VENDORS,
        }
    }
}

#[cfg(feature = "records")]
pub mod identity {
    //! Stage 1's identity of models for the vectors: a player is its `player_key`, named by
    //! `model_key` of its last segment; a model is left out when its player key is the key of a
    //! coordinator's model or of a judge. (`crates/c3`'s `LocalIdentity` leaves out by lab and
    //! family; on the vectors both leave out the same replies.)

    use c3_core::arena::{player_key, Identity};
    use c3_core::ledger::Coordinator;

    pub struct ByKey;

    impl Identity for ByKey {
        fn player(&self, _provider: &str, model: &str) -> (String, String) {
            let m = model.trim();
            let last = m.rsplit_once('/').map_or(m, |(_, l)| l);
            (player_key(model), c3_core::host::model_key(last))
        }

        fn left_out(
            &self,
            _provider: &str,
            model: &str,
            coordinators: &[Coordinator],
            judges: &[String],
        ) -> bool {
            let key = player_key(model);
            coordinators
                .iter()
                .filter_map(|c| c.model.as_deref())
                .chain(judges.iter().map(String::as_str))
                .any(|m| player_key(m) == key)
        }
    }
}
