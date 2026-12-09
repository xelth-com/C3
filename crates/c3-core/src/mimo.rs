//! (C3) The pure rules of the `mimo` engine (Xiaomi MiMo Code CLI, `mimo run`): its two auth modes,
//! which model ids it takes, which endpoint host or provider is the Xiaomi MiMo Token Plan (the
//! billing guard), and the refusal texts. The runtime adapter lives in `c3::engines::mimo`; the
//! roster validator, the consult orchestrator and `c3 providers` share these rules.
//!
//! Two auth modes, named like the claude engine's (the roster entry's `auth`):
//!
//! * `login` (the default) - the mimo CLI's own sign-in (`mimo providers login`); C3 never handles a
//!   credential, and the child gets no key variable at all ([`API_KEY_VARS`]). (0.2.17) C3 reads
//!   only each entry's type in the sign-in file, to refuse a remote configuration
//!   ([`sign_in_entry_types`]); never a key or token.
//! * `endpoint` (explicit only) - the roster entry's `endpoint {base_url, env_key}` with
//!   `"auth": "endpoint"`, or, on a direct run, `--base-url` with `--key-env`. The endpoint is never
//!   invented: there is no default region.

/// The mimo engine's auth modes, the default first (the roster's `auth`, the claude convention).
pub const AUTH_MODES: [&str; 2] = ["login", "endpoint"];

/// The variables that hold a Xiaomi MiMo API key: the built-in `xiaomi*` providers' own
/// (`XIAOMI_API_KEY`, in the 0.1.18 binary's provider table) and the conventional `MIMO_API_KEY`. A
/// login-mode child gets none of them (a key could switch the signed-in CLI to per-token billing);
/// the endpoint mode passes only the ONE variable its endpoint names (that choice is the opt-in).
pub const API_KEY_VARS: [&str; 2] = ["XIAOMI_API_KEY", "MIMO_API_KEY"];

/// A MiMo model id: `mimo-v<major>.<minor>` with an optional `-<suffix>` (`mimo-v2.6-pro`,
/// `mimo-v2.6-pro-ultraspeed`, `mimo-v2.5`).
pub const MODEL_RE: &str = r"^mimo-v[0-9]+\.[0-9]+(-[A-Za-z0-9][A-Za-z0-9.-]*)?$";

/// Whether `model` is a model id the mimo engine takes: one of the known MiMo models, or any id of
/// the MiMo shape ([`MODEL_RE`]) - a newer model needs no c3 release.
pub fn model_ok(model: &str) -> bool {
    let m = model.trim();
    crate::effort::MIMO_MODELS.contains(&m) || model_re().is_match(m)
}

fn model_re() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(MODEL_RE).expect("a valid built-in regex"))
}

/// The refusal of a model id [`model_ok`] does not take (the id is shown: it is a model name).
pub fn model_problem(model: &str) -> String {
    if model_ok(model) {
        return String::new();
    }
    format!(
        "'{model}' is not a MiMo model id (mimo-v<major>.<minor>[-<suffix>], e.g. mimo-v2.6-pro; the known ones: {})",
        crate::effort::MIMO_MODELS.join(", ")
    )
}

/// Whether `host` is the Xiaomi MiMo Token Plan (`token-plan-<region>.xiaomimimo.com`): the
/// subscription the mimo engine is meant to spend. Any other host - the pay-as-you-go
/// `api.xiaomimimo.com` included - bills per token.
pub fn plan_host(host: &str) -> bool {
    static PLAN: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    PLAN.get_or_init(|| {
        regex::Regex::new(r"^token-plan-[a-z0-9]+(-[a-z0-9]+)*\.xiaomimimo\.com$")
            .expect("a valid built-in regex")
    })
    .is_match(&host.trim().trim_end_matches('.').to_ascii_lowercase())
}

/// The billing guard: `""` when a mimo run may use the endpoint on `host`, else the refusal. The
/// Token Plan host always passes; another host passes only when the roster entry accepted per-token
/// billing (`ext.c3.api_billing: "accepted"`). A direct run (`--base-url`, no roster entry) has no
/// place to accept it, so it takes the Token Plan only.
pub fn billing_problem(host: &str, api_billing_accepted: bool, from_roster: bool) -> String {
    if plan_host(host) || (from_roster && api_billing_accepted) {
        return String::new();
    }
    if from_roster {
        format!(
            "refusing the mimo engine on `{host}`: it is not the Xiaomi MiMo Token Plan (token-plan-<region>.xiaomimimo.com), and a key there bills per token; set \"ext\": {{\"c3\": {{\"api_billing\": \"accepted\"}}}} in the roster entry to allow it."
        )
    } else {
        format!(
            "refusing the mimo engine on `{host}`: it is not the Xiaomi MiMo Token Plan (token-plan-<region>.xiaomimimo.com), and a key there bills per token; a direct run (--base-url) takes the Token Plan only - name this endpoint in a roster entry with \"ext\": {{\"c3\": {{\"api_billing\": \"accepted\"}}}} to allow it."
        )
    }
}

/// Whether `provider_id` - the mimo CLI's provider of a signed-in (login mode) run - is a Token
/// Plan provider: `xiaomi-token-plan-<region>` (the 0.1.18 binary maps each plan host to such an id).
/// The plain `xiaomi` provider is the pay-as-you-go API (`api.xiaomimimo.com`; measured: a signed-in
/// run there answered 402 "Insufficient account balance").
pub fn plan_provider(provider_id: &str) -> bool {
    static PLAN: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    PLAN.get_or_init(|| {
        regex::Regex::new(r"^xiaomi-token-plan-[a-z0-9]+(-[a-z0-9]+)*$")
            .expect("a valid built-in regex")
    })
    .is_match(&provider_id.trim().to_ascii_lowercase())
}

/// The roster key that names a login entry's provider (`ext.c3.login_provider`).
pub const LOGIN_PROVIDER_KEY: &str = "ext.c3.login_provider";

/// Whether `id` has the shape of a mimo CLI provider id (`xiaomi-token-plan-ams`, `xiaomi`):
/// lowercase letters, digits, `.`, `_` and `-`, at most 64 characters.
pub fn provider_id_ok(id: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(r"^[a-z0-9][a-z0-9._-]{0,63}$").expect("a valid built-in regex")
    })
    .is_match(id)
}

/// Why `id` may not be a login entry's `ext.c3.login_provider` (`""` = it may): the provider-id
/// shape ([`provider_id_ok`]), and a Token Plan provider ([`plan_provider`]) unless the entry
/// accepted per-token billing ([`login_billing_problem`]'s rule).
pub fn login_provider_problem(id: &str, api_billing_accepted: bool) -> String {
    if !provider_id_ok(id) {
        return format!(
            "must be a mimo provider id such as \"xiaomi-token-plan-<region>\" (lowercase letters, digits, '.', '_', '-'; got '{id}')"
        );
    }
    if plan_provider(id) || api_billing_accepted {
        return String::new();
    }
    format!(
        "`{id}` is not a Xiaomi MiMo Token Plan provider (xiaomi-token-plan-<region>) and bills per token; add \"api_billing\": \"accepted\" to ext.c3 to allow it"
    )
}

/// The billing guard of the login mode, [`billing_problem`]'s rule over the signed-in provider: a
/// Token Plan provider always passes; another (the pay-as-you-go `xiaomi`) only when the roster
/// entry accepted per-token billing. A direct run has no place to accept it.
pub fn login_billing_problem(
    provider_id: &str,
    api_billing_accepted: bool,
    from_roster: bool,
) -> String {
    if plan_provider(provider_id) || (from_roster && api_billing_accepted) {
        return String::new();
    }
    let how = if from_roster {
        "set \"ext\": {\"c3\": {\"api_billing\": \"accepted\"}} in the roster entry to allow it"
    } else {
        "a direct run takes the Token Plan only - use a roster entry with \"ext\": {\"c3\": {\"api_billing\": \"accepted\"}} to allow it"
    };
    format!(
        "refusing the mimo engine's sign-in route `{provider_id}`: it is not a Xiaomi MiMo Token Plan provider (xiaomi-token-plan-<region>), and it bills per token from the account balance; {how}."
    )
}

/// (0.2.17) The largest mimo sign-in file C3 reads the entry types of, in bytes. A real store is a
/// few hundred bytes per entry (an OAuth entry holds two tokens); a larger file is refused unread.
pub const SIGN_IN_MAX_BYTES: u64 = 64 * 1024;

/// (0.2.17) The entry types of the mimo sign-in file that hold a credential - the types
/// `mimo providers list` prints for a real sign-in. The 0.1.18 binary's `Auth` schema is a union on
/// `type`: `oauth` (`refresh`, `access`, `expires`), `api` (`key`) and `wellknown` (`key`, `token`:
/// an organisation's server signed in with `mimo providers login <url>`, whose remote configuration
/// mimo fetches and merges in every process - [`SIGN_IN_REMOTE_CONFIG_TYPE`]).
pub const SIGN_IN_CREDENTIAL_TYPES: [&str; 2] = ["api", "oauth"];

/// (0.2.17) The sign-in entry type that names a remote configuration (refused).
pub const SIGN_IN_REMOTE_CONFIG_TYPE: &str = "wellknown";

/// (0.2.17) Which rule of [`sign_in_entry_types`] a sign-in file broke. It never carries any of the
/// file's bytes - not even the parser's message, which can quote them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInFileError {
    /// Larger than [`SIGN_IN_MAX_BYTES`].
    TooLarge,
    /// Not one JSON object (not JSON at all, or an array, a string, ...).
    NotAnObject,
    /// An entry that is no object with a string `type`.
    EntryWithoutType,
}

impl SignInFileError {
    /// The rule, in words (no content).
    pub fn rule(self) -> String {
        match self {
            SignInFileError::TooLarge => {
                format!("it is larger than {} KiB", SIGN_IN_MAX_BYTES / 1024)
            }
            SignInFileError::NotAnObject => "it is not one JSON object".to_string(),
            SignInFileError::EntryWithoutType => {
                "an entry is not an object with a string `type`".to_string()
            }
        }
    }
}

/// One entry's type and nothing else: serde skips every other field without materialising it.
#[derive(serde::Deserialize)]
struct EntryType {
    #[serde(rename = "type")]
    kind: String,
}

/// (0.2.17) The entries of a mimo sign-in file (`auth.json`): `(entry name, type)` per top-level key,
/// sorted by name. Only each key and its `type` string are ever materialised - the other fields (keys,
/// tokens) are skipped by the parser, never copied into a value. `Err` names the rule the bytes broke
/// ([`SignInFileError`]), never their content. An empty object is no entry (no sign-in).
pub fn sign_in_entry_types(bytes: &[u8]) -> Result<Vec<(String, String)>, SignInFileError> {
    if bytes.len() as u64 > SIGN_IN_MAX_BYTES {
        return Err(SignInFileError::TooLarge);
    }
    // first the shape (an object of anything), then each entry's type - both passes skip values
    serde_json::from_slice::<std::collections::BTreeMap<String, serde::de::IgnoredAny>>(bytes)
        .map_err(|_| SignInFileError::NotAnObject)?;
    let entries = serde_json::from_slice::<std::collections::BTreeMap<String, EntryType>>(bytes)
        .map_err(|_| SignInFileError::EntryWithoutType)?;
    Ok(entries
        .into_iter()
        .map(|(name, e)| (name, e.kind))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    // (0.2.17) The sign-in file's entry types, read without any other field: test files built by
    // hand (no real sign-in), each rule's error carrying none of the bytes.
    #[test]
    fn the_sign_in_file_gives_entry_types_and_nothing_else() {
        let api_and_oauth = br#"{"xiaomi-token-plan-ams":{"type":"api","key":"SECRET-A","metadata":{"a":"b"}},"other":{"type":"oauth","refresh":"SECRET-R","access":"SECRET-S","expires":1}}"#;
        assert_eq!(
            sign_in_entry_types(api_and_oauth).unwrap(),
            vec![
                ("other".to_string(), "oauth".to_string()),
                ("xiaomi-token-plan-ams".to_string(), "api".to_string()),
            ]
        );
        let wellknown =
            br#"{"https://mimo.example.org":{"type":"wellknown","key":"K","token":"SECRET-T"}}"#;
        assert_eq!(
            sign_in_entry_types(wellknown).unwrap(),
            vec![(
                "https://mimo.example.org".to_string(),
                SIGN_IN_REMOTE_CONFIG_TYPE.to_string()
            )]
        );
        let unknown = br#"{"x":{"type":"saml","assertion":"SECRET-X"}}"#;
        assert_eq!(
            sign_in_entry_types(unknown).unwrap(),
            vec![("x".to_string(), "saml".to_string())]
        );
        // no sign-in: an empty object, whitespace around it
        assert!(sign_in_entry_types(b" {}\n").unwrap().is_empty());
        // not one object
        for bad in [
            &b""[..],
            b"[]",
            b"\"SECRET\"",
            b"{\"a\":",
            b"{} {}",
            b"\xef\xbb\xbf{}",
            b"null",
        ] {
            assert_eq!(
                sign_in_entry_types(bad),
                Err(SignInFileError::NotAnObject),
                "{bad:?}"
            );
        }
        // an entry without a string type
        for bad in [
            &br#"{"a":"SECRET"}"#[..],
            br#"{"a":{"key":"SECRET"}}"#,
            br#"{"a":{"type":1,"key":"SECRET"}}"#,
            br#"{"a":{"type":null}}"#,
            br#"{"a":{"type":"api","type":"wellknown"}}"#,
            br#"{"a":{"type":"api"},"b":[]}"#,
        ] {
            assert_eq!(
                sign_in_entry_types(bad),
                Err(SignInFileError::EntryWithoutType),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        // over the cap: refused before parsing
        let big = format!(
            "{{\"a\":{{\"type\":\"api\",\"key\":\"{}\"}}}}",
            "x".repeat(SIGN_IN_MAX_BYTES as usize)
        );
        assert_eq!(
            sign_in_entry_types(big.as_bytes()),
            Err(SignInFileError::TooLarge)
        );
        // the rules in words carry no content
        for e in [
            SignInFileError::TooLarge,
            SignInFileError::NotAnObject,
            SignInFileError::EntryWithoutType,
        ] {
            assert!(!e.rule().contains("SECRET"), "{}", e.rule());
        }
        assert_eq!(SIGN_IN_CREDENTIAL_TYPES, ["api", "oauth"]);
    }

    #[test]
    fn models_the_table_and_the_shape() {
        for ok in [
            "mimo-v2.6-pro",
            "mimo-v2.6-flash",
            "mimo-v2.6-pro-ultraspeed",
            "mimo-v2.5",
            "mimo-v3.0",
            "mimo-v10.12-max-preview",
        ] {
            assert!(model_ok(ok), "{ok}");
            assert!(model_problem(ok).is_empty(), "{ok}");
        }
        for bad in [
            "",
            "mimo",
            "mimo-v2",
            "mimo-2.6-pro",
            "MiMo-V2.6-Pro",
            "xiaomi/mimo-v2.6-pro",
            "mimo-v2.6-",
            "mimo-v2.6 pro",
            "gpt-5.1",
        ] {
            assert!(!model_ok(bad), "{bad}");
            assert!(
                model_problem(bad).contains("is not a MiMo model id"),
                "{bad}"
            );
        }
    }

    #[test]
    fn only_a_token_plan_provider_passes_the_login_billing_guard() {
        for plan in [
            "xiaomi-token-plan-ams",
            "xiaomi-token-plan-cn",
            "Xiaomi-Token-Plan-SGP",
        ] {
            assert!(plan_provider(plan), "{plan}");
            assert!(
                login_billing_problem(plan, false, false).is_empty(),
                "{plan}"
            );
        }
        for other in [
            "xiaomi",
            "xiaomi-token-plan",
            "c3-mimo",
            "xiaomi-token-plan-ams/x",
            "",
        ] {
            assert!(!plan_provider(other), "{other}");
            assert!(login_billing_problem(other, false, true).contains("api_billing"));
            assert!(
                login_billing_problem(other, true, true).is_empty(),
                "{other}"
            );
            assert!(login_billing_problem(other, true, false).contains("a direct run"));
        }
        assert_eq!(AUTH_MODES[0], "login");
    }

    #[test]
    fn a_login_provider_is_a_plan_id_or_accepted() {
        assert!(login_provider_problem("xiaomi-token-plan-ams", false).is_empty());
        assert!(login_provider_problem("xiaomi", true).is_empty());
        assert!(login_provider_problem("xiaomi", false)
            .contains("not a Xiaomi MiMo Token Plan provider"));
        for bad in [
            "",
            "Xiaomi",
            "xiaomi token plan",
            "-x",
            "a/b",
            &"x".repeat(65),
        ] {
            assert!(
                login_provider_problem(bad, true).starts_with("must be a mimo provider id"),
                "{bad}"
            );
        }
    }

    #[test]
    fn only_the_token_plan_host_passes_the_billing_guard() {
        for plan in [
            "token-plan-ams.xiaomimimo.com",
            "token-plan-cn.xiaomimimo.com",
            "Token-Plan-SGP.xiaomimimo.com",
            "token-plan-eu-west.xiaomimimo.com",
        ] {
            assert!(plan_host(plan), "{plan}");
            assert!(billing_problem(plan, false, false).is_empty(), "{plan}");
            assert!(billing_problem(plan, false, true).is_empty(), "{plan}");
        }
        for other in [
            "api.xiaomimimo.com",
            "token-plan.xiaomimimo.com",
            "token-plan-ams.xiaomimimo.com.evil.example",
            "token-plan-ams.example.com",
            "",
        ] {
            assert!(!plan_host(other), "{other}");
            let roster = billing_problem(other, false, true);
            assert!(roster.contains("api_billing"), "{roster}");
            assert!(billing_problem(other, true, true).is_empty(), "{other}");
            // a direct run cannot accept per-token billing
            let direct = billing_problem(other, true, false);
            assert!(direct.contains("a direct run (--base-url) takes the Token Plan only"));
        }
    }
}
