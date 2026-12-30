//! (0.3.1) The spelling of `c3 consult`'s flags in the lines a person reads. The messages were taken
//! over from the plugin, which names a parameter `-PanelAll`; the binary takes `--panel-all`, so a
//! copied message ended in a usage error. The files of the ledger keep the plugin's texts.

use std::collections::HashSet;
use std::sync::OnceLock;

/// The long flags `c3 consult` takes.
fn known() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        let cmd = <crate::cli::consult::ConsultArgs as clap::Args>::augment_args(
            clap::Command::new("consult"),
        );
        cmd.get_arguments()
            .filter_map(|a| a.get_long().map(str::to_string))
            .collect()
    })
}

/// `PanelAll` -> `panel-all`.
fn kebab(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// `text` with every `-PascalCase` name of a `c3 consult` flag written as the binary takes it.
/// Unchanged in the plugin-compat run.
pub fn flags(text: &str) -> String {
    if c3_core::spelling::plugin() {
        return text.to_string();
    }
    spell(text)
}

fn spell(text: &str) -> String {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r#"(^|[\s(\[`'"/])-([A-Z][A-Za-z]+)\b"#).unwrap_or_else(|e| panic!("{e}"))
    });
    re.replace_all(text, |c: &regex::Captures| {
        let name = kebab(&c[2]);
        if known().contains(&name) {
            format!("{}--{name}", &c[1])
        } else {
            c[0].to_string()
        }
    })
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::spell;

    #[test]
    fn plugin_names_become_the_binarys_flags() {
        assert_eq!(
            spell("pass -Diff a..b, -PanelAll or -Mode new (-Kick); `-Require none`"),
            "pass --diff a..b, --panel-all or --mode new (--kick); `--require none`"
        );
        // not a flag of the command, an already right one, a word inside another
        for same in [
            "-NoProfile -Command x",
            "--diff-untracked",
            "a-Mode",
            "x -c y",
        ] {
            assert_eq!(spell(same), same);
        }
    }
}
