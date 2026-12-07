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
