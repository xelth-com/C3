//! Security test (wave 27, brief item 1 / KEEP #1): the child-environment scrub removes every
//! host marker from a launched child, and never leaks a VALUE. A test helper (a list of names,
//! NOT a reviewer) is launched through the same scrub the reviewer CLIs and probes use
//! (`c3::engines::scrub_host_markers`); every listed variable is set to a seeded marker and none of
//! the seeds reaches the child. The operator's own kept variables survive.
//!
//! The ledger/handoff/event-log/console never carry a value either: `child_env_scrubbed` stores the
//! NAMES only (`c3_core::host::host_marker_names` + the ledger field), covered by the field-order
//! and byte-identity tests; this test pins the child-process half — the security floor.

use std::process::Command;

/// Every scrubbed name to seed: the exact names plus one witness per wildcard prefix.
fn seeded_names() -> Vec<String> {
    let mut v: Vec<String> = c3_core::host::HOST_MARKER_NAMES
        .iter()
        .map(|s| s.to_string())
        .collect();
    v.push("CODEX_SANDBOX_NETWORK".to_string()); // CODEX_SANDBOX*
    for name in [
        "CODEX_MANAGED_BY_NPM",
        "CODEX_MANAGED_BY_PNPM",
        "BROWSER_USE_ACCESS_EXECUTOR_ID",
        "BROWSER_USE_ACCESS_PIPE_PATH",
        "BROWSER_USE_ACCESS_VERIFYING_IDENTITY",
    ] {
        v.push(name.to_string());
    }
    // (wave 27c, D21) the whole ZCODE_ prefix is scrubbed: the former exact names, the plugin
    // roots, the provider-config / build / process names, and any name a later build adds.
    for z in [
        "ZCODE_PLUGIN_ROOT",
        "ZCODE_PLUGIN_DATA",
        "ZCODE_SESSION_ID",
        "ZCODE_PROJECT_DIR",
        "ZCODE_APP_VERSION",
        "ZCODE_BASE_URL",
        "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE",
        "ZCODE_A_LATER_BUILD_ADDS_THIS",
    ] {
        v.push(z.to_string());
    }
    // (zcode host) more of the same prefix, read in a live Z Code session: its tool shell and
    // its hooks are given them.
    for z in [
        "ZCODE_ENV",
        "ZCODE_RUNTIME_ENV",
        "ZCODE_OFFICIAL_ENDPOINT_TOKEN",
    ] {
        v.push(z.to_string());
    }
    for a in [
        "ANTIGRAVITY_AGENT",
        "ANTIGRAVITY_CONVERSATION_ID",
        "ANTIGRAVITY_LS_ADDRESS",
        "ANTIGRAVITY_CSRF_TOKEN",
        "ANTIGRAVITY_PROJECT_ID",
        "ANTIGRAVITY_TRAJECTORY_ID",
    ] {
        v.push(a.to_string());
    }
    // (Qwen Code host wave) the whole QWEN_CODE_ prefix is scrubbed: the session/agent/prompt
    // ids, the launcher pid, the project dir, the model identity, the managed-npm pins, and any
    // name a later build adds.
    for q in [
        "QWEN_CODE_SESSION_ID",
        "QWEN_CODE_AGENT_ID",
        "QWEN_CODE_PROMPT_ID",
        "QWEN_CODE_LAUNCHER_PID",
        "QWEN_CODE_PROJECT_DIR",
        "QWEN_CODE_MODEL_IDENTITY",
        "QWEN_CODE_MANAGED_NPM_ROOT",
        "QWEN_CODE_PRIVATE_RELAUNCH_ENV_PROVENANCE",
        "QWEN_CODE_A_LATER_BUILD_ADDS_THIS",
    ] {
        v.push(q.to_string());
    }
    v
}

#[test]
#[ignore = "subprocess fixture for the environment scrub test"]
fn list_child_env_names() {
    for (name, _) in std::env::vars_os() {
        println!("env-name {}", name.to_string_lossy());
    }
}

#[test]
fn scrub_removes_every_seeded_marker_and_keeps_the_operators_own() {
    let markers = seeded_names();
    // (zcode host) a Z Code session gives its tool shell, its hooks and a plugin's MCP server the
    // session id and the workspace root under the Claude Code spelling too: both are exact markers
    // (`HOST_MARKER_NAMES`), so both are seeded here whatever else that list holds.
    for name in ["CLAUDE_PROJECT_DIR", "CLAUDE_SESSION_ID"] {
        assert!(
            markers.iter().any(|n| n == name),
            "{name} of a Z Code session must be a seeded marker"
        );
    }
    let kept = [
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_PLUGIN_ROOT",
        "CLAUDE_PLUGIN_DATA",
        "AGY_ACCOUNT",
        "KIMI_API_KEY",
        "KIMI_CODE_HOME",
        "KIMI_PLUGIN_ROOT",
        "KIMI_CODE_TRUST_WORKSPACE",
        "KIMI_VERSION",
        "CODEX_HOME",
        "CODEX_MCP_NODE_PATH",
        "CODEX_CONSULT_COORDINATOR",
        "OPENAI_API_KEY",
        "ALIBABA_API_KEY",
        "MUSE_RELEASE_INFO",
        "META_API_KEY",
        "MODEL_API_KEY",
        // (zcode host) the Z.ai provider's own settings are the operator's: a `ZAI_` name is no
        // hint of a Z Code session and is never swept.
        "ZAI_API_KEY",
        "ZAI_BUSINESS_BASE_URL",
        // (grok host) operator settings and the API key. Session identity is seeded from
        // HOST_MARKER_NAMES; these must not be.
        "GROK_HOME",
        "GROK_PLUGIN_ROOT",
        "GROK_PLUGIN_DATA",
        "GROK_SANDBOX",
        "GROK_AUTH_PATH",
        "GROK_AGENT_DASHBOARD",
        "XAI_API_KEY",
        // (vibe host) the operator's Vibe config overrides, the credential and the log settings.
        // Session identity is seeded from HOST_MARKER_NAMES; these must not be.
        "VIBE_HOME",
        "VIBE_TOKEN_STORE",
        "VIBE_ACTIVE_MODEL",
        "VIBE_STRICT_CONFIG",
        "MISTRAL_API_KEY",
        "LOG_LEVEL",
        "LOG_MAX_BYTES",
    ];
    for name in markers.iter().map(String::as_str).chain(kept) {
        std::env::set_var(name, "seeded");
    }
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "--exact",
        "list_child_env_names",
        "--ignored",
        "--nocapture",
    ]);
    c3::engines::scrub_host_markers(&mut cmd);
    let out = cmd.output().expect("the child lists its environment names");
    assert!(out.status.success());
    let output = String::from_utf8(out.stdout).unwrap();
    let child_names: Vec<_> = output
        .lines()
        .filter_map(|line| line.split_once("env-name ").map(|(_, name)| name))
        .collect();
    let scrubbed = c3_core::host::host_marker_names();
    for name in &markers {
        assert!(
            !child_names.contains(&name.as_str()),
            "child inherited {name}"
        );
        assert!(scrubbed.contains(name), "scrub list omitted {name}");
    }
    for name in kept {
        assert!(child_names.contains(&name), "child lost {name}");
        assert!(
            !scrubbed.iter().any(|s| s == name),
            "scrub list includes {name}"
        );
    }
    for name in markers.iter().map(String::as_str).chain(kept) {
        std::env::remove_var(name);
    }
}
