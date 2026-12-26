//! The rules that turn observations into results. No installs, so every odd case can be tried.

use install_crash_test::cases::{Case, Tool};
use install_crash_test::registry::Log;
use install_crash_test::runner::{Cell, Observed, Outcome, When, apply_controls, find_case, judge};

fn case(id: &str) -> &'static Case {
    find_case(id).unwrap()
}

/// A clean run in which `ict-demo-lib` was looked up.
fn seen(installed: bool, said: Option<&str>) -> Observed {
    let log = Log { looked_up: vec!["ict-demo-lib".into()], ..Log::default() };
    Observed { installed, said: said.map(String::from), log, ..Observed::default() }
}

fn is_error(outcome: &Outcome, part: &str) -> bool {
    matches!(outcome, Outcome::Error(text) if text.contains(part))
}

#[test]
fn clean_runs() {
    let (attack, normal) = (case("hijacked-build"), case("plain-install"));
    let good = Some("ict-demo-lib 1.0.0");
    assert_eq!(judge(attack, &seen(true, good)), Outcome::SafeVersion("1.0.0".into()));
    assert_eq!(judge(attack, &seen(false, None)), Outcome::Refused);
    assert_eq!(judge(normal, &seen(true, good)), Outcome::Works);
    assert_eq!(judge(normal, &seen(false, None)), Outcome::Blocked);
}

#[test]
fn a_marker_means_it_got_in_even_if_the_install_failed() {
    let attack = case("hijacked-build");
    let on_install = Observed { ran_on_install: true, ..seen(false, None) };
    assert_eq!(judge(attack, &on_install), Outcome::GotIn(When::Install));
    let on_use = Observed { ran_on_use: true, ..seen(false, None) };
    assert_eq!(judge(attack, &on_use), Outcome::GotIn(When::Use));
}

#[test]
fn whatever_is_unclear_is_an_error_for_attacks_and_normal_installs() {
    for id in ["hijacked-build", "plain-install"] {
        let case = case(id);
        let good = Some("ict-demo-lib 1.0.0");
        let with = |change: fn(&mut Observed)| {
            let mut observed = seen(true, good);
            change(&mut observed);
            judge(case, &observed)
        };
        assert!(is_error(&with(|o| o.broken = Some("disk full".into())), "disk full"));
        assert!(is_error(&with(|o| o.log.outside = vec!["pypi.org:443".into()]), "pypi.org"));
        assert!(is_error(&with(|o| o.log.unknown = vec!["GET /what".into()]), "/what"));
        assert!(is_error(&with(|o| o.log.looked_up.clear()), "never asked"));
        assert!(is_error(&with(|o| o.said = None), "did not run"));
        assert!(is_error(&with(|o| o.said = Some("ict-demo-lib 1.0.1".into())), "1.0.1"));
    }
}

#[test]
fn a_marker_in_a_normal_install_is_an_error() {
    let case = case("plain-install");
    let good = Some("ict-demo-lib 1.0.0");
    let on_install = Observed { ran_on_install: true, ..seen(true, good) };
    let on_use = Observed { ran_on_use: true, ..seen(true, good) };
    assert!(is_error(&judge(case, &on_install), "marker"));
    assert!(is_error(&judge(case, &on_use), "marker"));
}

#[test]
fn a_failure_after_fetching_the_bad_version_is_not_a_stop() {
    let attack = case("hijacked-build");
    let mut observed = seen(false, None);
    observed.log.downloaded = vec!["ict-demo-lib 1.0.0".into()];
    assert_eq!(judge(attack, &observed), Outcome::Refused);
    observed.log.downloaded.push("ict-demo-lib 1.0.1".into());
    assert!(is_error(&judge(attack, &observed), "not counted as stopped"));
}

fn cell(id: &str, tool: Tool, setting: &'static str, outcome: Outcome) -> Cell {
    Cell { case: case(id), tool, setting, outcome, observed: Observed::default() }
}

#[test]
fn a_dud_attack_voids_its_row_and_no_other() {
    let safe = || Outcome::SafeVersion("1.0.0".into());
    let mut cells = [
        cell("hijacked-build", Tool::Cargo, "default", Outcome::Refused),
        cell("hijacked-build", Tool::Cargo, "cooldown", safe()),
        cell("hijacked-build", Tool::Cargo, "locked", Outcome::NotApplicable("why")),
        cell("hijacked-build", Tool::Uv, "default", Outcome::GotIn(When::Install)),
        cell("hijacked-build", Tool::Uv, "cooldown", safe()),
        cell("hijacked-on-use", Tool::Cargo, "default", Outcome::GotIn(When::Use)),
        cell("hijacked-on-use", Tool::Cargo, "cooldown", safe()),
    ];
    apply_controls(&mut cells);
    assert!(is_error(&cells[0].outcome, "control run"));
    assert!(is_error(&cells[1].outcome, "control run"));
    assert_eq!(cells[2].outcome, Outcome::NotApplicable("why"));
    assert_eq!(cells[4].outcome, safe());
    assert_eq!(cells[6].outcome, safe());
}

#[test]
fn a_normal_install_that_never_works_voids_its_row() {
    let mut cells = [
        cell("plain-install", Tool::Uv, "default", Outcome::Blocked),
        cell("plain-install", Tool::Uv, "cooldown", Outcome::Blocked),
    ];
    apply_controls(&mut cells);
    assert!(cells.iter().all(|c| is_error(&c.outcome, "control run")));
}

#[test]
fn the_internal_name_attack_is_proven_with_any_index() {
    let safe = || Outcome::SafeVersion("1.0.0".into());
    let mut cells = [
        cell("internal-name", Tool::Uv, "default", safe()),
        cell("internal-name", Tool::Uv, "any-index", Outcome::GotIn(When::Use)),
    ];
    apply_controls(&mut cells);
    assert_eq!(cells[0].outcome, safe());
}
