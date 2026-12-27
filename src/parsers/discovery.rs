//! Shared data-directory discovery for parsers.
//!
//! Centralizes environment-variable overrides so each parser doesn't reimplement
//! the "first non-empty env var wins, empty means unset" rule. Confirmed upstream
//! override variables:
//! - Codex: `CODEX_HOME` (root; sessions live under `$CODEX_HOME/sessions`, and
//!   finished ones under `$CODEX_HOME/archived_sessions`)
//! - Claude: `CLAUDE_CONFIG_DIR` (root; projects under `$CLAUDE_CONFIG_DIR/projects`)
//! - Gemini: `GEMINI_CLI_HOME` (home root; data under `$GEMINI_CLI_HOME/.gemini/tmp`
//!   and, from the macOS Seatbelt sandbox, `$GEMINI_CLI_HOME/.cache/.gemini/tmp`)
//! - Qwen: `QWEN_HOME` (root; data under `projects/` and `tmp/`)
//! - Antigravity: `GEMINI_CLI_HOME` for the default root (`$GEMINI_CLI_HOME/.gemini`)
//!   plus toktrack's additive `ANTIGRAVITY_GEMINI_DIRS` OS path list (`:` on Unix,
//!   `;` on Windows), where each entry acts like `~/.gemini`
//! - OpenCode: `OPENCODE_DATA_DIR` (full data dir) / `XDG_DATA_HOME` (base)
//! - PI Agent: `PI_CODING_AGENT_SESSION_DIR` (== `--session-dir`) then `PI_AGENT_DIR`
//! - Grok: `GROK_HOME` (root; sessions under `$GROK_HOME/sessions`)
//! - Cline: `CLINE_SESSION_DATA_DIR` (sessions dir) then `CLINE_DATA_DIR` (data
//!   dir) then `CLINE_DIR` (root; data under `$CLINE_DIR/data`)
//! - omp: `PI_CONFIG_DIR` (config root's name in the home directory) and
//!   `XDG_DATA_HOME` (sessions under `$XDG_DATA_HOME/omp/sessions`, if
//!   `$XDG_DATA_HOME/omp` exists; not on Windows)

use std::path::PathBuf;

/// First usable directory among `env_vars`: the first variable that is set and
/// non-empty. `CODEX_HOME`/`CLAUDE_CONFIG_DIR` may be comma-separated lists, so
/// the first entry is taken. Empty/whitespace values are treated as unset.
pub fn first_env_dir(env_vars: &[&str]) -> Option<PathBuf> {
    for name in env_vars {
        if let Ok(val) = std::env::var(name) {
            let first = val.split(',').next().unwrap_or("").trim();
            if !first.is_empty() {
                return Some(PathBuf::from(first));
            }
        }
    }
    None
}

/// All usable directories from an OS path-list environment variable
/// (`:`-separated on Unix, `;`-separated on Windows). Empty and whitespace-only
/// entries are ignored so blank separators do not turn into empty relative
/// paths; non-empty entries keep internal spaces intact.
pub fn env_dir_list(env_var: &str) -> Vec<PathBuf> {
    let Some(val) = std::env::var_os(env_var) else {
        return Vec::new();
    };
    std::env::split_paths(&val)
        .filter(|p| !p.as_os_str().is_empty() && p.to_str().is_none_or(|s| !s.trim().is_empty()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each test uses a uniquely-named env var to avoid cross-test races
    // (cargo runs tests in parallel; process env is global).
    #[test]
    fn test_returns_none_when_unset() {
        assert_eq!(first_env_dir(&["TOKTRACK_DISCOVERY_UNSET_XYZ"]), None);
    }

    #[test]
    fn test_returns_first_set_var() {
        std::env::set_var("TOKTRACK_DISCOVERY_A1", "/tmp/a1");
        let got = first_env_dir(&["TOKTRACK_DISCOVERY_A1"]);
        std::env::remove_var("TOKTRACK_DISCOVERY_A1");
        assert_eq!(got, Some(PathBuf::from("/tmp/a1")));
    }

    #[test]
    fn test_empty_value_treated_as_unset() {
        std::env::set_var("TOKTRACK_DISCOVERY_EMPTY", "   ");
        let got = first_env_dir(&["TOKTRACK_DISCOVERY_EMPTY"]);
        std::env::remove_var("TOKTRACK_DISCOVERY_EMPTY");
        assert_eq!(got, None);
    }

    #[test]
    fn test_precedence_first_non_empty_wins() {
        std::env::set_var("TOKTRACK_DISCOVERY_P1", "");
        std::env::set_var("TOKTRACK_DISCOVERY_P2", "/tmp/p2");
        let got = first_env_dir(&["TOKTRACK_DISCOVERY_P1", "TOKTRACK_DISCOVERY_P2"]);
        std::env::remove_var("TOKTRACK_DISCOVERY_P1");
        std::env::remove_var("TOKTRACK_DISCOVERY_P2");
        assert_eq!(got, Some(PathBuf::from("/tmp/p2")));
    }

    #[test]
    fn test_comma_list_takes_first_entry() {
        std::env::set_var("TOKTRACK_DISCOVERY_LIST", "/tmp/first,/tmp/second");
        let got = first_env_dir(&["TOKTRACK_DISCOVERY_LIST"]);
        std::env::remove_var("TOKTRACK_DISCOVERY_LIST");
        assert_eq!(got, Some(PathBuf::from("/tmp/first")));
    }

    #[test]
    fn test_env_dir_list_unset_returns_empty() {
        assert!(env_dir_list("TOKTRACK_DISCOVERY_LIST_UNSET_XYZ").is_empty());
    }

    #[test]
    fn test_env_dir_list_splits_os_paths_and_preserves_spaces() {
        let p1 = PathBuf::from("/tmp/dir one");
        let p2 = PathBuf::from("/tmp/dir,two");
        let joined = std::env::join_paths([&p1, &p2]).unwrap();
        std::env::set_var("TOKTRACK_DISCOVERY_MULTI_1", &joined);
        let got = env_dir_list("TOKTRACK_DISCOVERY_MULTI_1");
        std::env::remove_var("TOKTRACK_DISCOVERY_MULTI_1");
        assert_eq!(got, vec![p1, p2]);
    }

    #[test]
    fn test_env_dir_list_skips_empty_and_whitespace_entries() {
        let valid = PathBuf::from("/tmp/valid-root");
        let joined = std::env::join_paths([
            PathBuf::from(""),
            PathBuf::from("   "),
            valid.clone(),
            PathBuf::from(""),
        ])
        .unwrap();
        std::env::set_var("TOKTRACK_DISCOVERY_MULTI_EMPTY", &joined);
        let got = env_dir_list("TOKTRACK_DISCOVERY_MULTI_EMPTY");
        std::env::remove_var("TOKTRACK_DISCOVERY_MULTI_EMPTY");
        assert_eq!(got, vec![valid]);
    }

    #[test]
    fn test_env_dir_list_whitespace_only_returns_empty() {
        std::env::set_var("TOKTRACK_DISCOVERY_MULTI_BLANK", "   ");
        let got = env_dir_list("TOKTRACK_DISCOVERY_MULTI_BLANK");
        std::env::remove_var("TOKTRACK_DISCOVERY_MULTI_BLANK");
        assert!(got.is_empty());
    }
}
