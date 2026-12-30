//! The panel's seeded routing draw (wave 26, D2-D5): a port of `Get-RoutingScore` (with the
//! per-topic credit the scoreboard's leaner port drops), `Get-PanelSeed`, `ConvertTo-Uniform53`,
//! `Get-SlotUniforms` and `Invoke-PanelDraw` from `codex-consult-common.ps1`.
//!
//! The scoreboard owns its own leaner `routing_score` (purpose only, no topic pooling); this
//! module is the panel's, kept separate because `scoreboard/` is out of this milestone's scope
//! and the panel needs the full `{score, basis, ratings, all}` record plus topic credit.

use chrono::{DateTime, Duration, FixedOffset, Utc};
use sha2::{Digest, Sha256};

pub const ROUTING_WINDOW_DAYS: i64 = 90;
pub const ROUTING_MIN_RATINGS: f64 = 3.0;
pub const ROUTING_PRIOR: f64 = 0.5;
/// `0.25 + 1.75 * 0.5`.
pub const ROUTING_NEUTRAL: f64 = 0.25 + 1.75 * 0.5;
pub const ROUTING_EXPLORE: f64 = 0.2;

/// One normalised mark, ready to score (with the topics the panel's topic pooling needs).
#[derive(Debug, Clone)]
pub struct Rating {
    pub provider: String,
    pub model: String,
    pub engine: String,
    pub purpose: String,
    pub topics: Vec<String>,
    pub consult_when: Option<DateTime<FixedOffset>>,
    pub useful: String,
}

/// `Read-AllTaskRatings` (wave 26b, D2/D6): every rating of every task under `collab_root`,
/// normalised into scorable [`Rating`] records (with the topics the panel's pooling needs, which
/// the scoreboard's leaner reader drops). A `findings.json` that does not parse is left out; a
/// rating without a provider or with an unknown `useful` is left out. A rating missing an identity
/// field (`consult_when`/`engine`/`topics`/`purpose`/`provider`/`model`) is joined to its ledger
/// entry by `consult_id`. The latest rating (by `when`) of a consultation wins.
pub fn read_all_task_ratings(collab_root: &std::path::Path) -> Vec<Rating> {
    use serde_json::Value;
    let pv_str = |v: Option<&Value>, k: &str| -> String {
        match v.and_then(|x| x.get(k)) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    };
    let has_key = |v: Option<&Value>, k: &str| -> bool {
        v.and_then(|x| x.get(k))
            .map(|x| !x.is_null())
            .unwrap_or(false)
    };
    let parse_when = |v: Option<&Value>| -> Option<DateTime<FixedOffset>> {
        v.and_then(|x| x.as_str())
            .and_then(|s| DateTime::parse_from_rfc3339(s.trim()).ok())
    };
    let eng_re = regex::Regex::new(r"\s\[([a-z]+)\]$").unwrap();

    let mut out: Vec<Rating> = Vec::new();
    // key -> (index into out, its rated_when) for the "latest mark wins" dedup.
    let mut by_key: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut rated_of: std::collections::HashMap<usize, Option<DateTime<FixedOffset>>> =
        std::collections::HashMap::new();
    let mut by_id: Option<std::collections::HashMap<String, Value>> = None;

    let mut dirs: Vec<std::path::PathBuf> = match std::fs::read_dir(collab_root) {
        Ok(rd) => rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.path())
            .collect(),
        Err(_) => return out,
    };
    dirs.sort();

    for d in &dirs {
        let name = d
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let fpath = d.join("findings.json");
        let store: Value = match std::fs::read(&fpath) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(v) => v,
                Err(_) => continue,
            },
            Err(_) => continue,
        };
        let ratings = match store.get("ratings").and_then(|v| v.as_array()) {
            Some(a) => a.clone(),
            None => continue,
        };
        for rt in &ratings {
            if rt.is_null() {
                continue;
            }
            let rt_ref = Some(rt);
            let useful = pv_str(rt_ref, "useful");
            if !["yes", "partly", "no"].contains(&useful.as_str()) {
                continue;
            }
            let cid = pv_str(rt_ref, "consult_id");
            let need_join = !cid.is_empty()
                && (!has_key(rt_ref, "consult_when")
                    || !has_key(rt_ref, "engine")
                    || !has_key(rt_ref, "topics")
                    || !has_key(rt_ref, "purpose")
                    || pv_str(rt_ref, "provider").is_empty()
                    || pv_str(rt_ref, "model").is_empty());
            let mut entry: Option<Value> = None;
            if need_join {
                if by_id.is_none() {
                    let mut map = std::collections::HashMap::new();
                    for c in crate::providers::read_all_task_consults(collab_root) {
                        let ci = pv_str(Some(&c), "consult_id");
                        if !ci.is_empty() {
                            map.entry(ci.to_lowercase()).or_insert(c);
                        }
                    }
                    by_id = Some(map);
                }
                entry = by_id
                    .as_ref()
                    .and_then(|m| m.get(&cid.to_lowercase()))
                    .cloned();
            }
            let rev = entry.as_ref().and_then(|e| e.get("reviewer").cloned());
            let rev_ref = rev.as_ref();

            let mut provider = pv_str(rt_ref, "provider");
            if provider.is_empty() {
                provider = pv_str(rev_ref, "provider");
            }
            if provider.is_empty() {
                continue;
            }
            let mut model = pv_str(rt_ref, "model");
            if model.is_empty() {
                model = pv_str(rev_ref, "model");
            }
            let mut engine = pv_str(rt_ref, "engine");
            if engine.is_empty() {
                engine = pv_str(rev_ref, "engine");
            }
            if engine.is_empty() {
                let lineage = pv_str(rt_ref, "lineage");
                if let Some(caps) = eng_re.captures(&lineage) {
                    engine = caps[1].to_string();
                }
            }
            if engine.is_empty() {
                engine = "codex".to_string();
            }
            let mut purpose = pv_str(rt_ref, "purpose");
            if !has_key(rt_ref, "purpose") {
                if let Some(e) = entry.as_ref() {
                    purpose = pv_str(Some(e), "purpose");
                }
            }
            let topics_raw: Vec<String> = if has_key(rt_ref, "topics") {
                rt.get("topics")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default()
            } else if let Some(e) = entry.as_ref() {
                e.get("topics")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let (topics, _) = c3_core::roster::convert_to_slug_list(&topics_raw, "topic");
            let mut consult_when = parse_when(rt.get("consult_when"));
            if consult_when.is_none() {
                if let Some(e) = entry.as_ref() {
                    consult_when = parse_when(e.get("when"));
                }
            }
            let rated_when = parse_when(rt.get("when"));
            if consult_when.is_none() {
                consult_when = rated_when;
            }
            let n = pv_str(rt_ref, "n");
            let key = if !cid.is_empty() {
                cid.to_lowercase()
            } else {
                format!("{name}#n{n}")
            };
            let rec = Rating {
                provider,
                model,
                engine,
                purpose,
                topics,
                consult_when,
                useful,
            };
            if let Some(&idx) = by_key.get(&key) {
                let newer = match (rated_when, rated_of.get(&idx).copied().flatten()) {
                    (Some(new_w), Some(old_w)) => new_w >= old_w,
                    (Some(_), None) => true,
                    _ => false,
                };
                if newer {
                    out[idx] = rec;
                    rated_of.insert(idx, rated_when);
                }
                continue;
            }
            by_key.insert(key, out.len());
            rated_of.insert(out.len(), rated_when);
            out.push(rec);
        }
    }
    out
}

/// `Get-RoutingScore`'s result: the score and the basis behind it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RoutingScore {
    pub score: f64,
    /// `purpose+topics` | `purpose` | `all-purpose` | `neutral`.
    pub basis: String,
    /// The (possibly fractional) count behind the basis.
    pub ratings: f64,
    /// The reviewer's rating count of every purpose in the window (the D5 evidence, `>= 3`).
    pub all: i64,
    pub yes: f64,
    pub partly: f64,
    pub no: f64,
}

impl Default for RoutingScore {
    fn default() -> Self {
        RoutingScore {
            score: ROUTING_NEUTRAL,
            basis: "neutral".into(),
            ratings: 0.0,
            all: 0,
            yes: 0.0,
            partly: 0.0,
            no: 0.0,
        }
    }
}

/// `Get-RoutingRate`: `w = (yes + 0.5·partly + 2p) / (n + 4p)` (p = 0.5) scaled into `[0.25, 2]`.
pub fn routing_rate(yes: f64, partly: f64, count: f64) -> f64 {
    let p = ROUTING_PRIOR;
    let w = (yes + 0.5 * partly + 2.0 * p) / (count + 4.0 * p);
    0.25 + 1.75 * w
}

#[derive(Default)]
struct Counts {
    yes: f64,
    partly: f64,
    no: f64,
    n: f64,
}

fn count(list: &[&Rating]) -> Counts {
    let mut c = Counts::default();
    for x in list {
        match x.useful.as_str() {
            "yes" => c.yes += 1.0,
            "partly" => c.partly += 1.0,
            "no" => c.no += 1.0,
            _ => {}
        }
        c.n += 1.0;
    }
    c
}

/// `Get-RoutingScore` (full): hierarchy `(lineage, purpose, topics)` when the pooled topic
/// evidence reaches 3, else `(lineage, purpose)` with `>= 3`, else all-purpose `>= 3`, else
/// neutral. Provider and model compare case-sensitively; the engine case-insensitively.
/// Inputs to [`routing_score`]: the `ratings` to score, the provider/model/engine lineage, the
/// consult `purpose` and `topics`, the clock and the `-PanelAll` flag. Borrowed so callers pass
/// without cloning.
pub struct RoutingQuery<'a> {
    pub ratings: &'a [Rating],
    pub provider: &'a str,
    pub model: &'a str,
    pub engine: &'a str,
    pub purpose: &'a str,
    pub topics: &'a [String],
    pub utc_now: DateTime<Utc>,
    pub all_purpose: bool,
}

pub fn routing_score(query: &RoutingQuery) -> RoutingScore {
    let &RoutingQuery {
        ratings,
        provider,
        model,
        engine,
        purpose,
        topics,
        utc_now,
        all_purpose,
    } = query;
    let engine = if engine.is_empty() { "codex" } else { engine };
    let from = utc_now - Duration::days(ROUTING_WINDOW_DAYS);
    let mine: Vec<&Rating> = ratings
        .iter()
        .filter(|r| {
            r.provider == provider
                && r.model == model
                && r.engine.eq_ignore_ascii_case(engine)
                && r.consult_when
                    .map(|w| w.with_timezone(&Utc) >= from)
                    .unwrap_or(false)
        })
        .collect();

    let all = count(&mine);
    let mut res = RoutingScore {
        all: all.n as i64,
        ..Default::default()
    };

    let on_purpose: Vec<&Rating> = if all_purpose {
        Vec::new()
    } else {
        mine.iter()
            .filter(|r| r.purpose == purpose)
            .copied()
            .collect()
    };

    let want: Vec<&String> = topics.iter().filter(|t| !t.is_empty()).collect();
    if !want.is_empty() {
        let mut c = Counts::default();
        for x in &on_purpose {
            let t = x.topics.len();
            if t == 0 {
                continue;
            }
            for topic in &want {
                if x.topics.iter().any(|xt| xt == *topic) {
                    let share = 1.0 / t as f64;
                    match x.useful.as_str() {
                        "yes" => c.yes += share,
                        "partly" => c.partly += share,
                        "no" => c.no += share,
                        _ => {}
                    }
                    c.n += share;
                }
            }
        }
        if c.n >= ROUTING_MIN_RATINGS - 1e-9 {
            res.score = routing_rate(c.yes, c.partly, c.n);
            res.basis = "purpose+topics".into();
            res.ratings = c.n;
            res.yes = c.yes;
            res.partly = c.partly;
            res.no = c.no;
            return res;
        }
    }

    let p = count(&on_purpose);
    if p.n >= ROUTING_MIN_RATINGS {
        res.score = routing_rate(p.yes, p.partly, p.n);
        res.basis = "purpose".into();
        res.ratings = p.n;
        res.yes = p.yes;
        res.partly = p.partly;
        res.no = p.no;
        return res;
    }
    if all.n >= ROUTING_MIN_RATINGS {
        res.score = routing_rate(all.yes, all.partly, all.n);
        res.basis = "all-purpose".into();
        res.ratings = all.n;
        res.yes = all.yes;
        res.partly = all.partly;
        res.no = all.no;
    }
    res
}

/// `ConvertTo-LengthPrefixed`: `<utf8-byte-count>:<value>`.
pub fn length_prefixed(value: &str) -> String {
    format!("{}:{}", value.len(), value)
}

/// `Get-PanelSeed`: SHA-256 over `<task>|<purpose>|<brief sha>|<lineages>|<nonce>`, every field
/// length-prefixed and `<lineages>` the eligible lineages sorted ordinally, each length-prefixed,
/// joined by `,` (itself then length-prefixed). Returns `(seed_bytes, hex, text)`.
pub fn panel_seed(
    task: &str,
    purpose: &str,
    brief_sha: &str,
    lineages: &[String],
    nonce: &str,
) -> (Vec<u8>, String, String) {
    let mut sorted: Vec<String> = lineages.to_vec();
    // .NET ordinal comparison is by UTF-16 code units (`reference-draw.py`: `encode('utf-16-be')`);
    // identical to byte order for the ASCII lineages here, but match it exactly.
    sorted.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let joined = sorted
        .iter()
        .map(|s| length_prefixed(s))
        .collect::<Vec<_>>()
        .join(",");
    let text = [
        length_prefixed(task),
        length_prefixed(purpose),
        length_prefixed(brief_sha),
        length_prefixed(&joined),
        length_prefixed(nonce),
    ]
    .join("|");
    let bytes = Sha256::digest(text.as_bytes()).to_vec();
    let hex = hex_lower(&bytes);
    (bytes, hex, text)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// `ConvertTo-Uniform53`: the top 53 bits (big-endian) of 8 bytes at `offset`, / 2^53.
pub fn uniform53(hash: &[u8], offset: usize) -> f64 {
    let mut v: i64 = 0;
    for i in 0..6 {
        v = v * 256 + hash[offset + i] as i64;
    }
    v = v * 32 + ((hash[offset + 6] as i64) >> 3);
    v as f64 / 9007199254740992.0
}

/// The two uniforms of draw slot `slot` (1-based): SHA-256(seed || slot as 4 BE bytes); bytes
/// 0..7 pick, bytes 8..15 decide exploration.
pub fn slot_uniforms(seed: &[u8], slot: i32) -> (f64, f64) {
    let mut buf = Vec::with_capacity(seed.len() + 4);
    buf.extend_from_slice(seed);
    buf.push(((slot >> 24) & 255) as u8);
    buf.push(((slot >> 16) & 255) as u8);
    buf.push(((slot >> 8) & 255) as u8);
    buf.push((slot & 255) as u8);
    let h = Sha256::digest(&buf);
    (uniform53(&h, 0), uniform53(&h, 8))
}

/// A draw candidate (roster order).
#[derive(Debug, Clone)]
pub struct Candidate {
    pub position: i64,
    pub lab: String,
    pub weight: f64,
    pub pinned: bool,
}

/// A seated slot.
#[derive(Debug, Clone)]
pub struct Seat {
    pub slot: i32,
    pub position: i64,
    pub rule: String,
}

/// `Invoke-PanelDraw`: the seats of a routed panel. Pinned candidates take the first seats
/// (roster order); then the lab reserve draws from un-seated labs weighing `>= neutral`; else
/// the rank draw over every remaining candidate. Exploration (uniform pick) when the second
/// uniform is `< explore`.
pub fn invoke_panel_draw(
    candidates: &[Candidate],
    k: usize,
    seed: &[u8],
    neutral: f64,
    explore: f64,
) -> Vec<Seat> {
    let mut seats: Vec<Seat> = Vec::new();
    let mut left: Vec<Candidate> = Vec::new();
    for c in candidates {
        if c.pinned {
            seats.push(Seat {
                slot: seats.len() as i32 + 1,
                position: c.position,
                rule: "required".into(),
            });
        } else {
            left.push(c.clone());
        }
    }
    // Distinct labs weighing >= neutral (over ALL candidates), and the labs the pins seated.
    let good_labs: Vec<String> = {
        let mut seen: Vec<String> = Vec::new();
        for c in candidates {
            if c.weight >= neutral && !seen.contains(&c.lab) {
                seen.push(c.lab.clone());
            }
        }
        seen
    };
    let pinned_labs: Vec<String> = {
        let mut seen: Vec<String> = Vec::new();
        for c in candidates.iter().filter(|c| c.pinned) {
            if !seen.contains(&c.lab) {
                seen.push(c.lab.clone());
            }
        }
        seen
    };
    let reserve = std::cmp::min(
        k.saturating_sub(seats.len()),
        good_labs
            .iter()
            .filter(|l| !pinned_labs.contains(l))
            .count(),
    );
    let mut reserve_taken = 0usize;

    while seats.len() < k && !left.is_empty() {
        let slot = seats.len() as i32 + 1;
        let seated_labs: Vec<String> = {
            let mut seen: Vec<String> = Vec::new();
            for s in &seats {
                let lab = candidates
                    .iter()
                    .find(|c| c.position == s.position)
                    .map(|c| c.lab.clone())
                    .unwrap_or_default();
                if !seen.contains(&lab) {
                    seen.push(lab);
                }
            }
            seen
        };
        let mut kind = "rank";
        // Indices into `left`.
        let mut pool: Vec<usize> = Vec::new();
        if reserve_taken < reserve {
            pool = left
                .iter()
                .enumerate()
                .filter(|(_, c)| !seated_labs.contains(&c.lab) && c.weight >= neutral)
                .map(|(i, _)| i)
                .collect();
            if !pool.is_empty() {
                kind = "lab";
            }
        }
        if pool.is_empty() {
            pool = (0..left.len()).collect();
            kind = "rank";
        }
        let (pick, expl) = slot_uniforms(seed, slot);
        let winner_idx: usize; // index into `left`
        let rule: String;
        if expl < explore {
            let mut idx = (pick * pool.len() as f64).floor() as usize;
            if idx >= pool.len() {
                idx = pool.len() - 1;
            }
            winner_idx = pool[idx];
            rule = format!("{kind}-explore");
        } else {
            let total: f64 = pool.iter().map(|&i| left[i].weight).sum();
            let target = pick * total;
            let mut acc = 0.0;
            let mut chosen: Option<usize> = None;
            for &i in &pool {
                acc += left[i].weight;
                if target < acc {
                    chosen = Some(i);
                    break;
                }
            }
            winner_idx = chosen.unwrap_or(*pool.last().unwrap());
            rule = format!("{kind}-draw");
        }
        if kind == "lab" {
            reserve_taken += 1;
        }
        let winner = left.remove(winner_idx);
        seats.push(Seat {
            slot,
            position: winner.position,
            rule,
        });
    }
    seats
}

/// (C3 panel re-seat, TECH_DEBT "router picks a model the account cannot use" (c)) The reserve
/// order: the eligible candidates NOT among `seats`, drawn in the SAME seeded draw as the panel -
/// the slots continue from `seats.len() + 1`, so a member that loses its seat to a before-start
/// preflight failure is replaced by the candidate the draw would have reached next. The lab
/// reserve is spent on the panel's own seats; the continuation is a plain rank draw (with the same
/// exploration rule), which keeps it deterministic and order-independent of which seat failed.
pub fn invoke_panel_draw_reserve(
    candidates: &[Candidate],
    seats: &[Seat],
    seed: &[u8],
    explore: f64,
) -> Vec<Seat> {
    let seated: Vec<i64> = seats.iter().map(|s| s.position).collect();
    let mut left: Vec<Candidate> = candidates
        .iter()
        .filter(|c| !seated.contains(&c.position))
        .cloned()
        .collect();
    let mut reserve: Vec<Seat> = Vec::new();
    while !left.is_empty() {
        let slot = (seats.len() + reserve.len()) as i32 + 1;
        let (pick, expl) = slot_uniforms(seed, slot);
        let (winner_idx, rule) = if expl < explore {
            let mut idx = (pick * left.len() as f64).floor() as usize;
            if idx >= left.len() {
                idx = left.len() - 1;
            }
            (idx, "reserve-explore".to_string())
        } else {
            let total: f64 = left.iter().map(|c| c.weight).sum();
            let target = pick * total;
            let mut acc = 0.0;
            let mut chosen: Option<usize> = None;
            for (i, c) in left.iter().enumerate() {
                acc += c.weight;
                if target < acc {
                    chosen = Some(i);
                    break;
                }
            }
            (chosen.unwrap_or(left.len() - 1), "reserve-draw".to_string())
        };
        let winner = left.remove(winner_idx);
        reserve.push(Seat {
            slot,
            position: winner.position,
            rule,
        });
    }
    reserve
}

// ------------------------------------------------------------- one seat per lab (0.2.5, wave C1)

/// The seats of a one-seat-per-lab draw ([`invoke_lab_draw`] / [`roster_lab_seats`]) and the
/// candidates the rule kept out: `(position, the seated position of its lab)`, candidate order.
#[derive(Debug, Clone, Default)]
pub struct LabDraw {
    pub seats: Vec<Seat>,
    pub lab_seated: Vec<(i64, i64)>,
}

/// (0.2.23) Who sits for a lab once the lab holds a seat in a one-seat-per-lab draw: [`LabModel::Best`]
/// the lab's best-weighted candidate (the rule up to 0.2.22 - old records replay under it), or
/// [`LabModel::Draw`] one candidate drawn among the lab's eligible ones by [`lab_chances`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabModel {
    Best,
    Draw,
}

/// The least chance an eligible entry of a lab keeps in [`lab_chances`] before the chances are
/// normalised - an entry with a poor record is still drawn now and then, so it can earn a better one.
pub const LAB_MODEL_FLOOR: f64 = 0.05;

/// (0.2.23) The chance of each entry of ONE lab to sit for the lab, from the weights (same order):
/// a share growing with the cube of the weight (`w^3 / sum(w^3)`), raised to at least
/// [`LAB_MODEL_FLOOR`], then normalised to a sum of 1. When no weight is above 0 and finite the
/// chances are equal; one entry has 1.0. Used by the draw and by `c3 router explain`.
pub fn lab_chances(weights: &[f64]) -> Vec<f64> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    let cubes: Vec<f64> = weights
        .iter()
        .map(|&w| {
            if w.is_finite() && w > 0.0 {
                w * w * w
            } else {
                0.0
            }
        })
        .collect();
    let total: f64 = cubes.iter().sum();
    if !(total.is_finite() && total > 0.0) {
        return vec![1.0 / n as f64; n];
    }
    let floored: Vec<f64> = cubes
        .iter()
        .map(|c| (c / total).max(LAB_MODEL_FLOOR))
        .collect();
    let sum: f64 = floored.iter().sum();
    floored.iter().map(|c| c / sum).collect()
}

/// The candidates of `lab` among `pool` (indices into `cands`, candidate order) with their chances
/// ([`lab_chances`] over their weights).
fn lab_chance_list(cands: &[Candidate], pool: &[usize], lab: &str) -> Vec<(usize, f64)> {
    let of_lab: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| cands[i].lab == lab)
        .collect();
    let weights: Vec<f64> = of_lab.iter().map(|&i| cands[i].weight).collect();
    of_lab.into_iter().zip(lab_chances(&weights)).collect()
}

/// (0.2.23) The entry that sits for `lab` among its candidates in `pool` (indices into `cands`): one
/// seeded draw by [`lab_chances`], `uniform53(SHA-256(seed || "lab-model" || tag || 0x00 || lab), 0)` -
/// the same uniform for the same seed, tag (`tier` | `open`) and lab, whatever the slot. `fallback`
/// when the lab has no candidate in the pool.
fn lab_member(
    cands: &[Candidate],
    pool: &[usize],
    lab: &str,
    seed: &[u8],
    tag: &[u8],
    fallback: usize,
) -> usize {
    let list = lab_chance_list(cands, pool, lab);
    match list.len() {
        0 => return fallback,
        1 => return list[0].0,
        _ => {}
    }
    let mut hasher = Sha256::new();
    hasher.update(seed);
    hasher.update(b"lab-model");
    hasher.update(tag);
    hasher.update([0u8]);
    hasher.update(lab.as_bytes());
    let target = uniform53(&hasher.finalize(), 0);
    let mut acc = 0.0;
    for &(i, chance) in &list {
        acc += chance;
        if target < acc {
            return i;
        }
    }
    list[list.len() - 1].0
}

/// The best candidate of each lab among `pool` (indices into `cands`): the highest weight, the
/// first in candidate order on a tie. Returned in candidate order.
fn best_per_lab(cands: &[Candidate], pool: &[usize]) -> Vec<usize> {
    let mut best: Vec<usize> = Vec::new();
    for &i in pool {
        match best.iter().position(|&b| cands[b].lab == cands[i].lab) {
            Some(j) if cands[i].weight > cands[best[j]].weight => best[j] = i,
            Some(_) => {}
            None => best.push(i),
        }
    }
    best.sort_unstable();
    best
}

/// The first candidate of each lab among `pool` (indices into `cands`, candidate order).
fn first_per_lab(cands: &[Candidate], pool: &[usize]) -> Vec<usize> {
    let mut first: Vec<usize> = Vec::new();
    for &i in pool {
        if !first.iter().any(|&f| cands[f].lab == cands[i].lab) {
            first.push(i);
        }
    }
    first
}

/// One slot's pick among `pool` (indices into `cands`): the weighted draw, or the uniform pick when
/// the slot's second uniform is `< explore` - the arithmetic of [`invoke_panel_draw`]. Returns the
/// chosen index into `cands` and whether it was an exploration.
fn pick_slot(
    cands: &[Candidate],
    pool: &[usize],
    seed: &[u8],
    slot: i32,
    explore: f64,
) -> (usize, bool) {
    let (pick, expl) = slot_uniforms(seed, slot);
    if expl < explore {
        let idx = ((pick * pool.len() as f64).floor() as usize).min(pool.len() - 1);
        return (pool[idx], true);
    }
    let total: f64 = pool.iter().map(|&i| cands[i].weight).sum();
    let target = pick * total;
    let mut acc = 0.0;
    for &i in pool {
        acc += cands[i].weight;
        if target < acc {
            return (i, false);
        }
    }
    (*pool.last().unwrap(), false)
}

/// The kept-out list of a lab draw: every unpinned, unseated candidate whose lab holds a seat in
/// `seats`, with the first seated position of that lab.
fn lab_kept_out(cands: &[Candidate], seats: &[Seat]) -> Vec<(i64, i64)> {
    let mut seat_of_lab: Vec<(&str, i64)> = Vec::new();
    for s in seats {
        if let Some(c) = cands.iter().find(|c| c.position == s.position) {
            if !seat_of_lab.iter().any(|(l, _)| *l == c.lab) {
                seat_of_lab.push((c.lab.as_str(), c.position));
            }
        }
    }
    cands
        .iter()
        .filter(|c| !c.pinned && !seats.iter().any(|s| s.position == c.position))
        .filter_map(|c| {
            seat_of_lab
                .iter()
                .find(|(l, _)| *l == c.lab)
                .map(|(_, p)| (c.position, *p))
        })
        .collect()
}

/// The pinned candidates' seats (rule `required`, candidate order) - every pin is seated, two of
/// one lab included (an explicit ask).
fn pinned_seats(cands: &[Candidate]) -> Vec<Seat> {
    let mut seats: Vec<Seat> = Vec::new();
    for c in cands.iter().filter(|c| c.pinned) {
        seats.push(Seat {
            slot: seats.len() as i32 + 1,
            position: c.position,
            rule: "required".into(),
        });
    }
    seats
}

/// Whether the upper-tier seat is owed: `tier` names the eligible upper-tier positions (empty =
/// the guarantee is not in force) and no pin is one of them.
fn tier_owed(cands: &[Candidate], tier: &[i64]) -> bool {
    !tier.is_empty() && !cands.iter().any(|c| c.pinned && tier.contains(&c.position))
}

/// (0.2.19) The upper tier a one-seat-per-lab panel owes seats to. The weighty tier
/// ([`UpperTier::weighty`]) is owed ONE seat, and none when a pin is of the tier; the acceptor tier
/// of a standing purpose is owed every seat it can fill after the pins (`seats` > 1: each pick needs
/// a lab no seat holds yet), drawn with its own weights (the acceptor weight) and exploration.
#[derive(Debug, Clone, Copy)]
pub struct UpperTier<'a> {
    /// The eligible upper-tier positions (empty: the guarantee is not in force).
    pub positions: &'a [i64],
    /// How many seats the tier is owed: 1 for the weighty tier.
    pub seats: usize,
    /// The tier draw's weights by position (empty: the candidates' own weights).
    pub weights: &'a [(i64, f64)],
    /// The tier draw's exploration rate (`None`: the panel draw's own).
    pub explore: Option<f64>,
}

impl<'a> UpperTier<'a> {
    /// The weighty tier: one seat among `positions`, by the candidates' weights.
    pub fn weighty(positions: &'a [i64]) -> UpperTier<'a> {
        UpperTier {
            positions,
            seats: 1,
            weights: &[],
            explore: None,
        }
    }
}

/// Whether the tier is owed a seat at all: the weighty tier as [`tier_owed`]; the acceptor tier
/// whenever it names a position (a pinned acceptor does not discharge the others).
fn tier_owed_by(cands: &[Candidate], tier: &UpperTier) -> bool {
    if tier.seats <= 1 {
        tier_owed(cands, tier.positions)
    } else {
        !tier.positions.is_empty()
    }
}

/// The candidates with the tier's own weights put in (same order, same indices).
fn tier_weighted(cands: &[Candidate], tier: &UpperTier) -> Vec<Candidate> {
    cands
        .iter()
        .map(|c| {
            let mut c = c.clone();
            if let Some((_, w)) = tier.weights.iter().find(|(p, _)| *p == c.position) {
                c.weight = *w;
            }
            c
        })
        .collect()
}

/// (0.2.19) One seeded weighted pick among `candidates` - slot `slot` of `seed`, the uniform pick
/// instead when the slot's second uniform is `< explore` (`0.0`: purely by weight) - the arithmetic
/// of [`invoke_panel_draw`]'s slots. The index into `candidates`; `None` when there is none.
pub fn weighted_pick(
    candidates: &[Candidate],
    seed: &[u8],
    slot: i32,
    explore: f64,
) -> Option<usize> {
    if candidates.is_empty() {
        return None;
    }
    let pool: Vec<usize> = (0..candidates.len()).collect();
    Some(pick_slot(candidates, &pool, seed, slot, explore).0)
}

/// The labs `seats` hold, by the candidates' labs.
fn seated_labs<'a>(cands: &'a [Candidate], seats: &[Seat]) -> Vec<&'a str> {
    seats
        .iter()
        .filter_map(|s| cands.iter().find(|c| c.position == s.position))
        .map(|c| c.lab.as_str())
        .collect()
}

/// The unpinned candidates (indices into `cands`, candidate order) whose lab holds no seat in
/// `seats` - only the upper-tier ones (`tier`) when `only_tier`.
fn open_pool(cands: &[Candidate], seats: &[Seat], tier: &[i64], only_tier: bool) -> Vec<usize> {
    let labs = seated_labs(cands, seats);
    (0..cands.len())
        .filter(|&i| {
            let c = &cands[i];
            !c.pinned
                && !labs.contains(&c.lab.as_str())
                && (!only_tier || tier.contains(&c.position))
        })
        .collect()
}

/// The routed draw's upper-tier pool once `seats` are taken: the best upper-tier candidate of each
/// lab that holds no seat (indices into `cands`, candidate order).
fn tier_pool(cands: &[Candidate], seats: &[Seat], tier: &[i64]) -> Vec<usize> {
    best_per_lab(cands, &open_pool(cands, seats, tier, true))
}

/// Roster order's upper-tier pick once `seats` are taken: the first upper-tier candidate whose lab
/// holds no seat (index into `cands`).
fn roster_tier_pick(cands: &[Candidate], seats: &[Seat], tier: &[i64]) -> Option<usize> {
    open_pool(cands, seats, tier, true).first().copied()
}

/// (0.2.5 R4, F16-6 / F17-2) Who holds a lab's seat in a one-seat-per-lab panel, before any seed is
/// drawn - what `c3 router explain` says, computed with the same pools the draw uses
/// ([`invoke_lab_draw`], [`roster_lab_seats`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LabStand {
    pub lab: String,
    /// The lab's pinned (required) positions: they hold its seat, whatever else it offers.
    pub pins: Vec<i64>,
    /// The position that takes the upper-tier seat for this lab, when the seat is owed, there is
    /// room for it beside the pins, and the lab holds no pin. With [`LabModel::Draw`] in a routed
    /// draw it is the lab's best tier candidate - the one the lab is weighed by; the entry that
    /// really sits is drawn among [`LabStand::tier_draw`].
    pub tier: Option<i64>,
    /// Whether the upper-tier seat is certain to go to this lab (roster order picks one lab; a
    /// routed draw whose upper-tier pool holds this lab alone); else the routed draw decides.
    pub tier_certain: bool,
    /// The position that represents the lab otherwise: the best-weighted candidate (the first in
    /// candidate order on a tie) in a routed draw, the first in candidate order in roster order.
    /// With [`LabModel::Draw`] in a routed draw the entry that really sits is drawn among
    /// [`LabStand::open_draw`].
    pub open: Option<i64>,
    /// (0.2.23) [`LabModel::Draw`], routed order, a tier seat for this lab: the lab's upper-tier
    /// candidates with the chance of each to take that seat ([`lab_chances`] over the tier weights),
    /// candidate order. Empty otherwise.
    pub tier_draw: Vec<(i64, f64)>,
    /// (0.2.23) [`LabModel::Draw`], routed order, no pin in the lab: the lab's open candidates with
    /// the chance of each to take the lab's ordinary seat ([`lab_chances`] over their own weights),
    /// candidate order. Empty otherwise.
    pub open_draw: Vec<(i64, f64)>,
}

/// Every lab of `candidates` (first-appearance order) and who holds its seat ([`LabStand`]), for a
/// panel of `k` seats with the upper-tier positions `tier` (empty: no guarantee), seated by a routed
/// draw or, with `roster_order`, in roster order.
pub fn lab_stands(
    candidates: &[Candidate],
    k: usize,
    tier: &[i64],
    roster_order: bool,
) -> Vec<LabStand> {
    lab_stands_tiered(
        candidates,
        k,
        &UpperTier::weighty(tier),
        roster_order,
        LabModel::Draw,
    )
}

/// (0.2.19) [`lab_stands`] for any [`UpperTier`]: with the acceptor tier, a lab's best acceptor holds
/// its seat for certain when the tier's labs fit in the seats the pins leave. `model` is how the
/// entry that sits for a lab is chosen ([`LabModel`]; roster order always takes the first).
pub fn lab_stands_tiered(
    candidates: &[Candidate],
    k: usize,
    upper: &UpperTier,
    roster_order: bool,
    model: LabModel,
) -> Vec<LabStand> {
    let tier = upper.positions;
    let pins = pinned_seats(candidates);
    let room = k.saturating_sub(pins.len()).min(upper.seats);
    let tier_room = room > 0 && tier_owed_by(candidates, upper);
    let weighted = tier_weighted(candidates, upper);
    let tier_picks: Vec<usize> = if !tier_room {
        Vec::new()
    } else if roster_order {
        let mut taken = pins.clone();
        let mut picks: Vec<usize> = Vec::new();
        while picks.len() < room {
            let Some(i) = roster_tier_pick(candidates, &taken, tier) else {
                break;
            };
            picks.push(i);
            taken.push(Seat {
                slot: taken.len() as i32 + 1,
                position: candidates[i].position,
                rule: "tier".into(),
            });
        }
        picks
    } else {
        tier_pool(&weighted, &pins, tier)
    };
    let open = open_pool(candidates, &pins, tier, false);
    let reps = if roster_order {
        first_per_lab(candidates, &open)
    } else {
        best_per_lab(candidates, &open)
    };
    let drawn = model == LabModel::Draw && !roster_order;
    let tier_open = open_pool(candidates, &pins, tier, true);
    let mut stands: Vec<LabStand> = Vec::new();
    for c in candidates {
        if stands.iter().any(|s| s.lab == c.lab) {
            continue;
        }
        let of_lab = |list: &[usize]| {
            list.iter()
                .find(|&&i| candidates[i].lab == c.lab)
                .map(|&i| candidates[i].position)
        };
        let lab_pins: Vec<i64> = candidates
            .iter()
            .filter(|o| o.pinned && o.lab == c.lab)
            .map(|o| o.position)
            .collect();
        let tier_pick = of_lab(&tier_picks);
        let listed = |pool: &[usize], cands: &[Candidate]| -> Vec<(i64, f64)> {
            lab_chance_list(cands, pool, &c.lab)
                .into_iter()
                .map(|(i, chance)| (cands[i].position, chance))
                .collect()
        };
        let tier_draw = if drawn && tier_pick.is_some() {
            listed(&tier_open, &weighted)
        } else {
            Vec::new()
        };
        let open_draw = if drawn && lab_pins.is_empty() {
            listed(&open, candidates)
        } else {
            Vec::new()
        };
        stands.push(LabStand {
            lab: c.lab.clone(),
            tier_certain: tier_pick.is_some() && (roster_order || tier_picks.len() <= room),
            tier: tier_pick,
            open: of_lab(&reps),
            pins: lab_pins,
            tier_draw,
            open_draw,
        });
    }
    stands
}

/// (0.2.5, wave C1) The routed draw with ONE seat per lab: the pins take the first seats (every pin,
/// two of one lab included); then, when `tier` is not empty (the upper-tier guarantee is in force:
/// the positions of the eligible `panel: weighty` entries) and no pin is one of them, one seat is
/// drawn among the upper-tier entries (the best of each lab whose lab no pin holds; rule
/// `tier-draw` / `tier-explore`); then each lab not yet seated is represented by its best-weighted
/// candidate (the first in candidate order on a tie) and the draw of [`invoke_panel_draw`] - the
/// lab reserve over the representatives weighing `>= neutral`, then the rank draw - runs over the
/// representatives only (a lab weighs what its best candidate weighs; the entry that then sits for
/// a picked lab is drawn among the lab's candidates, [`LabModel::Draw`]). A candidate whose lab holds a seat never takes another one; the draw stops
/// when every lab is seated, so it may return fewer than `k` seats. Over candidates of distinct labs
/// with no upper-tier seat it seats exactly as [`invoke_panel_draw`].
pub fn invoke_lab_draw(
    candidates: &[Candidate],
    k: usize,
    seed: &[u8],
    neutral: f64,
    explore: f64,
    tier: &[i64],
) -> LabDraw {
    invoke_lab_draw_tiered(
        candidates,
        k,
        seed,
        neutral,
        explore,
        &UpperTier::weighty(tier),
        LabModel::Draw,
    )
}

/// (0.2.19) [`invoke_lab_draw`] for any [`UpperTier`]: after the pins, the tier takes up to its
/// `seats` (each drawn among the best tier candidate of every lab no seat holds, by the tier's
/// weights and exploration; rule `tier-draw` / `tier-explore`) before the ordinary draw fills what is
/// left. With [`UpperTier::weighty`] and [`LabModel::Draw`] it is [`invoke_lab_draw`] exactly.
///
/// (0.2.23) The labs are drawn as before (a lab weighs what its best candidate weighs); with
/// [`LabModel::Draw`] the entry that takes a picked lab's seat is then drawn among that lab's
/// candidates in the same pool - the tier candidates by the tier weights for a tier seat, the open
/// candidates by their own weights otherwise ([`lab_chances`], [`lab_member`]). [`LabModel::Best`]
/// seats the lab's best candidate, as records up to 0.2.22 were drawn.
pub fn invoke_lab_draw_tiered(
    candidates: &[Candidate],
    k: usize,
    seed: &[u8],
    neutral: f64,
    explore: f64,
    upper: &UpperTier,
    model: LabModel,
) -> LabDraw {
    let tier = upper.positions;
    let mut seats = pinned_seats(candidates);
    if tier_owed_by(candidates, upper) {
        let weighted = tier_weighted(candidates, upper);
        let tier_explore = upper.explore.unwrap_or(explore);
        let mut taken = 0usize;
        while seats.len() < k && taken < upper.seats {
            let pool = tier_pool(&weighted, &seats, tier);
            if pool.is_empty() {
                break;
            }
            let slot = seats.len() as i32 + 1;
            let (w, explored) = pick_slot(&weighted, &pool, seed, slot, tier_explore);
            let w = match model {
                LabModel::Best => w,
                LabModel::Draw => lab_member(
                    &weighted,
                    &open_pool(&weighted, &seats, tier, true),
                    &weighted[w].lab,
                    seed,
                    b"tier",
                    w,
                ),
            };
            seats.push(Seat {
                slot,
                position: candidates[w].position,
                rule: if explored {
                    "tier-explore"
                } else {
                    "tier-draw"
                }
                .into(),
            });
            taken += 1;
        }
    }
    let open = open_pool(candidates, &seats, tier, false);
    let mut left = best_per_lab(candidates, &open);
    let reserve = std::cmp::min(
        k.saturating_sub(seats.len()),
        left.iter()
            .filter(|&&i| candidates[i].weight >= neutral)
            .count(),
    );
    let mut reserve_taken = 0usize;
    while seats.len() < k && !left.is_empty() {
        let slot = seats.len() as i32 + 1;
        let mut kind = "rank";
        let mut pool: Vec<usize> = Vec::new();
        if reserve_taken < reserve {
            pool = left
                .iter()
                .copied()
                .filter(|&i| candidates[i].weight >= neutral)
                .collect();
            if !pool.is_empty() {
                kind = "lab";
            }
        }
        if pool.is_empty() {
            pool = left.clone();
            kind = "rank";
        }
        let (w, explored) = pick_slot(candidates, &pool, seed, slot, explore);
        if kind == "lab" {
            reserve_taken += 1;
        }
        // `left` holds one entry per lab: the lab is out once it holds its seat
        let lab = candidates[w].lab.as_str();
        left.retain(|&i| candidates[i].lab != lab);
        let w = match model {
            LabModel::Best => w,
            LabModel::Draw => lab_member(candidates, &open, lab, seed, b"open", w),
        };
        seats.push(Seat {
            slot,
            position: candidates[w].position,
            rule: format!("{kind}-{}", if explored { "explore" } else { "draw" }),
        });
    }
    let lab_seated = lab_kept_out(candidates, &seats);
    LabDraw { seats, lab_seated }
}

/// (0.2.5, wave C1) The reserve of a one-seat-per-lab panel: the SAME seeded draw continued past
/// `seats` (slots from `seats.len() + 1`, a plain rank draw with the exploration rule, as
/// [`invoke_panel_draw_reserve`]) over the best candidate of each lab that holds no seat - so a
/// promoted reserve never sits beside a member of its own lab. (0.2.23) With [`LabModel::Draw`] the
/// entry that stands for a lab is drawn among the lab's candidates (tag `open`, the draw of
/// [`invoke_lab_draw_tiered`]'s ordinary seats), not its best.
pub fn invoke_lab_draw_reserve(
    candidates: &[Candidate],
    seats: &[Seat],
    seed: &[u8],
    explore: f64,
    model: LabModel,
) -> Vec<Seat> {
    let labs = seated_labs(candidates, seats);
    let open: Vec<usize> = (0..candidates.len())
        .filter(|&i| {
            let c = &candidates[i];
            !seats.iter().any(|s| s.position == c.position) && !labs.contains(&c.lab.as_str())
        })
        .collect();
    let mut left = best_per_lab(candidates, &open);
    let mut reserve: Vec<Seat> = Vec::new();
    while !left.is_empty() {
        let slot = (seats.len() + reserve.len()) as i32 + 1;
        let (w, explored) = pick_slot(candidates, &left, seed, slot, explore);
        let lab = candidates[w].lab.as_str();
        left.retain(|&i| candidates[i].lab != lab);
        let w = match model {
            LabModel::Best => w,
            LabModel::Draw => lab_member(candidates, &open, lab, seed, b"open", w),
        };
        reserve.push(Seat {
            slot,
            position: candidates[w].position,
            rule: if explored {
                "reserve-explore"
            } else {
                "reserve-draw"
            }
            .into(),
        });
    }
    reserve
}

/// (0.2.5, wave C1) Roster-order seats with ONE seat per lab: the pins first (every pin); then, when
/// the upper-tier seat is owed (see [`invoke_lab_draw`]), the first upper-tier candidate whose lab
/// no pin holds (rule `tier`); then the rest in candidate order (rule `roster`), skipping a
/// candidate whose lab holds a seat, up to `k`. The reserve is the first candidate of each lab that
/// holds no seat, in candidate order.
pub fn roster_lab_seats(candidates: &[Candidate], k: usize, tier: &[i64]) -> (LabDraw, Vec<i64>) {
    roster_lab_seats_tiered(candidates, k, &UpperTier::weighty(tier))
}

/// (0.2.19) [`roster_lab_seats`] for any [`UpperTier`]: after the pins, the tier takes up to its
/// `seats` in candidate order (the first tier candidate of each lab no seat holds; rule `tier`).
pub fn roster_lab_seats_tiered(
    candidates: &[Candidate],
    k: usize,
    upper: &UpperTier,
) -> (LabDraw, Vec<i64>) {
    let tier = upper.positions;
    let mut seats = pinned_seats(candidates);
    if tier_owed_by(candidates, upper) {
        let mut taken = 0usize;
        while seats.len() < k && taken < upper.seats {
            let Some(i) = roster_tier_pick(candidates, &seats, tier) else {
                break;
            };
            seats.push(Seat {
                slot: seats.len() as i32 + 1,
                position: candidates[i].position,
                rule: "tier".into(),
            });
            taken += 1;
        }
    }
    for c in candidates.iter().filter(|c| !c.pinned) {
        if seats.len() >= k {
            break;
        }
        if seats.iter().any(|s| s.position == c.position)
            || seated_labs(candidates, &seats).contains(&c.lab.as_str())
        {
            continue;
        }
        seats.push(Seat {
            slot: seats.len() as i32 + 1,
            position: c.position,
            rule: "roster".into(),
        });
    }
    let labs = seated_labs(candidates, &seats);
    let open: Vec<usize> = (0..candidates.len())
        .filter(|&i| {
            let c = &candidates[i];
            !seats.iter().any(|s| s.position == c.position) && !labs.contains(&c.lab.as_str())
        })
        .collect();
    let reserve = first_per_lab(candidates, &open)
        .into_iter()
        .map(|i| candidates[i].position)
        .collect();
    let lab_seated = lab_kept_out(candidates, &seats);
    (LabDraw { seats, lab_seated }, reserve)
}

/// The number of seats a one-seat-per-lab panel can fill: every pin, plus one per lab no pin holds.
pub fn lab_seat_cap(candidates: &[Candidate]) -> usize {
    let pins: Vec<&Candidate> = candidates.iter().filter(|c| c.pinned).collect();
    let mut labs: Vec<&str> = Vec::new();
    for c in candidates.iter().filter(|c| !c.pinned) {
        if !pins.iter().any(|p| p.lab == c.lab) && !labs.contains(&c.lab.as_str()) {
            labs.push(c.lab.as_str());
        }
    }
    pins.len() + labs.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_prefixed_counts_utf8_bytes() {
        assert_eq!(length_prefixed("abc"), "3:abc");
        // 'é' is 2 UTF-8 bytes.
        assert_eq!(length_prefixed("é"), "2:é");
        assert_eq!(length_prefixed(""), "0:");
    }

    #[test]
    fn seed_is_deterministic_and_order_independent_in_lineages() {
        let a = panel_seed(
            "task-x",
            "framing",
            "deadbeef",
            &["zai :: glm-5.3".into(), "openai :: gpt-6".into()],
            "2026-09-28",
        );
        let b = panel_seed(
            "task-x",
            "framing",
            "deadbeef",
            &["openai :: gpt-6".into(), "zai :: glm-5.3".into()],
            "2026-09-28",
        );
        // The lineages are sorted before hashing, so input order does not matter.
        assert_eq!(a.1, b.1);
        assert_eq!(a.0.len(), 32);
        // A different nonce changes the seed.
        let c = panel_seed(
            "task-x",
            "framing",
            "deadbeef",
            &["zai :: glm-5.3".into(), "openai :: gpt-6".into()],
            "2026-09-29",
        );
        assert_ne!(a.1, c.1);
    }

    #[test]
    fn uniform53_bounds() {
        let all_zero = [0u8; 16];
        assert_eq!(uniform53(&all_zero, 0), 0.0);
        let all_ff = [0xffu8; 16];
        let u = uniform53(&all_ff, 0);
        assert!(u < 1.0 && u > 0.999);
    }

    #[test]
    fn draw_is_deterministic_for_a_fixed_seed() {
        let cands = vec![
            Candidate {
                position: 1,
                lab: "openai".into(),
                weight: 1.5,
                pinned: false,
            },
            Candidate {
                position: 2,
                lab: "zhipu".into(),
                weight: 1.0,
                pinned: false,
            },
            Candidate {
                position: 3,
                lab: "google".into(),
                weight: 1.2,
                pinned: false,
            },
        ];
        let (seed, _, _) = panel_seed("t", "framing", "sha", &["a".into()], "n");
        let s1 = invoke_panel_draw(&cands, 2, &seed, ROUTING_NEUTRAL, ROUTING_EXPLORE);
        let s2 = invoke_panel_draw(&cands, 2, &seed, ROUTING_NEUTRAL, ROUTING_EXPLORE);
        assert_eq!(s1.len(), 2);
        let p1: Vec<i64> = s1.iter().map(|s| s.position).collect();
        let p2: Vec<i64> = s2.iter().map(|s| s.position).collect();
        assert_eq!(p1, p2, "the draw is deterministic for a fixed seed");
        // Slots are numbered 1..k in order.
        assert_eq!(s1[0].slot, 1);
        assert_eq!(s1[1].slot, 2);
    }

    #[test]
    fn required_take_the_first_seats_in_roster_order() {
        let cands = vec![
            Candidate {
                position: 1,
                lab: "openai".into(),
                weight: 0.5,
                pinned: false,
            },
            Candidate {
                position: 2,
                lab: "zhipu".into(),
                weight: 2.0,
                pinned: true,
            },
            Candidate {
                position: 3,
                lab: "google".into(),
                weight: 1.2,
                pinned: true,
            },
        ];
        let (seed, _, _) = panel_seed("t", "framing", "sha", &["a".into()], "n");
        let seats = invoke_panel_draw(&cands, 3, &seed, ROUTING_NEUTRAL, ROUTING_EXPLORE);
        assert_eq!(seats[0].rule, "required");
        assert_eq!(seats[0].position, 2);
        assert_eq!(seats[1].rule, "required");
        assert_eq!(seats[1].position, 3);
    }

    #[test]
    fn lab_diversity_seats_distinct_labs_first() {
        // Two openai candidates weigh most; a lab reserve still seats zhipu (a distinct lab).
        let cands = vec![
            Candidate {
                position: 1,
                lab: "openai".into(),
                weight: 2.0,
                pinned: false,
            },
            Candidate {
                position: 2,
                lab: "openai".into(),
                weight: 1.9,
                pinned: false,
            },
            Candidate {
                position: 3,
                lab: "zhipu".into(),
                weight: 1.2,
                pinned: false,
            },
        ];
        let (seed, _, _) = panel_seed("t", "framing", "sha", &["a".into()], "n");
        let seats = invoke_panel_draw(&cands, 2, &seed, ROUTING_NEUTRAL, ROUTING_EXPLORE);
        let labs: std::collections::HashSet<String> = seats
            .iter()
            .map(|s| {
                cands
                    .iter()
                    .find(|c| c.position == s.position)
                    .unwrap()
                    .lab
                    .clone()
            })
            .collect();
        assert_eq!(
            labs.len(),
            2,
            "the two seats are distinct labs (lab reserve)"
        );
    }

    // Parity with `tests/reference-draw.py` (35d4a32): the seed text/hash, the slot uniforms, the
    // draw sequence, the explore rate and the ROUTED cases must match its golden values exactly.
    #[test]
    fn draw_matches_reference_draw_py() {
        // DRAW: seed text + hash (lineages given unsorted; the seed sorts them).
        let (sb, hex, text) = panel_seed(
            "t",
            "framing",
            "abc",
            &["b :: y".into(), "a :: x".into(), "c :: z".into()],
            "42",
        );
        assert_eq!(
            text,
            "1:t|7:framing|3:abc|26:6:a :: x,6:b :: y,6:c :: z|2:42"
        );
        assert_eq!(
            hex,
            "7469dd588269f0ea17af01de6564223f99e6a84d4c4395b22c009e2fe2f0801a"
        );
        let (pick, explore) = slot_uniforms(&sb, 1);
        assert_eq!(pick, 0.8404728740802851);
        assert_eq!(explore, 0.5005193721267926);

        // DRAW golden: four candidates, k=3, seeds from nonce 1..5.
        let cand = |position: i64, lab: &str, weight: f64| Candidate {
            position,
            lab: lab.into(),
            weight,
            pinned: false,
        };
        let four = [
            cand(1, "openai", 1.125),
            cand(2, "zhipu", 1.9),
            cand(3, "zhipu", 0.6),
            cand(4, "xiaomi", 1.5),
        ];
        let picks = |seats: &[Seat]| {
            seats
                .iter()
                .map(|s| format!("{}/{}", s.position, s.rule))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let golden = [
            "1/lab-draw 4/lab-draw 2/lab-draw",
            "1/lab-draw 2/lab-draw 4/lab-draw",
            "1/lab-draw 2/lab-draw 4/lab-explore",
            "4/lab-draw 2/lab-draw 1/lab-draw",
            "2/lab-draw 4/lab-draw 1/lab-explore",
        ];
        for (i, want) in golden.iter().enumerate() {
            let n = (i + 1).to_string();
            let (sb, _, _) = panel_seed("t", "framing", "", &["x".into()], &n);
            let seats = invoke_panel_draw(&four, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE);
            assert_eq!(&picks(&seats), want, "DRAW golden nonce {n}");
        }

        // DRAW explore: 408 of 2000 slot-1 second-uniforms below 0.2.
        let mut exp = 0;
        for n in 1..=2000 {
            let (sb, _, _) = panel_seed("t", "x", "", &["x".into()], &n.to_string());
            if slot_uniforms(&sb, 1).1 < ROUTING_EXPLORE {
                exp += 1;
            }
        }
        assert_eq!(exp, 408, "explore rate");

        // ROUTED: the five harness reviewers, framing, task t, no brief; nonce 15 and 18.
        let five = [
            (1i64, "openai", ROUTING_NEUTRAL, "openai :: gpt-5.1"),
            (2, "zhipu", routing_rate(4.0, 0.0, 4.0), "ZAI :: glm-5.3"),
            (
                3,
                "xiaomi",
                routing_rate(0.0, 0.0, 3.0),
                "mimo :: mimo-v2.6-pro",
            ),
            (
                4,
                "moonshot",
                routing_rate(3.0, 1.0, 4.0),
                "byteplus :: kimi-k2.5",
            ),
            (5, "alibaba", ROUTING_NEUTRAL, "alibaba :: qwen3.8-max"),
        ];
        let lineages: Vec<String> = five.iter().map(|c| c.3.to_string()).collect();
        let cands: Vec<Candidate> = five
            .iter()
            .map(|c| Candidate {
                position: c.0,
                lab: c.1.into(),
                weight: c.2,
                pinned: false,
            })
            .collect();
        for (nonce, want_seed, want_picks) in [
            ("15", "6ed796265174", "2/lab-draw 4/lab-explore 1/lab-draw"),
            ("18", "142998a66606", "1/lab-explore 4/lab-draw 5/lab-draw"),
        ] {
            let (sb, hex, _) = panel_seed("t", "framing", "", &lineages, nonce);
            assert_eq!(&hex[..12], want_seed, "ROUTED nonce {nonce} seed");
            let seats = invoke_panel_draw(&cands, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE);
            assert_eq!(&picks(&seats), want_picks, "ROUTED nonce {nonce} picks");
        }
    }

    fn cand(position: i64, lab: &str, weight: f64) -> Candidate {
        Candidate {
            position,
            lab: lab.into(),
            weight,
            pinned: false,
        }
    }

    fn lab_of(cands: &[Candidate], position: i64) -> String {
        cands
            .iter()
            .find(|c| c.position == position)
            .unwrap()
            .lab
            .clone()
    }

    // (0.2.5, wave C1) Over candidates of distinct labs - and over the golden four, whose second
    // zhipu entry weighs below neutral - the one-per-lab draw seats exactly as the plugin's draw.
    // (0.2.23) Pinned to the old rule (`LabModel::Best`): under the draw the weaker zhipu entry may
    // sit for its lab; over distinct labs both rules are the plugin's draw.
    #[test]
    fn lab_draw_equals_the_plugin_draw_over_distinct_labs() {
        let four = [
            cand(1, "openai", 1.125),
            cand(2, "zhipu", 1.9),
            cand(3, "zhipu", 0.6),
            cand(4, "xiaomi", 1.5),
        ];
        let five = [
            cand(1, "openai", ROUTING_NEUTRAL),
            cand(2, "zhipu", 1.9),
            cand(3, "xiaomi", 0.25),
            cand(4, "moonshot", 1.3),
            cand(5, "alibaba", ROUTING_NEUTRAL),
        ];
        for n in 1..=200 {
            let (sb, _, _) = panel_seed("t", "framing", "", &["x".into()], &n.to_string());
            for (set, k) in [(&four[..], 3usize), (&five[..], 3), (&five[..], 5)] {
                let old = invoke_panel_draw(set, k, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE);
                let new = best_draw(set, k, &sb, &[]);
                let o: Vec<(i64, String)> =
                    old.iter().map(|s| (s.position, s.rule.clone())).collect();
                let w: Vec<(i64, String)> = new
                    .seats
                    .iter()
                    .map(|s| (s.position, s.rule.clone()))
                    .collect();
                assert_eq!(o, w, "nonce {n} k {k}");
            }
        }
    }

    /// The old rule (up to 0.2.22): the seat of a lab goes to its best entry.
    fn best_draw(cands: &[Candidate], k: usize, seed: &[u8], tier: &[i64]) -> LabDraw {
        invoke_lab_draw_tiered(
            cands,
            k,
            seed,
            ROUTING_NEUTRAL,
            ROUTING_EXPLORE,
            &UpperTier::weighty(tier),
            LabModel::Best,
        )
    }

    // (0.2.5, wave C1) The 2026-11-20 panel: glm-5.3 and glm-5.3-flash are one lab - never both
    // seated, whatever the seed; the panel stops at one seat per lab. Under the old rule
    // (`LabModel::Best`, 0.2.23) the lab's seat goes to its best-weighted entry; under the draw it
    // goes to either of the two.
    #[test]
    fn two_glm_entries_are_never_both_seated() {
        let cands = [
            cand(1, "zhipu", 1.5),
            cand(2, "zhipu", 1.7),
            cand(3, "xiaomi", 1.0),
            cand(4, "google", 1.2),
        ];
        let mut zhipu_seat = [0usize; 2];
        for n in 1..=500 {
            let (sb, _, _) = panel_seed("t", "framing", "", &["x".into()], &n.to_string());
            let d = best_draw(&cands, 3, &sb, &[]);
            let pos: Vec<i64> = d.seats.iter().map(|s| s.position).collect();
            assert_eq!(pos.len(), 3, "nonce {n}");
            assert!(
                !pos.contains(&1),
                "nonce {n}: #1 is not zhipu's pick: {pos:?}"
            );
            assert!(pos.contains(&2), "nonce {n}: zhipu's pick seated: {pos:?}");
            assert_eq!(d.lab_seated, vec![(1, 2)], "nonce {n}");
            let d = invoke_lab_draw(&cands, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &[]);
            let pos: Vec<i64> = d.seats.iter().map(|s| s.position).collect();
            assert_eq!(pos.len(), 3, "nonce {n}");
            let zhipu: Vec<i64> = pos.iter().copied().filter(|p| *p == 1 || *p == 2).collect();
            assert_eq!(zhipu.len(), 1, "nonce {n}: one zhipu seat: {pos:?}");
            zhipu_seat[(zhipu[0] - 1) as usize] += 1;
            let other = 3 - zhipu[0];
            assert_eq!(d.lab_seated, vec![(other, zhipu[0])], "nonce {n}");
            // k above the lab count: one seat per lab, no more
            let d = invoke_lab_draw(&cands, 4, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &[]);
            let mut labs: Vec<String> =
                d.seats.iter().map(|s| lab_of(&cands, s.position)).collect();
            labs.sort();
            labs.dedup();
            assert_eq!((d.seats.len(), labs.len()), (3, 3), "nonce {n}");
            // the reserve never brings a seated lab back
            let reserve = invoke_lab_draw_reserve(
                &cands,
                &d.seats[..2],
                &sb,
                ROUTING_EXPLORE,
                LabModel::Draw,
            );
            let seated: Vec<String> = d.seats[..2]
                .iter()
                .map(|s| lab_of(&cands, s.position))
                .collect();
            assert!(
                reserve
                    .iter()
                    .all(|s| !seated.contains(&lab_of(&cands, s.position))),
                "nonce {n}"
            );
        }
        // 1.7^3 : 1.5^3 = 4.913 : 3.375 - both entries take the seat, the better one more often
        assert!(
            zhipu_seat[0] > 100 && zhipu_seat[1] > zhipu_seat[0],
            "{zhipu_seat:?}"
        );
        assert_eq!(lab_seat_cap(&cands), 3);
    }

    #[test]
    fn lab_chances_grow_with_the_cube_of_the_weight_and_keep_a_floor() {
        let c = lab_chances(&[1.663, 1.125]);
        assert!(
            (c[0] - 0.76).abs() < 0.01 && (c[1] - 0.24).abs() < 0.01,
            "{c:?}"
        );
        assert!((c.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        // 2.0 vs 0.25: the weak entry's share (0.2 %) is lifted to the floor, then normalised
        let c = lab_chances(&[2.0, 0.25]);
        let share0 = 8.0 / (8.0 + 0.25 * 0.25 * 0.25);
        assert!(
            (c[1] - LAB_MODEL_FLOOR / (share0 + LAB_MODEL_FLOOR)).abs() < 1e-12,
            "{c:?}"
        );
        assert!((c[1] - 0.05).abs() < 0.005);
        assert!((c.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        // no weight above zero (or none finite): equal chances
        assert_eq!(lab_chances(&[0.0, 0.0, 0.0]), vec![1.0 / 3.0; 3]);
        assert_eq!(lab_chances(&[f64::NAN, f64::INFINITY]), vec![0.5, 0.5]);
        // one entry: certain; none: nothing
        assert_eq!(lab_chances(&[0.4]), vec![1.0]);
        assert!(lab_chances(&[]).is_empty());
    }

    // (0.2.23) Over many seeds two entries of one lab sit in proportion to `lab_chances`, never
    // both; the labs seated are the labs the old rule seats; the same seed gives the same seats; the
    // reserve never holds a seated lab.
    #[test]
    fn the_entry_that_sits_for_a_lab_is_drawn_by_its_chances() {
        let cands = [
            cand(1, "google", 1.663),
            cand(2, "xiaomi", 1.3),
            cand(3, "zhipu", 0.9),
            cand(4, "xiaomi", 1.0),
            cand(5, "google", 1.125),
            cand(6, "meta", 1.1),
        ];
        let want = lab_chances(&[1.663, 1.125]);
        let (mut g1, mut x1, mut xs, mut gs) = (0usize, 0usize, 0usize, 0usize);
        let runs = 4000usize;
        for n in 0..runs {
            let (sb, _, _) = panel_seed("t", "framing", "", &["x".into()], &n.to_string());
            let d = invoke_lab_draw(&cands, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &[]);
            let old = best_draw(&cands, 3, &sb, &[]);
            let labs = |d: &LabDraw| -> Vec<String> {
                let mut l: Vec<String> =
                    d.seats.iter().map(|s| lab_of(&cands, s.position)).collect();
                l.sort();
                l
            };
            assert_eq!(labs(&d), labs(&old), "seed {n}: the same labs sit");
            // the slots and rules are the old rule's, only the entry of a lab differs
            let slots = |d: &LabDraw| -> Vec<(i32, String)> {
                d.seats.iter().map(|s| (s.slot, s.rule.clone())).collect()
            };
            assert_eq!(slots(&d), slots(&old), "seed {n}");
            let pos: Vec<i64> = d.seats.iter().map(|s| s.position).collect();
            assert!(!(pos.contains(&1) && pos.contains(&5)), "seed {n}: {pos:?}");
            assert!(!(pos.contains(&2) && pos.contains(&4)), "seed {n}: {pos:?}");
            if pos.contains(&1) {
                g1 += 1;
            }
            if pos.contains(&5) {
                gs += 1;
            }
            if pos.contains(&2) {
                x1 += 1;
            }
            if pos.contains(&4) {
                xs += 1;
            }
            // same seed, same seats
            let again = invoke_lab_draw(&cands, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &[]);
            assert_eq!(
                pos,
                again.seats.iter().map(|s| s.position).collect::<Vec<_>>()
            );
            // the reserve holds no seated lab, and one entry per lab
            let reserve =
                invoke_lab_draw_reserve(&cands, &d.seats, &sb, ROUTING_EXPLORE, LabModel::Draw);
            let seated = labs(&d);
            let mut rl: Vec<String> = reserve.iter().map(|s| lab_of(&cands, s.position)).collect();
            assert!(rl.iter().all(|l| !seated.contains(l)), "seed {n}");
            let before = rl.len();
            rl.sort();
            rl.dedup();
            assert_eq!(rl.len(), before, "seed {n}");
        }
        // each lab sits in a seat when it is drawn; among those seeds the split follows the chances
        let g = (g1 + gs) as f64;
        let x = (x1 + xs) as f64;
        assert!(g > 1000.0 && x > 1000.0, "{g} {x}");
        assert!((g1 as f64 / g - want[0]).abs() < 0.03, "google {g1}/{g}");
        let wx = lab_chances(&[1.3, 1.0]);
        assert!((x1 as f64 / x - wx[0]).abs() < 0.03, "xiaomi {x1}/{x}");
    }

    // (0.2.23) The entry of a lab is one draw per seed, lab and pool: the reserve names the entry
    // the ordinary seat would have had, and the acceptor tier seats BOTH acceptors of one lab with
    // equal tier weights over many seeds.
    #[test]
    fn the_acceptor_tier_draws_among_the_acceptors_of_a_lab() {
        let cands = [
            cand(1, "google", 1.0),
            cand(2, "google", 1.0),
            cand(3, "zhipu", 1.0),
        ];
        let tier = [1i64, 2];
        let weights = [(1i64, 1.0), (2i64, 1.0)];
        let upper = UpperTier {
            positions: &tier,
            seats: usize::MAX,
            weights: &weights,
            explore: Some(0.0),
        };
        let mut seated = [0usize; 2];
        for n in 0..400 {
            let (sb, _, _) = panel_seed("t", "acceptance", "", &["x".into()], &n.to_string());
            let d = invoke_lab_draw_tiered(
                &cands,
                2,
                &sb,
                ROUTING_NEUTRAL,
                ROUTING_EXPLORE,
                &upper,
                LabModel::Draw,
            );
            assert_eq!(d.seats[0].rule, "tier-draw", "seed {n}");
            let first = d.seats[0].position;
            assert!(first == 1 || first == 2, "seed {n}");
            seated[(first - 1) as usize] += 1;
            assert_eq!(d.seats[1].position, 3, "seed {n}");
        }
        assert!(
            seated[0] > 140 && seated[1] > 140,
            "both acceptors sit: {seated:?}"
        );
    }

    // (0.2.5, wave C1) Two pins of one lab are both seated (an explicit ask); an unpinned entry of
    // that lab is kept out.
    #[test]
    fn two_pins_of_one_lab_are_both_seated() {
        let mut cands = vec![
            cand(1, "zhipu", 1.0),
            cand(2, "zhipu", 1.0),
            cand(3, "zhipu", 2.0),
            cand(4, "google", 1.2),
        ];
        cands[0].pinned = true;
        cands[1].pinned = true;
        let (sb, _, _) = panel_seed("t", "framing", "", &["x".into()], "1");
        assert_eq!(lab_seat_cap(&cands), 3);
        let d = invoke_lab_draw(&cands, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &[]);
        let pos: Vec<i64> = d.seats.iter().map(|s| s.position).collect();
        assert_eq!(pos, vec![1, 2, 4]);
        assert_eq!(d.lab_seated, vec![(3, 1)]);
        let (r, _) = roster_lab_seats(&cands, 3, &[]);
        let pos: Vec<i64> = r.seats.iter().map(|s| s.position).collect();
        assert_eq!(pos, vec![1, 2, 4]);
    }

    // (0.2.5, wave C1) The upper tier: with tier positions given, one seat goes to an upper-tier
    // entry whatever the seed (the strong non-tier entries would otherwise win most draws); without
    // them (a light purpose) the draw is free.
    #[test]
    fn an_upper_tier_seat_is_guaranteed_when_owed() {
        let cands = [
            cand(1, "zhipu", 2.0),
            cand(2, "xiaomi", 2.0),
            cand(3, "google", 2.0),
            cand(4, "moonshot", 0.3),
            cand(5, "bytedance", 0.3),
        ];
        let tier = [4i64, 5];
        let mut tier_free = 0;
        for n in 1..=300 {
            let (sb, _, _) = panel_seed("t", "framing", "", &["x".into()], &n.to_string());
            let d = invoke_lab_draw(&cands, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &tier);
            let tiered: Vec<&Seat> = d
                .seats
                .iter()
                .filter(|s| tier.contains(&s.position))
                .collect();
            assert!(!tiered.is_empty(), "nonce {n}: {:?}", d.seats);
            assert_eq!(d.seats[0].slot, 1);
            assert!(d.seats[0].rule.starts_with("tier-"), "{:?}", d.seats);
            let free = invoke_lab_draw(&cands, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &[]);
            if free.seats.iter().all(|s| !tier.contains(&s.position)) {
                tier_free += 1;
            }
        }
        assert!(
            tier_free > 0,
            "without the guarantee some panels hold no tier entry"
        );
        // a pinned tier entry already answers it: no tier-draw seat
        let mut pinned = cands.to_vec();
        pinned[3].pinned = true;
        let (sb, _, _) = panel_seed("t", "framing", "", &["x".into()], "1");
        let d = invoke_lab_draw(&pinned, 3, &sb, ROUTING_NEUTRAL, ROUTING_EXPLORE, &tier);
        assert!(d.seats.iter().all(|s| !s.rule.starts_with("tier")));
        // roster order: the first tier entry takes the seat after the pins
        let (r, reserve) = roster_lab_seats(&cands, 3, &tier);
        let seats: Vec<(i64, &str)> = r
            .seats
            .iter()
            .map(|s| (s.position, s.rule.as_str()))
            .collect();
        assert_eq!(seats, vec![(4, "tier"), (1, "roster"), (2, "roster")]);
        assert_eq!(reserve, vec![3, 5]);
    }

    #[test]
    fn routing_score_neutral_without_evidence() {
        let s = routing_score(&RoutingQuery {
            ratings: &[],
            provider: "openai",
            model: "gpt-6",
            engine: "codex",
            purpose: "framing",
            topics: &[],
            utc_now: Utc::now(),
            all_purpose: false,
        });
        assert_eq!(s.basis, "neutral");
        assert!((s.score - ROUTING_NEUTRAL).abs() < 1e-9);
        assert_eq!(s.all, 0);
    }

    #[test]
    fn routing_score_purpose_basis_at_three() {
        let now = Utc::now();
        let cw = Some(now.fixed_offset());
        let mk = |u: &str| Rating {
            provider: "openai".into(),
            model: "gpt-6".into(),
            engine: "codex".into(),
            purpose: "framing".into(),
            topics: vec![],
            consult_when: cw,
            useful: u.into(),
        };
        let ratings = vec![mk("yes"), mk("yes"), mk("partly")];
        let s = routing_score(&RoutingQuery {
            ratings: &ratings,
            provider: "openai",
            model: "gpt-6",
            engine: "codex",
            purpose: "framing",
            topics: &[],
            utc_now: now,
            all_purpose: false,
        });
        assert_eq!(s.basis, "purpose");
        assert_eq!(s.all, 3);
        // w = (2 + 0.5 + 1) / (3 + 2) = 3.5/5 = 0.7; score = 0.25 + 1.75*0.7 = 1.475.
        assert!((s.score - 1.475).abs() < 1e-9);
    }

    // (0.2.5 R4, F16-6) `lab_stands` names who holds each lab's seat with the draw's own pools: a
    // pin holds its lab; the upper-tier pick is certain when one lab offers it (or in roster order);
    // otherwise the lab's best-weighted entry (routed) or first entry (roster order) represents it -
    // and every seed of the real draw agrees.
    #[test]
    fn lab_stands_name_who_holds_each_labs_seat() {
        let mut pinned = cand(1, "zhipu", 0.5);
        pinned.pinned = true;
        let cands = vec![
            pinned,
            cand(2, "zhipu", 1.9),
            cand(3, "xiaomi", 1.0),
            cand(4, "xiaomi", 1.5),
            cand(5, "google", 1.2),
        ];
        let stands = lab_stands(&cands, 3, &[], false);
        let of = |lab: &str| stands.iter().find(|s| s.lab == lab).unwrap().clone();
        assert_eq!(of("zhipu").pins, vec![1]);
        assert_eq!(of("xiaomi").open, Some(4));
        assert_eq!(of("google").open, Some(5));
        assert_eq!(lab_stands(&cands, 3, &[], true)[1].open, Some(3));
        // the upper tier: #3 is xiaomi's only weighty entry and the only tier lab - certain
        let stands = lab_stands(&cands, 3, &[3], false);
        let x = stands.iter().find(|s| s.lab == "xiaomi").unwrap();
        assert_eq!((x.tier, x.tier_certain, x.open), (Some(3), true, Some(4)));
        for n in 0..60u8 {
            let d = invoke_lab_draw(&cands, 3, &[n; 32], ROUTING_NEUTRAL, ROUTING_EXPLORE, &[3]);
            let ps: Vec<i64> = d.seats.iter().map(|s| s.position).collect();
            assert!(
                ps.contains(&3) && !ps.contains(&4) && !ps.contains(&2),
                "{ps:?}"
            );
        }
        // two tier labs: not certain; no room beside the pins: no tier pick at all
        let stands = lab_stands(&cands, 3, &[3, 5], false);
        assert!(stands.iter().all(|s| !s.tier_certain));
        assert_eq!(
            stands.iter().filter_map(|s| s.tier).collect::<Vec<_>>(),
            vec![3, 5]
        );
        assert!(lab_stands(&cands, 1, &[3], false)
            .iter()
            .all(|s| s.tier.is_none()));
        // a tier entry in a pinned lab is never a tier pick
        assert!(lab_stands(&cands, 3, &[2], false)
            .iter()
            .all(|s| s.tier.is_none()));
    }
}
