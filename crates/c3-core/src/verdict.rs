//! The preflight verdict (`Get-PreflightVerdict`): the availability decision for one
//! identity from local checks (credentials, then the endpoint's recorded health).
//!
//! Split in two so the runtime never runs a credential check for an identity that is
//! already ruled out: [`verdict_pre_credential`] returns the identity-error /
//! unresolved verdict (no credential needed), and [`verdict_with_credential`] takes
//! the credential result and applies the health rules.

use chrono::{DateTime, FixedOffset};

use crate::credential::{CredentialResult, State};
use crate::health::{format_offset_iso, EndpointHealth};
use crate::lineage::ReviewerIdentity;

#[derive(Debug, Clone)]
pub struct PreflightVerdict {
    /// `available` | `unavailable` | `unknown`.
    pub state: String,
    pub preflight: String,
    pub reason: String,
    pub refusal: String,
    pub label: String,
    /// `` | identity | unresolved | credentials | auth | model | quota | quota-unknown-reset |
    /// unknown.
    pub kind: String,
    pub hit: Option<DateTime<FixedOffset>>,
    pub until: Option<DateTime<FixedOffset>>,
    pub credential: Option<CredentialResult>,
    /// (wave 24c) the blocking quota record is a burst 429 (`kind` `quota-unknown-reset` only).
    pub burst: bool,
    /// (wave 29b, E5 - C3 wave 1b) set when the entry is out because its PLAN is out on another
    /// route ([`crate::plan::plan_quota_verdict`]): the plan and the label of that route, for
    /// the availability views.
    pub plan_quota: Option<PlanQuotaRef>,
    /// (wave 8 = plugin wave 30) `low quota: 5-hour window 84 % until 18:32` when the endpoint's
    /// newest window is at 80 % or more (the verdict stays available, the run is not refused).
    pub quota_warning: String,
}

/// The plan a verdict was judged by (`PlanQuota { Plan; Label }`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanQuotaRef {
    pub plan: String,
    /// The provider label of the route the blocking record was recorded on (`another route`
    /// when no roster entry of the plan names that fingerprint).
    pub label: String,
}

impl PreflightVerdict {
    /// An `available` verdict with every other field empty.
    pub fn available() -> Self {
        PreflightVerdict {
            state: "available".into(),
            preflight: String::new(),
            reason: String::new(),
            refusal: String::new(),
            label: String::new(),
            kind: String::new(),
            hit: None,
            until: None,
            credential: None,
            burst: false,
            plan_quota: None,
            quota_warning: String::new(),
        }
    }
}

/// The identity-error / unresolved early returns; `None` means proceed to credentials.
pub fn verdict_pre_credential(id: &ReviewerIdentity) -> Option<PreflightVerdict> {
    if !id.error.is_empty() {
        let mut v = PreflightVerdict::available();
        v.state = "unavailable".into();
        v.kind = "identity".into();
        v.reason = id.error.clone();
        v.preflight = format!("unavailable: {}", id.error);
        v.refusal = id.error.clone();
        v.label = format!("unavailable ({}) - a real run is refused", id.error);
        return Some(v);
    }
    if !id.resolved {
        let reason = format!("reviewer identity unresolved: {}", id.note);
        let mut v = PreflightVerdict::available();
        v.state = "unknown".into();
        v.kind = "unresolved".into();
        v.preflight = format!("unknown: {reason}");
        v.reason = v.preflight.clone();
        v.refusal = format!(
            "provider {}: availability could not be established ({reason}); pass -SkipPreflight to launch anyway, or fix the check",
            id.provider
        );
        v.label = format!("unknown ({reason}) - a real run is refused: {}", v.refusal);
        return Some(v);
    }
    None
}

/// The credential + health branches of `Get-PreflightVerdict`.
pub fn verdict_with_credential(
    id: &ReviewerIdentity,
    health: Option<&EndpointHealth>,
    cred: CredentialResult,
    roster_walk: bool,
) -> PreflightVerdict {
    let p = &id.provider;
    let mut v = PreflightVerdict::available();
    v.preflight = cred.detail.clone();
    v.reason = cred.detail.clone();
    let auth = health.and_then(|h| h.auth.as_ref());
    let quota = health.and_then(|h| h.quota.as_ref());
    let quota_known = health.map(|h| h.quota_known).unwrap_or(false);

    if cred.state == State::Missing {
        v.state = "unavailable".into();
        v.kind = "credentials".into();
        v.refusal = format!(
            "provider {p} is not usable: {}; nothing was started (run {} for the full picture)",
            cred.reason,
            crate::spelling::providers_cmd()
        );
        v.label = format!(
            "unavailable ({}) - a real run is refused: {}",
            cred.reason, v.refusal
        );
    } else if let Some(a) = auth {
        v.state = "unavailable".into();
        v.kind = "auth".into();
        v.hit = Some(a.hit);
        v.reason = format!("auth failed {}: {}", a.when, a.message);
        v.preflight = format!("unavailable: {}", v.reason);
        v.refusal = format!(
            "provider {p} is not usable: the last run on this endpoint was rejected as unauthenticated at {} ({}); if you rotated the credential, pass -SkipPreflight once",
            a.when, a.message
        );
        v.label = format!(
            "unavailable ({}) - a real run is refused: {}",
            v.reason, v.refusal
        );
    } else if let Some(q) = quota.filter(|_| quota_known) {
        v.state = "unavailable".into();
        v.kind = "quota".into();
        v.hit = Some(q.hit);
        v.until = q.retry_after;
        v.reason = format!("usage limit until {}", q.retry_after_iso);
        v.preflight = format!("unavailable: {}", v.reason);
        v.refusal = format!(
            "provider {p} is not usable: its usage limit (hit at {}: {}) lasts until {}; nothing was started (pass -SkipPreflight to launch anyway)",
            q.when, q.message, q.retry_after_iso
        );
        if q.failure_kind == "window" {
            // (wave 8 = plugin wave 30) a quota window observed at 98 % or more, its reset ahead
            v.reason = format!("{}, resets {}", q.message, q.retry_after_iso);
            v.preflight = format!("unavailable: {}", v.reason);
            v.refusal = format!(
                "provider {p} is not usable: its {} (observed at {}) until the window resets at {}; nothing was started (pass -SkipPreflight to launch anyway)",
                q.message, q.when, q.retry_after_iso
            );
        }
        v.label = format!(
            "unavailable ({}) - a real run is refused: {}",
            v.reason, v.refusal
        );
    } else if let Some(q) = quota.filter(|q| q.kind == "balance") {
        // a spent balance is no window: a payment ends it, or the plan's next period
        let until_iso = format_offset_iso(q.until);
        v.state = "unavailable".into();
        v.kind = "quota-unknown-reset".into();
        v.hit = Some(q.hit);
        v.until = Some(q.until);
        v.reason = format!(
            "balance spent or plan refused {}, reset unknown; retry after {until_iso}",
            q.hit_iso
        );
        v.preflight = format!("unavailable: {}", v.reason);
        let tail = if roster_walk {
            ""
        } else {
            " (pass -SkipPreflight to launch anyway)"
        };
        v.refusal = format!(
            "provider {p} is not usable: its vendor refused it over the balance or the plan at {} ({}) and named no reset time - out until {until_iso} or until a reply succeeds; nothing was started{tail}",
            q.hit_iso, q.message
        );
        v.label = format!(
            "unavailable ({}) - a real run is refused: {}",
            v.reason, v.refusal
        );
    } else if let Some(q) = quota {
        let until_iso = format_offset_iso(q.until);
        // A reset-less burst 429 (`kind == "burst"`) is out for 10 minutes and names the 429
        // in the parenthetical; a usage-limit-without-reset is out for 60 (wave 24c).
        let is_burst = q.kind == "burst";
        let limit_word = if is_burst { "burst" } else { "usage" };
        let burst_clause = if is_burst {
            " - a 429 that names no usage limit or quota"
        } else {
            ""
        };
        let out_min = (q.until - q.hit).num_minutes();
        v.state = "unavailable".into();
        v.kind = "quota-unknown-reset".into();
        v.burst = is_burst;
        v.hit = Some(q.hit);
        v.until = Some(q.until);
        v.reason = format!(
            "{} hit {}, reset unknown; retry after {until_iso}",
            if is_burst {
                "burst limit (429)"
            } else {
                "usage limit"
            },
            q.hit_iso
        );
        v.preflight = format!("unavailable: {}", v.reason);
        let tail = if roster_walk {
            ""
        } else {
            " (pass -SkipPreflight to launch anyway)"
        };
        v.refusal = format!(
            "provider {p} is not usable: it hit a {limit_word} limit at {} ({}{burst_clause}) and named no reset time - out for {out_min} minutes, until {until_iso}; nothing was started{tail}",
            q.hit_iso, q.message
        );
        v.label = format!(
            "unavailable ({}) - a real run is refused: {}",
            v.reason, v.refusal
        );
    } else if let Some(m) = health
        .map(|h| h.models_unsupported.as_slice())
        .unwrap_or(&[])
        .iter()
        .find(|r| !id.model.is_empty() && r.model == id.model)
    {
        // (C3 model-health) this provider is reachable, but the account/login does not offer THIS
        // model (a 400 invalid_request / not_found naming the model). Only the entry is out; the
        // provider's other models stay available. Same retention as the per-provider mark; a later
        // usable reply from the model clears it.
        v.state = "unavailable".into();
        v.kind = "model".into();
        v.hit = Some(m.hit);
        v.reason = format!("model not supported on this login: {}", m.message);
        v.preflight = format!("unavailable: {}", v.reason);
        v.refusal = format!(
            "provider {p} does not offer the model {} on this login: {}; nothing was started - this model is skipped while the provider's other models stay available (pass -SkipPreflight to launch anyway)",
            id.model, m.message
        );
        v.label = format!(
            "unavailable ({}) - a real run is refused: {}",
            v.reason, v.refusal
        );
    } else if cred.state == State::Unknown {
        v.state = "unknown".into();
        v.kind = "unknown".into();
        v.refusal = format!(
            "provider {p}: availability could not be established ({}); pass -SkipPreflight to launch anyway, or fix the check",
            cred.reason
        );
        v.label = format!(
            "unknown ({}) - a real run is refused: {}",
            cred.reason, v.refusal
        );
    } else {
        v.label = format!("available ({})", cred.detail);
        // (wave 8 = plugin wave 30) a window at 80 % or more: said in the verdict, not refused
        if let Some(low) = health
            .map(|h| h.window_low.clone())
            .filter(|l| !l.is_empty())
        {
            v.label = format!("available ({}; {low})", cred.detail);
            v.quota_warning = low;
        }
    }
    v.credential = Some(cred);
    v
}
