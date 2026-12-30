//! `c3 doctor` — report what still needs doing in a C3 workspace (port spec, Part C).
//!
//! It reports: C3's project folder (`.c3/` missing, only the legacy `.eck/`, or both -
//! [`crate::state_dir::Layout`]); `[STUB` markers left in `.c3/*.md` (or in `.eck/*.md` until a
//! writing command moved it); whether `c3 mcp` is registered in `.mcp.json`; leftovers of the old
//! tool (an `eck-core` server in `.mcp.json` / `.codex/config.toml`, which C3
//! does not need, any `.claude/rules/*.md` that still names an `eck_*` tool, and the
//! `.agents/skills/eck-*` copies of the plugin's `c3-scout` / `c3-fetch`, [`eck_skills`]); a C3-written
//! rules file that still carries an old template sentence naming `.eck/`
//! ([`crate::setup::rules::scan_state_sentences`]); any
//! `.claude/agents/*.md` whose frontmatter pins a concrete model id instead of a floating
//! alias; branches not merged and without a recorded state, worktrees without one, an unknown
//! default branch and a kimi review's stale throwaway worktree ([`crate::setup::branches`]); and
//! the size and file count of `.c3/snapshots/`. Exit 0 when
//! there is nothing to fix, 1 otherwise. Three warnings never force exit 1: a Muse skill lock that does not
//! hold the installed skill files ([`muse_lock_problem`]), a Z Code marketplace copy whose version is not
//! the one of the plugin beside it ([`zcode_market_problem`]) and a task `state.md` that waits on the
//! operator's word without the question ([`waiting_states`]). The folder notes, the snapshot-folder size and the start
//! folder's branch / uncommitted changes are diagnostic context only and never force exit 1.

use std::path::{Path, PathBuf};

use serde_json::Value;

use c3_core::claude::{
    is_published_claude_shape, model_family, CLAUDE_MODELS, CLAUDE_MODEL_ALIASES,
};

use crate::setup::branches::{self, BranchReport};

/// The eck MCP tool names whose presence in a rule marks an unported project.
const ECK_TOOL_NAMES: &[&str] = &["eck_finish_task", "eck_fail_task", "eck_manifest_edit"];

/// The eck MCP server name left in a config.
const ECK_CORE: &str = "eck-core";

/// A `.claude/agents/*.md` whose frontmatter pins a concrete model id instead of a floating
/// alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedAgent {
    /// Repo-relative path of the agent file.
    pub file: String,
    /// The pinned model id, exactly as the `model:` line spells it.
    pub model: String,
    /// The alias to suggest instead (`opus` / `sonnet` / `haiku` / `fable`), or empty when the
    /// id names no known family.
    pub alias: String,
}

/// Everything `c3 doctor` found.
#[derive(Debug, Clone, Default)]
pub struct DoctorReport {
    /// Which of `.c3/` and the legacy `.eck/` the repository has.
    pub state_layout: crate::state_dir::Layout,
    /// The folder the scan read the manifests from (`.c3`, or `.eck` until a writing command moved
    /// it); empty when neither exists.
    pub state_read: String,
    /// `.c3/*.md` (or `.eck/*.md`) files that still carry a `[STUB` marker (repo-relative).
    pub stub_files: Vec<String>,
    /// Whether a `c3 mcp` server is registered in `.mcp.json`.
    pub mcp_registered: bool,
    /// Config files that still reference an `eck-core` MCP server (repo-relative).
    pub eck_core_in: Vec<String>,
    /// `.claude/rules/*.md` files that still name an `eck_*` tool (repo-relative).
    pub eck_rule_files: Vec<String>,
    /// `.agents/skills/eck-*`: the old copies of the plugin's `c3-scout` / `c3-fetch`.
    pub eck_skills: Vec<EckSkill>,
    /// Task `state.md` files that wait on the operator's word without the question (a warning).
    pub waiting_states: Vec<String>,
    /// `.claude/agents/*.md` files whose `model:` pins a concrete id instead of an alias.
    pub pinned_agents: Vec<PinnedAgent>,
    /// Number of `*.md` files in `.c3/snapshots/`.
    pub snapshot_count: usize,
    /// Total bytes of those snapshot files.
    pub snapshot_bytes: u64,
    /// Branches and worktrees (`c3 branches`, cheap scan); `None` outside a git repository.
    pub branches: Option<BranchReport>,
    /// `.claude/rules/02-delegation.md` against the current template's "BRANCHES AND WORKTREES"
    /// section ([`crate::setup::rules`]).
    pub delegation_rule: crate::setup::rules::RuleStatus,
    /// The rules files that still name `.eck/`: an old template sentence (`--fix` replaces it) or
    /// text the user wrote (reported only) - [`crate::setup::rules::scan_state_sentences`].
    pub state_sentences: Vec<crate::setup::rules::StateSentenceFinding>,
    /// (0.2.5) The installed git (`2.45.1`), empty when `git --version` did not answer.
    pub git_version: String,
    /// (0.2.5) Why the installed git does not do ([`git_version_problem`]); `None` when it does.
    pub git_problem: Option<String>,
}

/// (0.2.5) The oldest git C3 works with: since wave R5 revisions reach git after
/// `--end-of-options`, which git 2.30 introduced.
pub const MIN_GIT: (u32, u32) = (2, 30);

/// The version in `git --version` output (`git version 2.45.1.windows.1`, `git version 2.39.3
/// (Apple Git-145)`): major, minor, patch (a missing patch reads 0).
pub fn parse_git_version(out: &str) -> Option<(u32, u32, u32)> {
    let v = out.trim().strip_prefix("git version ")?;
    let mut parts = v
        .split(|c: char| !c.is_ascii_digit())
        .take_while(|p| !p.is_empty());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// The installed git's version text (`git --version`, the part after `git version `), `Err` (why)
/// when git does not answer or the answer does not parse. TEST HOOK (test mode only):
/// `CODEX_CONSULT_TEST_GIT_VERSION=<version>` stands in for the answer.
pub fn installed_git_version() -> Result<(String, (u32, u32, u32)), String> {
    let out = match c3_core::test_hooks::hook("CODEX_CONSULT_TEST_GIT_VERSION") {
        Some(v) => format!("git version {}", v.trim()),
        None => {
            let o = std::process::Command::new("git")
                .arg("--version")
                .stdin(std::process::Stdio::null())
                .output()
                .map_err(|e| format!("git could not be started ({e})"))?;
            if !o.status.success() {
                return Err("git --version failed".to_string());
            }
            String::from_utf8_lossy(&o.stdout).into_owned()
        }
    };
    let parsed = parse_git_version(&out)
        .ok_or_else(|| format!("git --version answered '{}'", out.trim()))?;
    let text = out
        .trim()
        .strip_prefix("git version ")
        .unwrap_or(out.trim())
        .to_string();
    Ok((text, parsed))
}

/// (0.2.5) One line when the installed git does not do: older than [`MIN_GIT`] (naming the installed
/// and the required version), or no answer at all; `None` when it does.
pub fn git_version_problem() -> Option<String> {
    match installed_git_version() {
        Ok((_, v)) if (v.0, v.1) >= MIN_GIT => None,
        Ok((text, _)) => Some(format!(
            "git {text} is installed; C3 needs git {}.{} or later (revisions reach git after --end-of-options)",
            MIN_GIT.0, MIN_GIT.1
        )),
        Err(e) => Some(format!(
            "{e}; C3 needs git {}.{} or later",
            MIN_GIT.0, MIN_GIT.1
        )),
    }
}

impl DoctorReport {
    /// A clean workspace: no stubs left, `c3 mcp` registered, no eck leftovers, no agent file
    /// pinning an old model, no C3-written delegation rule without the branches section, no unknown
    /// branch and no worktree without a recorded state. The
    /// snapshot folder size and the start folder's branch / uncommitted changes are informational
    /// and do not count.
    pub fn is_clean(&self) -> bool {
        self.stub_files.is_empty()
            && self.mcp_registered
            && self.eck_core_in.is_empty()
            && self.eck_rule_files.is_empty()
            && self.eck_skills.is_empty()
            && self.pinned_agents.is_empty()
            && !self.delegation_rule.is_finding()
            && !self.state_sentences.iter().any(|s| s.is_finding())
            && self.git_problem.is_none()
            && self
                .branches
                .as_ref()
                .is_none_or(|b| b.is_clean() && b.stale_worktrees.is_empty())
    }
}

/// The top-level `model` key of a YAML frontmatter, as both `c3 doctor` and the repair
/// ([`crate::setup::repo_models`]) read it - ONE rule for both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelLine {
    /// The value: unquoted, without a trailing `# comment`, trailing white space trimmed.
    pub value: String,
    /// The byte range of the value in the content - inside the quotes of a quoted value, so a
    /// replacement of exactly this range keeps the quotes, the key spelling and a comment.
    pub span: std::ops::Range<usize>,
}

/// Find the top-level `model` key of the leading `---`-delimited YAML frontmatter (a BOM before
/// it is fine). The key is an UN-indented `model`, optionally followed by spaces or tabs before
/// the `:` (`model:` and `model :` are the same YAML key), and the `:` is followed by white space
/// or the end of the line (`model:x` is a plain scalar, not a key). An indented `model:` (inside a
/// block scalar such as the `description`, or a nested map) is not the key. The value is a single-
/// or double-quoted string (its inside), or a plain scalar up to a ` #` comment or the end of the
/// line. An unterminated quote is no value (`None`), as is a frontmatter without the key.
pub fn frontmatter_model(content: &str) -> Option<ModelLine> {
    let mut idx = 0usize;
    let mut first = true;
    while idx < content.len() {
        let rest = &content[idx..];
        let (line_end, next) = match rest.find('\n') {
            Some(p) => {
                let mut end = idx + p;
                if end > idx && content.as_bytes()[end - 1] == b'\r' {
                    end -= 1;
                }
                (end, idx + p + 1)
            }
            None => (content.len(), content.len()),
        };
        let mut start = idx;
        if first && content[start..line_end].starts_with('\u{feff}') {
            start += '\u{feff}'.len_utf8();
        }
        let line = &content[start..line_end];
        if first {
            if line.trim() != "---" {
                return None; // no frontmatter at the top
            }
            first = false;
            idx = next;
            continue;
        }
        if line.trim() == "---" {
            return None; // the frontmatter closed without the key
        }
        if let Some(after_key) = line.strip_prefix("model") {
            let after_ws = after_key.trim_start_matches([' ', '\t']);
            if let Some(after_colon) = after_ws.strip_prefix(':') {
                if after_colon.is_empty() || after_colon.starts_with([' ', '\t']) {
                    let vstart = line_end - after_colon.trim_start_matches([' ', '\t']).len();
                    return model_value(content, vstart, line_end);
                }
            }
        }
        idx = next;
    }
    None
}

/// The value of a `model` key that starts at byte `vstart` of `content` and whose line ends at
/// `line_end` (see [`frontmatter_model`]).
fn model_value(content: &str, vstart: usize, line_end: usize) -> Option<ModelLine> {
    let raw = &content[vstart..line_end];
    if let Some(q) = raw.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let inner = &raw[1..];
        let close = inner.find(q)?;
        let span = vstart + 1..vstart + 1 + close;
        return Some(ModelLine {
            value: content[span.clone()].to_string(),
            span,
        });
    }
    // A plain scalar ends at a comment (`#` at its start or after white space) or the line end.
    let mut end = raw.len();
    let mut prev_ws = true;
    for (i, c) in raw.char_indices() {
        if c == '#' && prev_ws {
            end = i;
            break;
        }
        prev_ws = c == ' ' || c == '\t';
    }
    let value = raw[..end].trim_end_matches([' ', '\t']);
    let span = vstart..vstart + value.len();
    Some(ModelLine {
        value: value.to_string(),
        span,
    })
}

/// Extract the top-level `model:` value from a `.claude/agents/*.md` YAML frontmatter (the
/// leading `---`-delimited block): [`frontmatter_model`]'s value (unquoted, without a comment), or
/// `None` without the key.
pub fn agent_model(content: &str) -> Option<String> {
    frontmatter_model(content).map(|m| m.value)
}

/// Split a trailing 1M-context modifier `[1m]` (any case) off a model value: `(base, modifier as
/// spelled)`; the modifier is `""` without one.
pub fn split_context_modifier(model: &str) -> (&str, &str) {
    if let Some(s) = model.len().checked_sub(4) {
        if let Some(tail) = model.get(s..) {
            if tail.eq_ignore_ascii_case("[1m]") {
                return (&model[..s], tail);
            }
        }
    }
    (model, "")
}

/// The alias a validated CONCRETE Claude id floats to, its context modifier kept
/// (`claude-opus-4-8` -> `opus`, `claude-opus-4-8[1m]` -> `opus[1m]`). Only an id of the claude
/// engine's model table or of the published shape `claude-(fable|opus|sonnet|haiku)-<digits>
/// [-<digits>]` qualifies, case-sensitive like the table lookup; a custom `claude-opus-foo`, an older
/// naming (`claude-3-opus-20240229`), an upper-case spelling, an alias (`opus`, `opus[1m]`) or any
/// other value gives `None`.
pub fn concrete_claude_alias(model: &str) -> Option<String> {
    let (base, modifier) = split_context_modifier(model.trim());
    if CLAUDE_MODEL_ALIASES.contains(&base) {
        return None;
    }
    if !CLAUDE_MODELS.contains(&base) && !is_published_claude_shape(base) {
        return None;
    }
    let family = model_family(base);
    if family.is_empty() {
        return None;
    }
    Some(format!("{family}{modifier}"))
}

/// Classify an agent file's model pin. A missing `model:` line, an empty value, `inherit`, and the
/// floating aliases (`opus` / `sonnet` / `haiku` / `fable`, also with a `[1m]` modifier) are fine
/// and return `None`. Any other value is a concrete pin that should be an alias: returns
/// `Some((pinned_id, suggested_alias))`, where the alias is [`concrete_claude_alias`]
/// (`claude-opus-4-8` -> `opus`, `claude-opus-4-8[1m]` -> `opus[1m]`) or empty when the value is
/// not a validated concrete Claude id - such a pin is reported, never rewritten.
pub fn pinned_agent_model(content: &str) -> Option<(String, String)> {
    let model = agent_model(content)?;
    let m = model.trim();
    if m.is_empty() || m == "inherit" {
        return None;
    }
    let (base, _) = split_context_modifier(m);
    if CLAUDE_MODEL_ALIASES.contains(&base) {
        return None;
    }
    Some((model.clone(), concrete_claude_alias(m).unwrap_or_default()))
}

/// Whether a `.c3/*.md` body still carries a stub marker: a LINE that starts with `[STUB:` (the
/// form C3 writes) or with `[STUB]` (the form the rules name). Prose that merely mentions
/// `[STUB]` inside a line - a journal entry, the description of this very check - is not a stub.
pub fn has_stub_marker(content: &str) -> bool {
    content.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with("[STUB:") || l.starts_with("[STUB]")
    })
}

/// Whether a `.claude/rules/*.md` body names any `eck_*` MCP tool.
pub fn rule_names_eck_tool(content: &str) -> bool {
    ECK_TOOL_NAMES.iter().any(|t| content.contains(t))
}

/// Whether a `.mcp.json` body registers a `c3 mcp` server: an entry whose command resolves
/// to a `c3` executable and whose args are exactly `["mcp"]` (the server name is
/// conventionally `c3` but is not required to be). Malformed JSON reads as "not registered".
pub fn mcp_registered(mcp_json: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(mcp_json) else {
        return false;
    };
    let Some(servers) = v.get("mcpServers").and_then(Value::as_object) else {
        return false;
    };
    servers.values().any(|entry| {
        let args_ok = entry
            .get("args")
            .and_then(Value::as_array)
            .map(|a| a.iter().any(|x| x.as_str() == Some("mcp")))
            .unwrap_or(false);
        let cmd_is_c3 = entry
            .get("command")
            .and_then(Value::as_str)
            .map(command_is_c3)
            .unwrap_or(false);
        args_ok && cmd_is_c3
    })
}

/// Whether a command path points at a `c3` executable (basename `c3`, `c3.exe`, ...).
fn command_is_c3(command: &str) -> bool {
    let base = command
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(command)
        .to_ascii_lowercase();
    base == "c3" || base.strip_suffix(".exe") == Some("c3")
}

/// Whether a `.mcp.json` body still registers an `eck-core` server.
pub fn mcp_json_has_eck_core(mcp_json: &str) -> bool {
    serde_json::from_str::<Value>(mcp_json)
        .ok()
        .and_then(|v| {
            v.get("mcpServers")
                .and_then(Value::as_object)
                .map(|s| s.contains_key(ECK_CORE))
        })
        .unwrap_or(false)
}

/// Whether a config body (TOML / JSON) still mentions `eck-core`. A plain substring test —
/// enough to flag the leftover in `.codex/config.toml`.
pub fn config_mentions_eck_core(content: &str) -> bool {
    content.contains(ECK_CORE)
}

/// Scan `repo_root` and build the report (the only I/O in this module).
pub fn scan(repo_root: &Path) -> DoctorReport {
    // C3's project folder, and the stub markers of its manifests (direct children; the legacy
    // `.eck/` is read until a writing command moved it).
    let mut report = DoctorReport {
        state_layout: crate::state_dir::layout(repo_root),
        git_version: installed_git_version().map(|(t, _)| t).unwrap_or_default(),
        git_problem: git_version_problem(),
        ..DoctorReport::default()
    };
    let state = crate::state_dir::read_path(repo_root);
    if let Some(dir) = &state {
        report.state_read = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
    }
    if let Some(Ok(rd)) = state.as_ref().map(std::fs::read_dir) {
        let mut names: Vec<String> = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if !name.to_lowercase().ends_with(".md") {
                continue;
            }
            if std::fs::read_to_string(e.path())
                .map(|c| has_stub_marker(&c))
                .unwrap_or(false)
            {
                names.push(format!("{}/{name}", report.state_read));
            }
        }
        names.sort();
        report.stub_files = names;
    }

    // `.mcp.json`: c3 registration and an eck-core leftover.
    let mcp_path = repo_root.join(".mcp.json");
    if let Ok(text) = std::fs::read_to_string(&mcp_path) {
        report.mcp_registered = mcp_registered(&text);
        if mcp_json_has_eck_core(&text) {
            report.eck_core_in.push(".mcp.json".to_string());
        }
    }

    // eck-core leftovers in the codex config.
    let codex = ".codex/config.toml";
    if let Ok(text) = std::fs::read_to_string(repo_root.join(codex)) {
        if config_mentions_eck_core(&text) {
            report.eck_core_in.push(codex.to_string());
        }
    }
    report.eck_core_in.sort();

    // `.claude/rules/*.md` naming an eck_* tool.
    let rules = repo_root.join(".claude").join("rules");
    if let Ok(rd) = std::fs::read_dir(&rules) {
        let mut names: Vec<String> = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if !name.to_lowercase().ends_with(".md") {
                continue;
            }
            if std::fs::read_to_string(e.path())
                .map(|c| rule_names_eck_tool(&c))
                .unwrap_or(false)
            {
                names.push(format!(".claude/rules/{name}"));
            }
        }
        names.sort();
        report.eck_rule_files = names;
    }

    report.eck_skills = eck_skills(repo_root);
    report.waiting_states = waiting_states(repo_root);

    // `.claude/agents/*.md` pinning a concrete model id instead of a floating alias.
    let agents = repo_root.join(".claude").join("agents");
    if let Ok(rd) = std::fs::read_dir(&agents) {
        let mut pins: Vec<PinnedAgent> = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if !name.to_lowercase().ends_with(".md") {
                continue;
            }
            if let Ok(content) = std::fs::read_to_string(e.path()) {
                if let Some((model, alias)) = pinned_agent_model(&content) {
                    pins.push(PinnedAgent {
                        file: format!(".claude/agents/{name}"),
                        model,
                        alias,
                    });
                }
            }
        }
        pins.sort_by(|a, b| a.file.cmp(&b.file));
        report.pinned_agents = pins;
    }

    // The delegation rule against the template's current sections, and the rules files that still
    // name the legacy folder.
    report.delegation_rule = crate::setup::rules::scan(repo_root);
    report.state_sentences = crate::setup::rules::scan_state_sentences(repo_root);

    // `.c3/snapshots/` size and count.
    if let Some(Ok(rd)) = state.map(|d| std::fs::read_dir(d.join("snapshots"))) {
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_file()).unwrap_or(false) {
                report.snapshot_count += 1;
                report.snapshot_bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }

    // Branches and worktrees without a recorded state; the start folder (read-only, no cherry).
    report.branches = branches::quick_scan(repo_root, true);

    report
}

/// SHA-256 of the `eck-fetch` and `eck-scout` `SKILL.md` as eckSnapshot and C3 shipped them (line
/// ends as LF): only a copy that still is one of these is C3's to remove.
const SHIPPED_ECK_SKILLS: &[&str] = &[
    "f9d8c464c788e77ec856b5206fb00ad4af58f9942b19925c6d1b9edd2e44b755",
    "24697a8ae6b5a5d4131d8678f382030707cd63110564b634bb6ba9a09ac1e922",
];

/// One `.agents/skills/eck-*` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EckSkill {
    /// Repo-relative, `.agents/skills/eck-fetch`.
    pub dir: String,
    /// It holds one shipped `SKILL.md` and nothing else, with no link on the way: `--fix` removes it.
    pub shipped: bool,
}

/// Whether `path` is a real folder (no link, no reparse point).
fn plain_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_dir() && !crate::setup::repo_models::is_link(&m))
}

fn is_shipped_skill(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let names: Vec<_> = entries.flatten().map(|e| e.file_name()).collect();
    if names != ["SKILL.md"] {
        return false;
    }
    let file = dir.join("SKILL.md");
    let plain = std::fs::symlink_metadata(&file)
        .is_ok_and(|m| m.is_file() && !crate::setup::repo_models::is_link(&m));
    plain
        && std::fs::read_to_string(&file).is_ok_and(|text| {
            let lf = text.replace("\r\n", "\n");
            SHIPPED_ECK_SKILLS.contains(&c3_core::sha256_hex(lf.as_bytes()).as_str())
        })
}

/// The `.agents/skills/eck-*` entries of the repository, sorted.
pub fn eck_skills(repo_root: &Path) -> Vec<EckSkill> {
    let agents = repo_root.join(".agents");
    let skills = agents.join("skills");
    let Ok(entries) = std::fs::read_dir(&skills) else {
        return Vec::new();
    };
    let linked = !plain_dir(&agents) || !plain_dir(&skills);
    let mut out: Vec<EckSkill> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("eck-").then(|| {
                let dir = skills.join(&name);
                EckSkill {
                    dir: format!(".agents/skills/{name}"),
                    shipped: !linked && plain_dir(&dir) && is_shipped_skill(&dir),
                }
            })
        })
        .collect();
    out.sort_by(|a, b| a.dir.cmp(&b.dir));
    out
}

/// Remove the shipped copies: `(removed, not removed and why)`. Any other `eck-*` entry is left.
pub fn remove_eck_skills(repo_root: &Path) -> (Vec<String>, Vec<(String, String)>) {
    let (mut removed, mut failed) = (Vec::new(), Vec::new());
    for skill in eck_skills(repo_root).into_iter().filter(|s| s.shipped) {
        let dir = repo_root.join(&skill.dir);
        match std::fs::remove_file(dir.join("SKILL.md")).and_then(|()| std::fs::remove_dir(&dir)) {
            Ok(()) => removed.push(skill.dir),
            Err(e) => failed.push((skill.dir, c3_core::one_line(&e.to_string()))),
        }
    }
    (removed, failed)
}

/// The skills of C3's plugin, as Muse installs them under `~/.config/muse/skills/`.
const PLUGIN_SKILLS: &[&str] = &[
    "c3-fetch",
    "c3-scout",
    "consult",
    "coordinate",
    "setup-providers",
];

/// Muse keeps a SHA-256 of every installed skill file in `skills/.muse/lock.json`, and a plugin
/// refresh by copying leaves it stale. `home`: the user's home. `Some`: a line naming the installed C3
/// skill files whose hash the lock does not hold. Silent without a lock, or with one that holds no
/// such hash at all (then its form is not the one C3 knows). Reads only.
pub fn muse_lock_problem(home: &Path) -> Option<String> {
    let (lock, stale) = muse_lock_stale(home)?;
    let first = stale.first()?;
    Some(format!(
        "Muse's skill lock {} does not hold {} installed C3 skill file(s) (first: {first}) - c3 doctor --fix installs the skill again with `muse skills install <path> --force`",
        lock.display(),
        stale.len()
    ))
}

/// Install the skills [`muse_lock_problem`] names again, by Muse itself (`muse skills install <path>
/// --scope user --force`; the lock is Muse's and never edited): `(installed, (skill, why not))`. The
/// path is the source the lock names when it holds the same files as the installed skill, else the
/// installed folder itself (measured on Muse Code 1.5.5: its files stay, the lock gets their hashes),
/// so what is installed never changes.
pub fn fix_muse_lock(home: &Path) -> (Vec<String>, Vec<(String, String)>) {
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    let Some((lock, stale)) = muse_lock_stale(home) else {
        return (done, failed);
    };
    let mut names: Vec<&str> = stale.iter().filter_map(|s| s.split('/').next()).collect();
    names.dedup();
    if names.is_empty() {
        return (done, failed);
    }
    let launcher = match crate::providers::resolve_engine_launcher("muse", "") {
        Ok(Some(l)) => l,
        Ok(None) => {
            failed.push((names.join(", "), "the muse CLI was not found".into()));
            return (done, failed);
        }
        Err(why) => {
            failed.push((names.join(", "), c3_core::one_line(&why)));
            return (done, failed);
        }
    };
    let sources: Value = std::fs::read_to_string(&lock)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    for name in names {
        let installed = home.join(".config/muse/skills").join(name);
        let from = sources["skills"][name]["source"]["path"]
            .as_str()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && same_files(p, &installed))
            .unwrap_or(installed);
        let path = from.to_string_lossy();
        let args = ["skills", "install", &path, "--scope", "user", "--force"];
        let limit = std::time::Duration::from_secs(60);
        match crate::providers::run_with_timeout(&launcher, &args, limit) {
            Some((0, _, _)) => done.push(name.to_string()),
            Some((code, _, err)) => {
                let last = err.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("");
                let why = format!("muse skills install ended with {code}: {last}");
                failed.push((
                    name.to_string(),
                    c3_core::one_line(why.trim_end_matches(": ")),
                ));
            }
            None => failed.push((
                name.to_string(),
                "muse skills install did not start or did not end in 60 s".into(),
            )),
        }
    }
    (done, failed)
}

/// Whether two skill folders hold the same files (one level, as [`muse_lock_problem`] reads them).
fn same_files(a: &Path, b: &Path) -> bool {
    let read = |dir: &Path| {
        let mut out = Vec::new();
        for f in std::fs::read_dir(dir).ok()?.flatten() {
            if !f.path().is_dir() {
                out.push((f.file_name(), std::fs::read(f.path()).ok()?));
            }
        }
        out.sort();
        Some(out)
    };
    read(a).is_some_and(|x| !x.is_empty() && Some(x) == read(b))
}

/// Muse's lock file and the installed C3 skill files (`<skill>/<file>`, sorted) it does not hold.
fn muse_lock_stale(home: &Path) -> Option<(PathBuf, Vec<String>)> {
    let skills = home.join(".config").join("muse").join("skills");
    let lock = skills.join(".muse").join("lock.json");
    let text = std::fs::read_to_string(&lock).ok()?.to_ascii_lowercase();
    let holds_hashes = text
        .split(|c: char| !c.is_ascii_hexdigit())
        .any(|w| w.len() == 64);
    if !holds_hashes {
        return None;
    }
    let mut stale = Vec::new();
    for name in PLUGIN_SKILLS {
        let Ok(files) = std::fs::read_dir(skills.join(name)) else {
            continue;
        };
        for file in files.flatten() {
            let Ok(bytes) = std::fs::read(file.path()) else {
                continue;
            };
            if !text.contains(&c3_core::sha256_hex(&bytes)) {
                stale.push(format!("{name}/{}", file.file_name().to_string_lossy()));
            }
        }
    }
    stale.sort();
    Some((lock, stale))
}

/// The folder `docs/hosts.md` gives Z Code as its marketplace: a copy of C3's `marketplace.json` and,
/// beside it, of the plugin. Z Code takes the plugin's version from that marketplace file.
const ZCODE_MARKET: &str = "C3-zcode-market";

/// A Z Code marketplace copy whose version is not the one of the plugin copy beside it: then
/// `zcode plugins update` says "already up to date" although the plugin is another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleMarket {
    pub file: PathBuf,
    /// The version the marketplace file gives the plugin `c3`.
    pub listed: String,
    /// The version of the plugin copy in the same folder.
    pub plugin: String,
}

/// The stale marketplace copy in `home`, if any. Silent without the folder (C3 knows only the place
/// its documentation names) or when one of the two files names no version. Reads only.
pub fn zcode_market_problem(home: &Path) -> Option<StaleMarket> {
    let market = home.join(ZCODE_MARKET);
    let file = market.join(".claude-plugin").join("marketplace.json");
    let read = |p: &Path| -> Option<Value> {
        let text = std::fs::read_to_string(p).ok()?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    };
    let listed = market_version(&mut read(&file)?)?.as_str()?.to_string();
    let manifest = market.join("plugin/.claude-plugin/plugin.json");
    let plugin = read(&manifest)?["version"].as_str()?.to_string();
    let plain = |v: &str| {
        !v.is_empty()
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".+-".contains(&b))
    };
    (plain(&listed) && plain(&plugin) && listed != plugin).then_some(StaleMarket {
        file,
        listed,
        plugin,
    })
}

/// The version member of the plugin `c3` in a marketplace file.
fn market_version(v: &mut Value) -> Option<&mut Value> {
    v.get_mut("plugins")?
        .as_array_mut()?
        .iter_mut()
        .find(|p| p["name"] == "c3")?
        .get_mut("version")
}

/// Write the plugin copy's version into the marketplace file: that one value, every other byte stays.
pub fn fix_zcode_market(m: &StaleMarket) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(&m.file).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is a link; change the file it leads to".into());
    }
    let text = std::fs::read_to_string(&m.file).map_err(|e| e.to_string())?;
    let parse = |t: &str| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok();
    let mut wanted = parse(&text).ok_or("it is not valid JSON")?;
    *market_version(&mut wanted).ok_or("it names no version for c3")? =
        Value::String(m.plugin.clone());
    let (old, new) = (format!("\"{}\"", m.listed), format!("\"{}\"", m.plugin));
    let edited = text
        .match_indices(&old)
        .map(|(i, _)| format!("{}{new}{}", &text[..i], &text[i + old.len()..]))
        .find(|t| parse(t).as_ref() == Some(&wanted))
        .ok_or("the version was not found in its text")?;
    c3_core::store::write_text_atomic(&m.file, edited.as_bytes()).map_err(|e| e.to_string())
}

/// The task `state.md` files of `.collab/` with a paragraph that waits on the operator's word and asks
/// nothing: the question that is waited on belongs there. Repo-relative, sorted.
pub fn waiting_states(repo_root: &Path) -> Vec<String> {
    let Ok(tasks) = std::fs::read_dir(repo_root.join(".collab")) else {
        return Vec::new();
    };
    let mut out: Vec<String> = tasks
        .flatten()
        .filter_map(|task| {
            let text = std::fs::read_to_string(task.path().join("state.md")).ok()?;
            waits_without_a_question(&text)
                .then(|| format!(".collab/{}/state.md", task.file_name().to_string_lossy()))
        })
        .collect();
    out.sort();
    out
}

fn waits_without_a_question(text: &str) -> bool {
    let text = text
        .replace("\r\n", "\n")
        .replace('\u{2019}', "'")
        .to_lowercase();
    text.split("\n\n").any(|paragraph| {
        let words = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
        let waits = [
            "on the operator's word",
            "for the operator's word",
            "awaits the operator's word",
        ]
        .iter()
        .any(|w| words.contains(w));
        waits && !words.contains('?')
    })
}

/// Resolve the `.c3/snapshots` path (for messages/tests).
pub fn snapshots_dir(repo_root: &Path) -> PathBuf {
    crate::state_dir::path(repo_root).join("snapshots")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_and_rule_detectors() {
        assert!(has_stub_marker("# X\n\n[STUB: fill me]\n"));
        // (0.2.5, S1) the form the templates and rules name counts too, at the start of a line
        assert!(has_stub_marker("# X\n\n[STUB]\n"));
        assert!(has_stub_marker("# X\n\n[STUB] describe the deploy\n"));
        assert!(!has_stub_marker("# X\n\nresolved\n"));
        // prose that mentions the marker is not a stub (a journal entry, a command description)
        assert!(!has_stub_marker(
            "- `c3 doctor` reports leftover `[STUB]` markers\n- 3 manifests still [STUB]\n"
        ));
        assert!(has_stub_marker("# X\n\n  [STUB: indented]\n"));
        assert!(rule_names_eck_tool("call `eck_finish_task` now"));
        assert!(rule_names_eck_tool("use eck_manifest_edit"));
        assert!(!rule_names_eck_tool("call `c3_finish_task` now"));
    }

    #[test]
    fn mcp_registered_recognises_a_c3_mcp_entry() {
        assert!(mcp_registered(
            r#"{"mcpServers":{"c3":{"command":"/abs/c3","args":["mcp"]}}}"#
        ));
        assert!(mcp_registered(
            r#"{"mcpServers":{"whatever":{"command":"C:\\bin\\c3.exe","args":["mcp"]}}}"#
        ));
        // A non-c3 command, or no `mcp` arg, is not a c3 registration.
        assert!(!mcp_registered(
            r#"{"mcpServers":{"eck-core":{"command":"node","args":["x.js"]}}}"#
        ));
        assert!(!mcp_registered(
            r#"{"mcpServers":{"c3":{"command":"/abs/c3","args":["providers"]}}}"#
        ));
        assert!(!mcp_registered("not json"));
    }

    #[test]
    fn eck_core_detectors() {
        assert!(mcp_json_has_eck_core(
            r#"{"mcpServers":{"eck-core":{"command":"node","args":[]}}}"#
        ));
        assert!(!mcp_json_has_eck_core(
            r#"{"mcpServers":{"c3":{"command":"c3","args":["mcp"]}}}"#
        ));
        assert!(config_mentions_eck_core(
            "[mcp_servers.eck-core]\ncommand = \"node\"\n"
        ));
        assert!(!config_mentions_eck_core("[mcp_servers.other]\n"));
    }

    // (0.2.5) The git version is read from `git --version` in every shape git prints it; 2.30 is
    // the oldest that takes `--end-of-options`; a git problem makes the workspace dirty.
    #[test]
    fn the_git_version_is_parsed_and_compared_with_2_30() {
        assert_eq!(
            parse_git_version("git version 2.45.1.windows.1\n"),
            Some((2, 45, 1))
        );
        assert_eq!(
            parse_git_version("git version 2.39.3 (Apple Git-145)"),
            Some((2, 39, 3))
        );
        assert_eq!(parse_git_version("git version 2.30"), Some((2, 30, 0)));
        assert_eq!(parse_git_version("git version 2.29.2"), Some((2, 29, 2)));
        assert_eq!(parse_git_version("hello"), None);
        assert_eq!(parse_git_version("git version x"), None);
        assert!((2, 29) < MIN_GIT && (2, 30) >= MIN_GIT && (3, 0) >= MIN_GIT);
        let r = DoctorReport {
            mcp_registered: true,
            git_problem: Some("git 2.29.2 is installed; C3 needs git 2.30 or later".into()),
            ..DoctorReport::default()
        };
        assert!(!r.is_clean());
    }

    #[test]
    fn report_is_clean_only_when_all_good() {
        let mut r = DoctorReport {
            mcp_registered: true,
            snapshot_count: 3,
            snapshot_bytes: 9000,
            ..DoctorReport::default()
        };
        assert!(r.is_clean(), "snapshots alone must not make it dirty");
        r.stub_files.push(".c3/ROADMAP.md".into());
        assert!(!r.is_clean());
        r.stub_files.clear();
        r.mcp_registered = false;
        assert!(!r.is_clean());
        r.mcp_registered = true;
        assert!(r.is_clean());
        // A pinned agent model makes the workspace dirty.
        r.pinned_agents.push(PinnedAgent {
            file: ".claude/agents/opus-worker.md".into(),
            model: "claude-opus-4-8".into(),
            alias: "opus".into(),
        });
        assert!(!r.is_clean());
    }

    #[test]
    fn agent_model_reads_the_frontmatter_value() {
        assert_eq!(
            agent_model("---\nname: x\nmodel: opus\n---\nbody\n").as_deref(),
            Some("opus")
        );
        // Quoted value.
        assert_eq!(
            agent_model("---\nmodel: \"claude-opus-4-8\"\n---\n").as_deref(),
            Some("claude-opus-4-8")
        );
        // No model line.
        assert_eq!(agent_model("---\nname: x\n---\nbody\n"), None);
        // No frontmatter at all.
        assert_eq!(agent_model("# just prose\nmodel: opus\n"), None);
        // An indented `model:` inside a block scalar is NOT the frontmatter key.
        assert_eq!(
            agent_model("---\ndescription: >\n  model: not this\nname: x\n---\n"),
            None
        );
    }

    #[test]
    fn pinned_agent_model_accepts_aliases_and_flags_ids() {
        // Aliases, inherit and a missing line are fine.
        assert_eq!(pinned_agent_model("---\nmodel: opus\n---\n"), None);
        assert_eq!(pinned_agent_model("---\nmodel: sonnet\n---\n"), None);
        assert_eq!(pinned_agent_model("---\nmodel: haiku\n---\n"), None);
        assert_eq!(pinned_agent_model("---\nmodel: fable\n---\n"), None);
        assert_eq!(pinned_agent_model("---\nmodel: inherit\n---\n"), None);
        assert_eq!(pinned_agent_model("---\nname: x\n---\n"), None);
        // A concrete id is flagged, with the alias derived from the family.
        assert_eq!(
            pinned_agent_model("---\nmodel: claude-opus-4-8\n---\n"),
            Some(("claude-opus-4-8".into(), "opus".into()))
        );
        assert_eq!(
            pinned_agent_model("---\nmodel: claude-sonnet-5\n---\n"),
            Some(("claude-sonnet-5".into(), "sonnet".into()))
        );
        // An id that names no known family -> no alias suggested.
        assert_eq!(
            pinned_agent_model("---\nmodel: claude-3-opus-20240229\n---\n"),
            Some(("claude-3-opus-20240229".into(), String::new()))
        );
    }

    // (0.2.5, F02-3 / F03-4) Only a validated CONCRETE Claude id gets an alias (and so a repair); an
    // alias with a modifier is floating already; a supported modifier stays on the alias.
    #[test]
    fn only_a_validated_concrete_claude_id_gets_an_alias() {
        // floating already: an alias with the 1M-context modifier
        assert_eq!(pinned_agent_model("---\nmodel: opus[1m]\n---\n"), None);
        assert_eq!(pinned_agent_model("---\nmodel: sonnet[1M]\n---\n"), None);
        // a concrete id with the modifier keeps it on the alias
        assert_eq!(
            pinned_agent_model("---\nmodel: claude-opus-4-8[1m]\n---\n"),
            Some(("claude-opus-4-8[1m]".into(), "opus[1m]".into()))
        );
        // the published shape of a model newer than the table
        assert_eq!(
            pinned_agent_model("---\nmodel: claude-haiku-6-1\n---\n"),
            Some(("claude-haiku-6-1".into(), "haiku".into()))
        );
        // custom or unvalidated values: reported as a pin, never given an alias
        for v in [
            "claude-opus-foo",
            "claude-opus-4-8-custom",
            "CLAUDE-OPUS-4-8",
            "Opus",
            "glm-5.3",
            "claude-opus-4-8[2m]",
        ] {
            assert_eq!(
                pinned_agent_model(&format!("---\nmodel: {v}\n---\n")),
                Some((v.to_string(), String::new())),
                "{v}"
            );
        }
        assert_eq!(concrete_claude_alias("opus"), None);
        assert_eq!(
            concrete_claude_alias("claude-sonnet-5-5"),
            Some("sonnet".into())
        );
    }

    // (0.2.5, F03-4) Doctor and repair read the key by ONE rule: `model :` counts, an indented key
    // does not, `model:x` is no key; the value span excludes the quotes and a trailing comment.
    #[test]
    fn the_frontmatter_model_key_and_value_span() {
        let m = |s: &str| frontmatter_model(s).map(|l| (l.value.clone(), s[l.span].to_string()));
        assert_eq!(
            m("---\nmodel : claude-opus-4-8\n---\n"),
            Some(("claude-opus-4-8".into(), "claude-opus-4-8".into()))
        );
        assert_eq!(
            m("---\nmodel:\tclaude-opus-4-8   # pinned on purpose\n---\n"),
            Some(("claude-opus-4-8".into(), "claude-opus-4-8".into()))
        );
        assert_eq!(
            m("---\nmodel: \"claude-opus-4-8\" # q\n---\n"),
            Some(("claude-opus-4-8".into(), "claude-opus-4-8".into()))
        );
        assert_eq!(
            m("---\nmodel: 'claude-opus-4-8'\n---\n"),
            Some(("claude-opus-4-8".into(), "claude-opus-4-8".into()))
        );
        assert_eq!(
            m("---\nmodel:\n---\n"),
            Some((String::new(), String::new()))
        );
        assert_eq!(
            m("---\nmodel: # only a comment\n---\n"),
            Some((String::new(), String::new()))
        );
        // not the key
        assert_eq!(m("---\n  model: claude-opus-4-8\n---\n"), None);
        assert_eq!(m("---\nmodel:claude-opus-4-8\n---\n"), None);
        assert_eq!(m("---\nmodels: x\n---\n"), None);
        assert_eq!(m("---\nmodel: \"unterminated\n---\n"), None);
        assert_eq!(m("---\nname: x\n---\nmodel: claude-opus-4-8\n"), None);
        // a `#` inside a plain scalar (not after white space) is part of it
        assert_eq!(
            m("---\nmodel: a#b\n---\n"),
            Some(("a#b".into(), "a#b".into()))
        );
        // the doctor's report reads the same key
        assert_eq!(
            pinned_agent_model("---\nmodel : claude-opus-4-8 # c\n---\n"),
            Some(("claude-opus-4-8".into(), "opus".into()))
        );
        assert_eq!(
            pinned_agent_model("---\nmodel:claude-opus-4-8\n---\n"),
            None
        );
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("c3-doctor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const ECK_FETCH: &str = "---\nname: eck-fetch\ndescription: Fetches specific source code files from an external repository using glob patterns.\nwhenToUse: Use this after running eck-scout when you need to see the exact implementation of specific files.\narguments:\n  - name: path\n    description: Path to the external repository.\n  - name: glob\n    description: Glob pattern matching the files (e.g., \"**/api.ts\").\ndisable-model-invocation: false\n---\n# Fetch Protocol\nTo fetch files, I will execute:\n```bash\ncd ${path} && eck-snapshot fetch \"${glob}\"\n```\n";

    #[test]
    fn only_a_shipped_eck_skill_is_removed() {
        let root = scratch("eck");
        put(
            &root,
            ".agents/skills/eck-fetch/SKILL.md",
            &ECK_FETCH.replace('\n', "\r\n"),
        );
        put(&root, ".agents/skills/eck-scout/SKILL.md", "my own words\n");
        put(&root, ".agents/skills/other/SKILL.md", "x\n");
        let found = eck_skills(&root);
        let shipped: Vec<bool> = found.iter().map(|s| s.shipped).collect();
        assert_eq!(shipped, [true, false], "{found:?}");
        let (removed, failed) = remove_eck_skills(&root);
        assert_eq!(
            (removed, failed),
            (vec![".agents/skills/eck-fetch".to_string()], vec![])
        );
        assert!(!root.join(".agents/skills/eck-fetch").exists());
        assert!(root.join(".agents/skills/eck-scout/SKILL.md").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_muse_lock_that_lost_a_file_is_named() {
        let home = scratch("muse");
        assert_eq!(muse_lock_problem(&home), None);
        put(&home, ".config/muse/skills/consult/SKILL.md", "new\n");
        put(&home, ".config/muse/skills/consult/reference.md", "ref\n");
        let lock = ".config/muse/skills/.muse/lock.json";
        put(&home, lock, "{\"v\":1}");
        assert_eq!(muse_lock_problem(&home), None, "no hashes: an unknown form");
        let hash = |t: &str| c3_core::sha256_hex(t.as_bytes());
        put(
            &home,
            lock,
            &format!("[\"{}\",\"{}\"]", hash("old\n"), hash("ref\n")),
        );
        let line = muse_lock_problem(&home).unwrap();
        assert!(
            line.contains("1 installed C3 skill file(s) (first: consult/SKILL.md)"),
            "{line}"
        );
        put(
            &home,
            lock,
            &format!("[\"{}\",\"{}\"]", hash("new\n"), hash("ref\n")),
        );
        assert_eq!(muse_lock_problem(&home), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_zcode_marketplace_copy_with_another_version_is_named_and_mended() {
        let home = scratch("market");
        assert_eq!(zcode_market_problem(&home), None);
        let market = "C3-zcode-market/.claude-plugin/marketplace.json";
        // the same version stands elsewhere in the file first, and a second plugin has one too
        let text = concat!(
            "{\n  \"name\": \"c3\",\n  \"metadata\": { \"version\": \"0.2.26\" },\n  \"plugins\": [\n",
            "    { \"name\": \"other\", \"version\": \"0.2.26\" },\n",
            "    { \"version\": \"0.2.26\", \"name\": \"c3\", \"source\": \"./plugin\" }\n  ]\n}\n"
        );
        put(&home, market, text);
        assert_eq!(zcode_market_problem(&home), None, "no plugin copy");
        put(&home, market, "[1]");
        assert_eq!(zcode_market_problem(&home), None, "another form");
        put(&home, market, text);
        let manifest = "C3-zcode-market/plugin/.claude-plugin/plugin.json";
        put(&home, manifest, "{\"name\":\"c3\",\"version\":\"0.2.26\"}");
        assert_eq!(zcode_market_problem(&home), None);
        put(&home, manifest, "{\"name\":\"c3\",\"version\":\"0.4.0\"}");
        let m = zcode_market_problem(&home).unwrap();
        assert_eq!((m.listed.as_str(), m.plugin.as_str()), ("0.2.26", "0.4.0"));
        fix_zcode_market(&m).unwrap();
        let after = std::fs::read_to_string(home.join(market)).unwrap();
        assert_eq!(
            after,
            text.replace(
                "{ \"version\": \"0.2.26\", \"name\"",
                "{ \"version\": \"0.4.0\", \"name\""
            )
        );
        assert_eq!(zcode_market_problem(&home), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_state_that_waits_without_a_question_is_named() {
        let root = scratch("waits");
        put(
            &root,
            ".collab/a/state.md",
            "# a\n\nBuilding starts on the operator\u{2019}s\nword.\n",
        );
        put(
            &root,
            ".collab/b/state.md",
            "Waits for the operator's word: ship it today?\n",
        );
        put(
            &root,
            ".collab/c/state.md",
            "The operator's word was given.\n",
        );
        assert_eq!(waiting_states(&root), [".collab/a/state.md"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
