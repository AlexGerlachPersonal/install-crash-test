//! Statements in the documents that a change could make untrue without anyone noticing.

use install_crash_test::cases::{CASES, Kind};
use install_crash_test::settings::settings;

#[test]
fn there_are_no_dependencies() {
    let packages: Vec<&str> =
        include_str!("../Cargo.lock").lines().filter(|l| l.starts_with("name = ")).collect();
    assert_eq!(packages, ["name = \"install-crash-test\""]);
}

#[test]
fn the_changelog_counts_the_cases_and_settings() {
    let attacks = CASES.iter().filter(|c| c.kind == Kind::Attack).count();
    let normal = CASES.len() - attacks;
    let text = include_str!("../CHANGELOG.md");
    for claim in [
        format!(
            "{} cases: {attacks} attack shapes from public reports and {normal} normal",
            CASES.len()
        ),
        format!("{} built-in settings", settings().len()),
    ] {
        assert!(text.contains(&claim), "{claim}");
    }
}

/// Every case and every setting can be looked up in the README, with its source.
#[test]
fn the_readme_explains_every_case_and_setting() {
    let text = include_str!("../README.md");
    for case in CASES {
        assert!(text.contains(&format!("| {} | {}", case.id, case.title)), "{}", case.id);
    }
    for s in settings() {
        let row = format!("| {}: {} | {} ([docs]({})) |", s.tool.name(), s.id, s.title, s.docs);
        assert!(text.contains(&row), "{row}");
    }
}
