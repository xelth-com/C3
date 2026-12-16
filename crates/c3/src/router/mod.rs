//! Routing policies (M9): router v1 — a strict generalisation of the plugin's R15 smoothed
//! score with an optional global prior from a signed `priors.json` — the RC2 offline
//! simulation, the ledger replay and the `explain` table.
//!
//! One code path, the plugin's numbers by default: router v1 replaces only the *weight
//! source* of the seeded draw ([`crate::panel::routing`]), never the draw itself. With no
//! priors loaded and the default [`RouterParams`], [`score`] returns the same `f64` bits as
//! `panel::routing::routing_score` and [`routing_ext`] writes no `ext` key, so the ledger
//! record is byte-identical to the plugin's. The design decisions are made in `docs/DESIGN.md`
//! §5/§8/§11 and `docs/port/m9-spec.md`; this module executes them, fail-closed and offline.

pub mod arena;
pub mod download;
pub mod params;
pub mod priors;
pub mod replay;
pub mod score;
pub mod sign;
pub mod simulate;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::panel::routing::{routing_score, Rating, RoutingQuery, RoutingScore};

pub use params::RouterParams;
pub use priors::{PriorBasis, PriorHit, Priors, PriorsError};

/// A reviewer lineage `(provider, model, engine)`, the unit a score is computed for.
#[derive(Debug, Clone, Copy)]
pub struct Lineage<'a> {
    pub provider: &'a str,
    pub model: &'a str,
    pub engine: &'a str,
}

/// The prior a position's score used, recorded in `ext.c3.router.prior_use[]`.
#[derive(Debug, Clone, Serialize)]
pub struct PriorUse {
    pub position: i64,
    pub prior_basis: &'static str,
    pub mean: f64,
    pub support: f64,
    pub m: f64,
}

/// A v1 score: the plugin's base record (with `score`/`basis` set to the v1 result) plus the
/// prior it used, if any.
#[derive(Debug, Clone)]
pub struct Scored {
    pub base: RoutingScore,
    pub prior: Option<PriorUse>,
}

/// The verified priors and parameters a draw runs with. Built by [`load_context`]; never
/// fails and never blocks.
#[derive(Debug, Clone, Default)]
pub struct RouterContext {
    pub params: RouterParams,
    pub priors: Option<Priors>,
    pub source: download::PriorsSource,
    /// (0.2.23) The marks seat nobody: every lineage weighs the same and only the plan's remaining
    /// budget tells them apart. C3's own rule ([`load_context`]); `false` (the default) is the
    /// plugin's, whose draw weighs the marks.
    pub neutral: bool,
}

/// (0.2.23) Whether this run's draw weighs the usefulness marks, its own and the collected ones:
/// only in the plugin-compat run (`C3_PLUGIN_COMPAT=1`), whose oracle texts are the plugin's. C3
/// itself draws without them since the operator's decision of 2026-12-16: 86 % of the marks say
/// "useful", so a score built on them follows how often a model was asked, not how good it is, and
/// seating by it feeds itself. The arena's outcomes take their place once it has enough cases.
pub fn weighs_marks() -> bool {
    c3_core::spelling::plugin()
}

/// The v1 score for one lineage (M9 §2): the local basis exactly as R15, generalised with a
/// global prior mean `pi` and strength `m`. With no priors and the default params this is
/// `routing_score` bit for bit.
pub fn score(
    ratings: &[Rating],
    lineage: Lineage,
    purpose: &str,
    topics: &[String],
    now: DateTime<Utc>,
    ctx: &RouterContext,
) -> Scored {
    if ctx.neutral {
        return Scored {
            base: RoutingScore::default(),
            prior: None,
        };
    }
    let mut base = routing_score(&RoutingQuery {
        ratings,
        provider: lineage.provider,
        model: lineage.model,
        engine: lineage.engine,
        purpose,
        topics,
        utc_now: now,
        all_purpose: false,
    });

    let hit = match &ctx.priors {
        // The prior lookup matches topic cells by the fixed vocabulary (M9 §7 D-b); a local free
        // slug outside the vocabulary has no topic cell and falls to the purpose cell. Local
        // rating evidence (routing_score above) still matches the raw slug exactly (as R15 does).
        Some(p) => {
            let prior_topics: Vec<String> = topics
                .iter()
                .filter_map(|t| crate::telemetry::topic_slug(t).map(|s| s.to_string()))
                .collect();
            p.lookup(
                lineage.provider,
                lineage.model,
                lineage.engine,
                purpose,
                &prior_topics,
            )
        }
        None => PriorHit::neutral(),
    };
    let m = ctx.params.prior_strength(hit.support);
    base.score = score::smoothed_score(base.yes, base.partly, base.ratings, hit.mean, m);
    // No local evidence: the basis becomes `prior` when the prior came from a cell.
    if base.basis == "neutral" && hit.basis != PriorBasis::None {
        base.basis = "prior".into();
    }

    let prior = if ctx.priors.is_some() || !ctx.params.is_default() {
        Some(PriorUse {
            position: 0,
            prior_basis: hit.basis.as_str(),
            mean: hit.mean,
            support: hit.support,
            m,
        })
    } else {
        None
    };
    Scored { base, prior }
}

/// C3's additions under one trailing key of `panel.routing`: `ext.c3.router` (M9 §2). Returns
/// `None` — write no `ext` key — when no priors are loaded and the params are the R15
/// defaults, so the record stays byte-identical to the plugin's.
pub fn routing_ext(ctx: &RouterContext, uses: &[PriorUse]) -> Option<serde_json::Value> {
    if ctx.priors.is_none() && ctx.params.is_default() {
        return None;
    }
    let mut router = serde_json::json!({
        "router": "v1",
        "params": ctx.params,
        "prior_use": uses,
    });
    if ctx.priors.is_some() {
        router["priors"] = serde_json::json!({
            "version": ctx.source.version,
            "generated": ctx.source.generated,
            "sha256": ctx.source.sha256,
            "source": ctx.source.source,
            "key_id": ctx.source.key_id,
        });
    }
    Some(serde_json::json!({ "c3": { "router": router } }))
}

/// Build the routing context: C3's neutral one, or, where the marks count ([`weighs_marks`]), the
/// default params plus the verified priors from the cache, or none. Never fetches, never blocks,
/// never fails (M9 §8).
pub fn load_context() -> RouterContext {
    let params = RouterParams::default();
    if !weighs_marks() {
        return RouterContext {
            neutral: true,
            source: download::PriorsSource {
                source: "none",
                ..Default::default()
            },
            ..Default::default()
        };
    }
    match download::load_cached(&download::priors_dir(), Utc::now()) {
        Some((priors, source)) => RouterContext {
            params,
            priors: Some(priors),
            source,
            neutral: false,
        },
        None => RouterContext {
            params,
            priors: None,
            source: download::PriorsSource {
                source: "none",
                ..Default::default()
            },
            neutral: false,
        },
    }
}

/// Refresh the priors cache once (M9 §3) - at the start of a telemetry-on consultation. Ignores
/// every failure and never blocks a consultation; a disabling switch skips the fetch entirely.
pub fn maybe_refresh_priors() {
    let outcome = download::refresh(&download::priors_dir(), Utc::now(), &download::UreqFetcher);
    crate::telemetry::debug_log(&format!("priors refresh: {outcome:?}"));
}

/// A priors refresh on a background thread that the caller joins with a cap at its end.
pub struct BackgroundRefresh {
    done: std::sync::mpsc::Receiver<()>,
}

impl BackgroundRefresh {
    /// Wait at most `cap` for the refresh to finish, then return (one still running is cut by the
    /// process's exit; the cache is written atomically, so nothing is left half-written).
    pub fn join_with_cap(self, cap: std::time::Duration) {
        let _ = self.done.recv_timeout(cap);
    }
}

/// (wave 6) The priors refresh a telemetry-on consultation starts at its beginning - what was left
/// of the in-process flush once the events moved to the detached sender after the commit
/// (`crate::telemetry::sender`). A panic inside the refresh never reaches the run.
pub fn refresh_priors_in_background() -> BackgroundRefresh {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(maybe_refresh_priors));
        let _ = tx.send(());
    });
    BackgroundRefresh { done: rx }
}
