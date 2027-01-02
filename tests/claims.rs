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

/// The download in the README is the file that the release script packs and the workflow publishes.
#[test]
fn the_readme_names_the_release_file() {
    let script = include_str!("../scripts/build-release.sh");
    let name = script.lines().find_map(|l| l.strip_prefix("name=")).unwrap();
    let readme = include_str!("../README.md");
    for command in [
        format!("/releases/latest/download/{name}.tar.gz\n"),
        format!("gh attestation verify {name}.tar.gz --repo"),
        format!("tar -xzf {name}.tar.gz && cd {name}\n"),
    ] {
        assert!(readme.contains(&command), "{command}");
    }
    let workflow = include_str!("../.github/workflows/release.yml");
    assert!(workflow.contains(&format!("FILE: {name}.tar.gz\n")));
    assert!(include_str!("../scripts/check-release.sh").contains(&format!("\nname={name}\n")));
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
