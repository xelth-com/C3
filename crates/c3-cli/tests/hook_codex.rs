//! Native Codex discovery follows the marketplace entry into the shared plugin package.

use std::path::Path;

use serde_json::Value;

fn read_json(path: &Path) -> Value {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("parsing {}: {e}", path.display()))
}

#[test]
fn codex_marketplace_plugin_registers_shared_skills_and_session_start() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let marketplace = read_json(&repo.join(".claude-plugin/marketplace.json"));
    assert_eq!(marketplace["name"], "c3");
    let entry = marketplace["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "c3")
        .expect("installable c3@c3 entry");
    assert_eq!(entry["source"], "./plugin");
    let plugin = repo.join(entry["source"].as_str().unwrap());
    let manifest = read_json(&plugin.join(".codex-plugin/plugin.json"));
    assert_eq!(manifest["name"], "c3");
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));

    let skills = plugin.join(manifest["skills"].as_str().expect("skills directory"));
    assert_eq!(
        skills.canonicalize().unwrap(),
        plugin.join("skills").canonicalize().unwrap()
    );
    for name in [
        "consult",
        "coordinate",
        "setup-providers",
        "c3-scout",
        "c3-fetch",
    ] {
        assert!(
            skills.join(name).join("SKILL.md").is_file(),
            "missing skill {name}"
        );
    }

    let hooks = read_json(&plugin.join(manifest["hooks"].as_str().expect("native hook file")));
    let groups = hooks["hooks"]["SessionStart"]
        .as_array()
        .expect("SessionStart groups");
    let command = groups
        .iter()
        .flat_map(|group| group["hooks"].as_array().expect("hook commands"))
        .find(|hook| hook["type"] == "command" && hook["command"] == "c3 hook --host codex")
        .expect("Codex SessionStart command");
    assert!(command["timeout"]
        .as_u64()
        .is_some_and(|seconds| seconds > 0));
}

/// Antigravity refuses a skill file over 24,000 bytes, counted as checked out on Windows (CRLF
/// line endings). Count every `.md` file directly inside each `plugin/skills/<name>/` folder
/// (`SKILL.md` and the files beside it: `reference.md`, `engines.md`) that way: the bytes of its
/// LF-normalised text plus one per line. Longer material belongs in another sibling file.
#[test]
fn no_skill_markdown_file_exceeds_the_antigravity_size_limit_counted_with_crlf() {
    const LIMIT: usize = 24_000;
    let skills = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin/skills");
    let mut skill_dirs = 0;
    for entry in std::fs::read_dir(&skills).unwrap_or_else(|e| panic!("{}: {e}", skills.display()))
    {
        let dir = entry.unwrap().path();
        if !dir.join("SKILL.md").is_file() {
            continue;
        }
        skill_dirs += 1;
        for file in std::fs::read_dir(&dir).unwrap() {
            let file = file.unwrap().path();
            if !file.is_file() || file.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let text = std::fs::read_to_string(&file)
                .unwrap_or_else(|e| panic!("reading {}: {e}", file.display()));
            let lf = text.replace("\r\n", "\n");
            let crlf_bytes = lf.replace('\n', "\r\n").len();
            assert!(
                crlf_bytes <= LIMIT,
                "{} is {crlf_bytes} bytes with CRLF line endings, over the {LIMIT}-byte limit: move text into a sibling file",
                file.display()
            );
        }
    }
    assert!(
        skill_dirs >= 5,
        "expected the five shared skills, found {skill_dirs}"
    );
}

/// After a compaction Claude Code is said to put a used skill back cut to 20,000 characters (reported by
/// `obra/superpowers`): what stands beyond is lost to a long session. Every `SKILL.md` stays below; more
/// belongs in a file beside it.
#[test]
fn every_skill_md_survives_a_compaction_whole() {
    const LIMIT: usize = 20_000;
    let skills = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin/skills");
    let mut seen = 0;
    for entry in std::fs::read_dir(&skills).unwrap() {
        let file = entry.unwrap().path().join("SKILL.md");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        seen += 1;
        let chars = text.replace("\r\n", "\n").chars().count();
        assert!(
            chars < LIMIT,
            "{} has {chars} characters, the limit is {LIMIT}",
            file.display()
        );
    }
    assert!(seen >= 5, "expected the five shared skills, found {seen}");
}
