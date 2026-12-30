//! Effort vocabularies and the caps-v1 capability table, ported from
//! `codex-consult-common.ps1` (`$script:EffortCaps`, `$script:EffortVocabularies`,
//! the declared-model lists and `Get-SchemaTransport`).

pub const CAPS_VERSION: &str = "caps-v1";

/// The declared models for an endpoint, or `Any` when the vocabulary applies to
/// every model on the host.
#[derive(Debug, Clone)]
pub enum Models {
    Any,
    List(&'static [&'static str]),
}

/// One caps-v1 row: vocabulary label, declared models, schema transport.
#[derive(Debug, Clone)]
pub struct Caps {
    pub vocabulary: &'static str,
    pub models: Models,
    pub schema_transport: &'static str,
}

const ZAI_MODELS: &[&str] = &[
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
];
/// The known MiMo models (the endpoint rows below and the `mimo` engine; the engine also takes any
/// id of the MiMo shape, [`crate::mimo::MODEL_RE`]).
pub(crate) const MIMO_MODELS: &[&str] = &[
    "mimo-v2.6-pro",
    "mimo-v2.6-flash",
    "mimo-v2.6-pro-ultraspeed",
    "mimo-v2.5-pro",
    "mimo-v2.5",
];
const ARK_MODELS: &[&str] = &[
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
];
const KIMI_MODELS: &[&str] = &[
    "k3",
    "k3-256k",
    "k3.1-pro",
    "k3.1-pro-highspeed",
    "k3.2-flash",
    "kimi-for-coding",
    "kimi-for-coding-highspeed",
];
const ALIBABA_MODELS: &[&str] = &[
    "qwen4-max",
    "qwen3.8-max",
    "qwen3.8-flash",
    "qwen3.7-max",
    "qwen3.7-plus",
    "qwen3.6-flash",
    "deepseek-v4.1-flash",
    "deepseek-v4.1-flash-1017",
    "deepseek-v4.1-flash-1214",
    "deepseek-v4-pro",
    "deepseek-v4-pro-0813",
    "deepseek-v4-flash-0731",
    "glm-5.4",
    "glm-5.3",
    "glm-5.2",
];
const MUSE_MODELS: &[&str] = &[
    "muse-spark-1.3",
    "muse-spark-1.3-contributor",
    "muse-wonder-1.0",
    "muse-ember-1.1",
];

/// The declared caps-v1 host keys (excluding `engine:*`), ordinal-sorted — for the "no effort
/// vocabulary declared for <host>" refusal (`codex-consult-common.ps1:2718`). Kept in sorted
/// order literally so it needs no runtime sort.
pub const DECLARED_HOSTS: &[&str] = &[
    "api.kimi.ai",
    "api.xiaomimimo.com",
    "api.z.ai",
    "ark.ap-southeast.bytepluses.com",
    "builtin:openai",
    "open.bigmodel.cn",
    "token-plan-ams.xiaomimimo.com",
    "token-plan-cn.xiaomimimo.com",
    "token-plan.ap-southeast-1.maas.aliyuncs.com",
];

/// Why `model` on the caps key `host` is sent no effort although the host's row would name one, or
/// `None`. The rows of [`caps`] speak for a host; these are the models that differ from it.
pub fn no_effort_reason(host: &str, model: &str) -> Option<&'static str> {
    match host {
        // the plan's model list declares no level for it, only for the other Kimi models
        "api.kimi.ai" if model.eq_ignore_ascii_case("kimi-for-coding-highspeed") => {
            Some("the model declares no effort level")
        }
        // agy refuses --effort beside such an id ("conflicts with --effort")
        "engine:agy" if id_carries_level(model) => Some("the level is part of the model id"),
        _ => None,
    }
}

/// Whether a model id ends in an effort level (`gemini-4-neon-xhigh`).
fn id_carries_level(model: &str) -> bool {
    model.rsplit_once('-').is_some_and(|(_, last)| {
        ["minimal", "low", "medium", "high", "xhigh", "max"]
            .iter()
            .any(|l| last.eq_ignore_ascii_case(l))
    })
}

/// The caps-v1 row for a caps key (a host name, or `engine:<name>`), or `None`.
pub fn caps(key: &str) -> Option<Caps> {
    let row = match key {
        "builtin:openai" => Caps {
            vocabulary: "openai",
            models: Models::Any,
            schema_transport: "output-schema",
        },
        "api.z.ai" => Caps {
            vocabulary: "zai",
            models: Models::List(ZAI_MODELS),
            schema_transport: "output-schema",
        },
        "open.bigmodel.cn" => Caps {
            vocabulary: "zai",
            models: Models::List(ZAI_MODELS),
            schema_transport: "output-schema",
        },
        "token-plan-ams.xiaomimimo.com" => Caps {
            vocabulary: "mimo",
            models: Models::List(MIMO_MODELS),
            schema_transport: "prompt-only",
        },
        "token-plan-cn.xiaomimimo.com" => Caps {
            vocabulary: "mimo",
            models: Models::List(MIMO_MODELS),
            schema_transport: "prompt-only",
        },
        "api.xiaomimimo.com" => Caps {
            vocabulary: "mimo",
            models: Models::List(MIMO_MODELS),
            schema_transport: "prompt-only",
        },
        "ark.ap-southeast.bytepluses.com" => Caps {
            vocabulary: "ark",
            models: Models::List(ARK_MODELS),
            schema_transport: "prompt-only",
        },
        "api.kimi.ai" => Caps {
            vocabulary: "kimi",
            models: Models::List(KIMI_MODELS),
            schema_transport: "prompt-only",
        },
        "token-plan.ap-southeast-1.maas.aliyuncs.com" => Caps {
            vocabulary: "alibaba",
            models: Models::List(ALIBABA_MODELS),
            schema_transport: "prompt-only",
        },
        "engine:agy" => Caps {
            vocabulary: "model-tier",
            models: Models::Any,
            schema_transport: "native",
        },
        "engine:muse" => Caps {
            vocabulary: "muse",
            models: Models::List(MUSE_MODELS),
            schema_transport: "native",
        },
        // (0.6.0, wave 29) the claude engine: vocabulary claude (mapping claude-v1) for any model
        // of the engine's table - low medium high xhigh max as is, sent as --effort <v>; the schema TEXT travels natively (--json-schema).
        "engine:claude" => Caps {
            vocabulary: "claude",
            models: Models::Any,
            schema_transport: "native",
        },
        // (C3) the grok engine: vocabulary grok (mapping grok-v1) for any grok model, sent as
        // `--reasoning-effort <v>`. The schema travels in the PROMPT (prompt-only) since 0.2.4:
        // under `--json-schema` every text Grok writes must be schema-shaped, so its usual opening
        // remark ("I'll read the brief first") comes out as a schema-valid placeholder answer, and
        // when that message carries no tool call the turn ends on it - the "answered without
        // reading" failure. Measured live on 2026-11-15 (grok-4.7, CLI 1.0.77, one fixture brief):
        // with `--json-schema` 3 of 5 fresh conversations ended on such a placeholder with 0 tool
        // calls; without it 10 of 10 read the files and closed with a valid JSON answer. `native`
        // stays available as a one-run override (`--schema-transport native`).
        "engine:grok" => Caps {
            vocabulary: "grok",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        // (C3) the kimi engine: kimi -p has no effort flag, but takes the level from the environment
        // variable `KIMI_MODEL_THINKING_EFFORT` (measured on 2.11.0: `low` and `max` answer, a level the
        // model does not take ends the turn with an API error). The levels of a model stand in kimi's own
        // `config.toml` (`support_efforts`); a model without them is sent nothing and runs at its default.
        // No schema flag: the schema travels in the prompt (prompt-only).
        "engine:kimi" => Caps {
            vocabulary: "kimi",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        // (C3) the vibe engine (`mistral-vibe` CLI): thinking level (`low`/`high`, `max` for a model whose catalog entry names it) via
        // `--thinking <v>` on new sessions; schema travels in the prompt (`prompt-only`).
        "engine:vibe" => Caps {
            vocabulary: "vibe",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        // (C3) the mcode engine (`@minimax-ai/code` CLI): `--effort <v>` (`low`/`medium`/`high`/`xhigh`/`max`);
        // schema travels in the prompt (`prompt-only`) because empirical testing on `mcode 0.8.5`
        // showed `--output-schema` uses raw `JSON.parse` without stripping markdown code fences,
        // failing fenced replies with `STRUCTURED_OUTPUT_INVALID` (exit 4).
        "engine:mcode" => Caps {
            vocabulary: "mcode",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        // (C3) the zcode engine (`zcode` CLI): effort travels via `defaultModelSelection.options.reasoningLevel`
        // in the ephemeral `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE` (`low`/`high`/`max`); no schema flag (`prompt-only`).
        "engine:zcode" => Caps {
            vocabulary: "zcode",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        // (C3) the mimo engine (Xiaomi MiMo Code CLI, `mimo run`): vocabulary mimo (mapping
        // mimo-v1: low / medium / high, xhigh sent as high) as `--variant <v>`, each variant defined
        // in the turn's inline config as `reasoningEffort` (measured on mimo 0.1.18: an undefined
        // variant is silently ignored, so the config always defines all three). Any model the
        // engine takes ([`crate::mimo::model_ok`] is checked before launch); no schema flag
        // (`prompt-only`).
        "engine:mimo" => Caps {
            vocabulary: "mimo",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        // (C3) the qwen engine (Alibaba Qwen Code CLI): vocabulary qwen (mapping qwen-v1: low / medium
        // / high / xhigh / max as is), sent as `model.reasoningEffort` in C3's settings layer (the CLI
        // has no flag). The CLI itself brings a level the model does not have to the nearest one it
        // has (measured on 0.31.0: `max` reaches qwen4-max as `xhigh`). Any model the engine takes
        // ([`crate::qwen::model_ok`] is checked before launch); no schema flag (`prompt-only`).
        "engine:qwen" => Caps {
            vocabulary: "qwen",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        // (M7b-b) The http engine (OpenRouter / OpenAI-compatible): the OpenAI effort vocabulary
        // (low/medium/high/xhigh), any model, and prompt-only transport (the schema travels in the
        // pack; JSON mode is requested via `response_format`).
        "engine:http" => Caps {
            vocabulary: "openai",
            models: Models::Any,
            schema_transport: "prompt-only",
        },
        _ => return None,
    };
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    // the exceptions are per model; the neighbours on the same host keep their level
    #[test]
    fn a_model_without_a_level_is_sent_none() {
        assert!(no_effort_reason("api.kimi.ai", "kimi-for-coding-highspeed").is_some());
        assert!(no_effort_reason("api.kimi.ai", "kimi-for-coding").is_none());
        assert!(no_effort_reason("api.kimi.ai", "k3.1-pro-highspeed").is_none());
        for m in ["gemini-4-neon-xhigh", "gemini-3.8-flash-HIGH", "x-low"] {
            assert!(no_effort_reason("engine:agy", m).is_some(), "{m}");
        }
        for m in ["claude-opus-5-5", "gemini-4-carbon", "high", ""] {
            assert!(no_effort_reason("engine:agy", m).is_none(), "{m}");
        }
        assert!(no_effort_reason("engine:qwen", "qwen4-max").is_none());
        assert!(no_effort_reason("engine:muse", "x-high").is_none());
    }
}
