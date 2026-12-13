//! CHANGELOG.md: shown in LiteDock's "What's new" panel and used as the GitHub release notes.
//!
//! Format: `## x.y.z — YYYY-MM-DD` headings, newest first, each followed by `- ` lines.
//! The tests below check that the top entry matches the app version in
//! `src-tauri/Cargo.toml`, so `cargo test -p litedock-core` (the first CI job) fails
//! before a release is built without its CHANGELOG entry.

use serde::Serialize;

/// The repository's CHANGELOG.md, built into the app.
pub const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Entry {
    pub version: String,
    pub date: String,
    pub items: Vec<String>,
}

/// `## 1.2.3 — date` headings followed by `- item` lines.
pub fn parse(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            let (v, d) = h.split_once(['—', '-']).unwrap_or((h, ""));
            out.push(Entry { version: v.trim().trim_start_matches('v').to_string(), date: d.trim().to_string(), items: vec![] });
        } else if let (Some(item), Some(e)) = (line.trim_start().strip_prefix("- "), out.last_mut()) {
            e.items.push(item.trim().to_string());
        }
    }
    out
}

/// True for a `YYYY-MM-DD` date.
pub fn is_date(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// The `version = "…"` line of a Cargo.toml's `[package]` section.
pub fn package_version(cargo_toml: &str) -> Option<&str> {
    let mut in_package = false;
    for line in cargo_toml.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_package = t == "[package]";
            continue;
        }
        if in_package {
            if let Some(rest) = t.strip_prefix("version") {
                let v = rest.trim_start().strip_prefix('=')?.trim().trim_matches('"');
                return Some(v);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app's version: the source of truth for releases (CI publishes `v<version>`).
    const APP_TOML: &str = include_str!("../../src-tauri/Cargo.toml");

    #[test]
    fn parses_headings_and_items() {
        let log = parse("# Changelog\n\nintro\n\n## 1.2.0 — 2026-01-02\n- one\n- two\n\n## v1.1.0 — 2025-12-31\n- old\n");
        assert_eq!(log.len(), 2);
        assert_eq!(log[0], Entry { version: "1.2.0".into(), date: "2026-01-02".into(), items: vec!["one".into(), "two".into()] });
        assert_eq!(log[1].version, "1.1.0");
        assert!(is_date("2026-12-13") && !is_date("13.12.2026") && !is_date("2026-1-1"));
        assert_eq!(package_version("[package]\nname = \"x\"\nversion = \"0.5.1\"\n[dependencies]\nversion = \"9\""), Some("0.5.1"));
    }

    /// A release needs a CHANGELOG entry: `## x.y.z — YYYY-MM-DD` for the version in src-tauri/Cargo.toml.
    #[test]
    fn changelog_has_this_version() {
        let version = package_version(APP_TOML).expect("version in src-tauri/Cargo.toml");
        let log = parse(CHANGELOG);
        assert!(!log.is_empty(), "CHANGELOG.md has no `## x.y.z — date` entries");
        assert_eq!(log[0].version, version, "add a `## {version} — YYYY-MM-DD` entry at the top of CHANGELOG.md");
        for line in CHANGELOG.lines().filter(|l| l.starts_with("## ")) {
            assert!(line.contains(" — "), "CHANGELOG heading {line:?} should read `## x.y.z — YYYY-MM-DD`");
        }
        for e in &log {
            assert!(!e.items.is_empty(), "CHANGELOG entry {} has no `- ` lines", e.version);
            assert!(is_date(&e.date), "bad date {:?} for {} (use YYYY-MM-DD)", e.date, e.version);
        }
        // Versions only go down the file (newest first), and none twice.
        let num = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
        for w in log.windows(2) {
            assert!(num(&w[0].version) > num(&w[1].version), "CHANGELOG: {} should come before {}", w[1].version, w[0].version);
        }
    }
}
