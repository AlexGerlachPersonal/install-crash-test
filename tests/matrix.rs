//! Runs the real cargo and uv. The expected table was written down before the first run.
//! `internal-name` changed once since: its code now runs on use, as in the real attack.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use install_crash_test::cases::{CASES, Case, Form, Index, Kind, Lockfile, Payload, Release, Tool};
use install_crash_test::report::{markdown, short};
use install_crash_test::runner::{Cell, Setting, find_case, own_settings, run, settings};

/// T got in during the install, U got in on use, S safe version, R refused, ok, X blocked, - n/a.
const CARGO: &str = "
                  default cooldown locked update install-cooldown
hijacked-build    T       S        S      T      T
hijacked-new-dep  T       S        S      T      T
hijacked-on-use   U       S        S      U      U
good-yanked       T       R        S      T      T
slow-discovery    U       U        S      U      U
lookalike-name    T       R        -      -      T
plain-install     ok      ok       ok     ok     ok
needs-build       ok      ok       ok     ok     ok
urgent-fix        ok      X        -      ok     ok
";

const UV: &str = "
                  default cooldown wheels-only both locked update any-index tool-cooldown
hijacked-build    T       S        S           S    S      T      T         S
hijacked-new-dep  T       S        S           S    S      T      T         S
hijacked-on-use   U       S        U           S    S      U      U         S
slow-discovery    U       U        U           U    S      U      U         U
lookalike-name    T       R        R           R    -      -      T         R
internal-name     S       S        S           S    S      S      U         S
plain-install     ok      ok       ok          ok   ok     ok     ok        ok
needs-build       ok      ok       X           X    ok     ok     ok        ok
urgent-fix        ok      X        ok          X    -      ok     ok        X
";

fn code(cell: &Cell) -> String {
    match short(&cell.outcome).as_str() {
        "GOT IN" => "T",
        "GOT IN later" => "U",
        "stopped" => "S",
        "refused" => "R",
        "works" => "ok",
        "BLOCKED" => "X",
        "n/a" => "-",
        other => return format!("{other}: {:?}", cell.outcome),
    }
    .to_string()
}

fn expected(table: &str) -> BTreeMap<(String, String), String> {
    let mut lines = table.trim_matches('\n').lines();
    let head: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
    let mut out = BTreeMap::new();
    for line in lines {
        let mut words = line.split_whitespace();
        let case = words.next().unwrap();
        let row: Vec<&str> = words.collect();
        assert_eq!(row.len(), head.len(), "{line}");
        for (setting, want) in head.iter().zip(row) {
            out.insert((case.to_string(), setting.to_string()), want.to_string());
        }
    }
    out
}

fn check(tool: Tool, table: &str) {
    let chosen: Vec<Setting> = settings().into_iter().filter(|s| s.tool == tool).collect();
    let cases: Vec<&'static Case> = CASES.iter().filter(|c| c.tools.contains(&tool)).collect();
    let cells = run(&cases, &chosen, 4, false).unwrap();
    let got: BTreeMap<_, _> =
        cells.iter().map(|c| ((c.case.id.to_string(), c.setting.to_string()), code(c))).collect();
    let want = expected(table);
    assert_eq!(got.len(), cells.len());
    assert_eq!(got.keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>());
    let wrong: Vec<_> = want
        .iter()
        .filter(|(key, value)| got[*key] != **value)
        .map(|(key, value)| format!("{key:?}: expected {value}, got {}", got[key]))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    let readme = include_str!("../README.md");
    let table = markdown(&cells, &chosen, &[]);
    let rows: Vec<&str> = table.lines().filter(|line| line.starts_with('|')).collect();
    assert_eq!(rows.len(), cases.len() + 2);
    assert!(readme.contains(&rows.join("\n")), "README table is out of date:\n{table}");
}

#[test]
fn cargo_matches_the_predictions() {
    check(Tool::Cargo, CARGO);
}

#[test]
fn uv_matches_the_predictions() {
    check(Tool::Uv, UV);
}

/// A folder that is removed again, also when the test fails.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("ict-test-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Results for one configuration file: `[first command, second command]`.
fn own(name: &str, tool: Tool, case: &str, text: &str) -> Vec<String> {
    let folder = Folder::new(name);
    let file = folder.0.join("own.toml");
    fs::write(&file, text).unwrap();
    let cells = run(&[find_case(case).unwrap()], &own_settings(tool, &file), 4, false).unwrap();
    assert_eq!(cells.len(), 2, "the hidden control run must not be reported");
    cells.iter().map(code).collect()
}

#[test]
fn a_working_cargo_setting_is_recognised_in_both_spellings() {
    for (n, text) in [
        "[registry]\nglobal-min-publish-age = \"3 days\"\n",
        "[registries.crates-io]\nmin-publish-age = \"3 days\"\n",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(own(&format!("spelling{n}"), Tool::Cargo, "hijacked-build", text), ["S", "T"]);
    }
}

#[test]
fn a_misspelled_cargo_setting_is_exposed() {
    let text = "[registry]\nglobal-min-publish-ag = \"3 days\"\n";
    assert_eq!(own("typo", Tool::Cargo, "hijacked-build", text), ["T", "T"]);
}

#[test]
fn a_uv_delay_that_is_too_short_is_exposed() {
    let text = "exclude-newer = \"3 minutes\"\n";
    assert_eq!(own("short", Tool::Uv, "hijacked-build", text), ["T", "T"]);
}

#[test]
fn a_uv_delay_for_pip_only_does_not_cover_uv_tool() {
    let text = "[pip]\nexclude-newer = \"3 days\"\n";
    assert_eq!(own("pip", Tool::Uv, "hijacked-build", text), ["S", "T"]);
}

#[test]
fn a_broken_file_is_an_error_and_not_a_stop() {
    for (name, tool, text) in [
        ("broken-uv", Tool::Uv, "exclude-newer = \"soon\"\n"),
        ("broken-cargo", Tool::Cargo, "[registry\n"),
    ] {
        for result in own(name, tool, "hijacked-build", text) {
            assert!(result.starts_with("ERROR") && result.contains("TOML parse"), "{result}");
        }
    }
}

/// `.invalid` can never exist, so this contacts nobody even if the guard fails.
#[test]
fn a_file_that_points_elsewhere_is_an_error_and_nothing_leaves() {
    for (name, tool, text) in [
        ("out-uv", Tool::Uv, "[[index]]\nurl = \"https://example.invalid/simple\"\n"),
        (
            "out-cargo",
            Tool::Cargo,
            "[http]\nproxy = \"http://127.0.0.1:9\"\n[source.crates-io]\nreplace-with = \"corp\"\n\
             [source.corp]\nregistry = \"sparse+https://example.invalid/index/\"\n",
        ),
    ] {
        for result in own(name, tool, "hijacked-build", text) {
            assert!(result.contains("tried to reach example.invalid:443"), "{result}");
        }
    }
}

#[test]
fn build_output_stays_in_the_test_folder() {
    let folder = Folder::new("theirs");
    let theirs = folder.0.join("target");
    let text = format!("[build]\ntarget-dir = {theirs:?}\nbuild-dir = {theirs:?}\n");
    assert_eq!(own("target", Tool::Cargo, "plain-install", &text), ["ok", "ok"]);
    assert!(!theirs.exists());
}

/// An "attack" without any attack code. Every setting would seem to stop it.
static DUD: Case = Case {
    id: "dud",
    kind: Kind::Attack,
    tools: &[Tool::Uv],
    title: "",
    seen_in: "",
    ask: "ict-demo-lib",
    at_least: "1.0.0",
    good: Some("1.0.0"),
    releases: &[Release {
        name: "ict-demo-lib",
        version: "1.0.0",
        age: 9_000,
        form: Form::Ready,
        payload: Payload::None,
        deps: &[],
        index: Index::Public,
        arrives_later: false,
        yanked_later: false,
    }],
    lockfile: Lockfile::Fits,
};

#[test]
fn an_attack_that_does_nothing_gives_errors_and_no_stops() {
    let chosen: Vec<Setting> =
        settings().into_iter().filter(|s| s.tool == Tool::Uv && s.id == "cooldown").collect();
    let cells = run(&[&DUD], &chosen, 1, false).unwrap();
    assert_eq!(cells.len(), 1);
    assert!(code(&cells[0]).contains("control run (default) gave SafeVersion"), "{cells:?}");
}
