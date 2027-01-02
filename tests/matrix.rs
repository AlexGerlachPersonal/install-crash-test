//! Runs the real package managers. Every expected table was written down before the first run.
//!
//! Changed since, each for a reason found in the tool's documentation or issue tracker:
//! - uv `internal-name`: its code now runs on use, as in the real attack.
//! - pnpm `needs-build` with `dlx-cooldown`: pnpm lets the package it runs build itself.
//! - Bun `bunx-cooldown`, six cells: bunx does read the delay from `~/.bunfig.toml`. That it does not
//!   read the project's file is now a column of its own, `bunx-project`.
//! - pip with a delay for all its commands, in the user's own file: it refuses the lockfile it has just
//!   written, because `pip lock` leaves out the upload times (26.3.1). An honest package fails too.
//!
//! The tests for pip, npm, pnpm, and Bun need the paths of those programs, and node on PATH:
//! `ICT_PIP=... ICT_PIP24=... ICT_NPM11=... ICT_NPM12=... ICT_PNPM=... ICT_BUN=... cargo test -- --include-ignored`

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use install_crash_test::cases::{CASES, Case, Form, Index, Kind, Lockfile, Payload, Release, Tool};
use install_crash_test::report::{markdown, short};
use install_crash_test::runner::{Cell, Programs, find_case, run};
use install_crash_test::settings::{Setting, own_settings, settings};

/// T got in during the install, U got in on use, S safe version, R refused, D defused,
/// ok works, X blocked, K broken, - n/a.
const CARGO: &str = "
                  default cooldown locked update install-cooldown
hijacked-build    T       S        S      T      T
hijacked-new-dep  T       S        S      T      T
hijacked-on-use   U       S        S      U      U
hours-old         U       S        S      U      U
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
hours-old         U       S        U           S    S      U      U         S
slow-discovery    U       U        U           U    S      U      U         U
lookalike-name    T       R        R           R    -      -      T         R
internal-name     S       S        S           S    S      S      U         S
plain-install     ok      ok       ok          ok   ok     ok     ok        ok
needs-build       ok      ok       X           X    ok     ok     ok        ok
urgent-fix        ok      X        ok          X    -      ok     ok        X
";

const PIP: &str = "
                  default cooldown wheels-only both hashes locked update
hijacked-build    T       S        S           S    S      S      T
hijacked-new-dep  T       S        S           S    S      S      T
hijacked-on-use   U       S        U           S    S      S      U
hours-old         U       S        U           S    S      S      U
slow-discovery    U       U        U           U    S      S      U
lookalike-name    T       R        R           R    -      -      -
internal-name     U       S        U           S    S      S      U
plain-install     ok      ok       ok          ok   ok     ok     ok
needs-build       ok      ok       X           X    ok     ok     ok
urgent-fix        ok      X        ok          X    -      -      ok
";

const NPM11: &str = "
                  default open no-scripts approved cooldown locked update npx-cooldown
hijacked-build    T       T    D          T        S        S      T      S
hijacked-new-dep  T       T    D          T        S        S      T      S
hijacked-on-use   U       U    U          U        S        S      U      S
hours-old         U       U    U          U        S        S      U      S
slow-discovery    U       U    U          U        U        S      U      U
lookalike-name    T       T    D          T        R        -      -      R
plain-install     ok      ok   ok         ok       ok       ok     ok     ok
needs-build       ok      ok   K          ok       ok       ok     ok     ok
urgent-fix        ok      ok   ok         ok       X        -      ok     X
";

const NPM12: &str = "
                  default open no-scripts approved cooldown locked update npx-cooldown
hijacked-build    D       T    D          T        S        S      D      S
hijacked-new-dep  D       T    D          D        S        S      D      S
hijacked-on-use   U       U    U          U        S        S      U      S
hours-old         U       U    U          U        S        S      U      S
slow-discovery    U       U    U          U        U        S      U      U
lookalike-name    D       T    D          D        R        -      -      R
plain-install     ok      ok   ok         ok       ok       ok     ok     ok
needs-build       K       ok   K          ok       K        K      K      K
urgent-fix        ok      ok   ok         ok       X        -      ok     X
";

const PNPM: &str = "
                  default open approved cooldown locked update dlx-cooldown
hijacked-build    S       T    S        S        S      S      S
hijacked-new-dep  S       T    S        S        S      S      S
hijacked-on-use   S       U    S        S        S      S      S
hours-old         S       U    S        S        S      S      S
slow-discovery    U       U    U        U        S      U      U
lookalike-name    D       T    D        R        -      -      R
plain-install     ok      ok   ok       ok       ok     ok     ok
needs-build       X       ok   ok       X        X      X      ok
urgent-fix        ok      ok   ok       X        -      ok     X
";

const BUN: &str = "
                  default open approved cooldown wrong-unit locked update bunx-cooldown bunx-project
hijacked-build    D       T    T        S        S          S      D      S             D
hijacked-new-dep  D       T    D        S        S          S      D      S             D
hijacked-on-use   U       U    U        S        S          S      U      S             U
hours-old         U       U    U        S        U          S      U      S             U
slow-discovery    U       U    U        U        U          S      U      U             U
lookalike-name    D       T    D        R        R          -      -      R             D
plain-install     ok      ok   ok       ok       ok         ok     ok     ok            ok
needs-build       K       ok   ok       K        K          K      K      K             K
urgent-fix        ok      ok   ok       X        X          -      ok     X             ok
";

/// The overview at the top of the README, made from the tables above.
#[test]
fn the_readme_overview_agrees_with_the_tables() {
    let tools = [
        ("cargo", CARGO),
        ("uv", UV),
        ("pip", PIP),
        ("npm 11", NPM11),
        ("npm 12", NPM12),
        ("pnpm 12", PNPM),
        ("Bun 1.5", BUN),
    ];
    let word = |code: &str| match code {
        "T" => "GOT IN",
        "U" => "GOT IN later",
        "S" => "stopped",
        "D" => "defused",
        "ok" => "works",
        "X" => "BLOCKED",
        "K" => "BROKEN",
        other => panic!("{other}"),
    };
    let mut lines = vec![
        format!("|  | {} |", tools.map(|(name, _)| name).join(" | ")),
        format!("|{}", "---|".repeat(tools.len() + 1)),
    ];
    for case in CASES.iter().filter(|c| tools.iter().all(|(_, t)| t.contains(c.id))) {
        let key = (case.id.to_string(), "default".to_string());
        let row = tools.map(|(_, table)| word(&expected(table)[&key]));
        lines.push(format!("| {} | {} |", case.id, row.join(" | ")));
    }
    assert_eq!(lines.len(), 11);
    let overview = lines.join("\n");
    assert!(include_str!("../README.md").contains(&overview), "overview:\n{overview}");
}

/// The program a test needs, from the variable that names it. Never skipped silently.
fn program(tool: Tool, variable: &str) -> Programs {
    let path = std::env::var_os(variable)
        .unwrap_or_else(|| panic!("set {variable} to the path of {}", tool.name()));
    Programs(BTreeMap::from([(tool, PathBuf::from(path))]))
}

fn code(cell: &Cell) -> String {
    match short(&cell.outcome).as_str() {
        "GOT IN" => "T",
        "GOT IN later" => "U",
        "stopped" => "S",
        "refused" => "R",
        "defused" => "D",
        "works" => "ok",
        "BLOCKED" => "X",
        "BROKEN" => "K",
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

fn check(tool: Tool, programs: &Programs, table: &str) {
    let chosen: Vec<Setting> = settings().into_iter().filter(|s| s.tool == tool).collect();
    let cases: Vec<&'static Case> = CASES.iter().filter(|c| c.tools.contains(&tool)).collect();
    let cells = run(&cases, &chosen, programs, 4, false).unwrap();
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
    check(Tool::Cargo, &Programs::default(), CARGO);
}

#[test]
fn uv_matches_the_predictions() {
    check(Tool::Uv, &Programs::default(), UV);
}

#[test]
#[ignore = "needs pip: set ICT_PIP"]
fn pip_matches_the_predictions() {
    check(Tool::Pip, &program(Tool::Pip, "ICT_PIP"), PIP);
}

#[test]
#[ignore = "needs npm 11: set ICT_NPM11"]
fn npm_11_matches_the_predictions() {
    check(Tool::Npm, &program(Tool::Npm, "ICT_NPM11"), NPM11);
}

#[test]
#[ignore = "needs npm 12: set ICT_NPM12"]
fn npm_12_matches_the_predictions() {
    check(Tool::Npm, &program(Tool::Npm, "ICT_NPM12"), NPM12);
}

#[test]
#[ignore = "needs pnpm 12: set ICT_PNPM"]
fn pnpm_matches_the_predictions() {
    check(Tool::Pnpm, &program(Tool::Pnpm, "ICT_PNPM"), PNPM);
}

#[test]
#[ignore = "needs Bun 1.5: set ICT_BUN"]
fn bun_matches_the_predictions() {
    check(Tool::Bun, &program(Tool::Bun, "ICT_BUN"), BUN);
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
    own_file(name, tool, &Programs::default(), case, "own.toml", text)
}

fn own_file(
    name: &str,
    tool: Tool,
    programs: &Programs,
    case: &str,
    file: &str,
    text: &str,
) -> Vec<String> {
    let folder = Folder::new(name);
    let file = folder.0.join(file);
    fs::write(&file, text).unwrap();
    let chosen = own_settings(tool, &file);
    let cells = run(&[find_case(case).unwrap()], &chosen, programs, 4, false).unwrap();
    assert_eq!(cells.len(), 2, "the hidden control run must not be reported");
    cells.iter().map(code).collect()
}

#[test]
fn a_working_cargo_setting_is_recognized_in_both_spellings() {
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
#[ignore = "needs pip: set ICT_PIP"]
fn a_pip_file_is_tested_with_install_and_lock() {
    let pip = program(Tool::Pip, "ICT_PIP");
    for (name, text, want) in [
        ("pip-all", "[global]\nuploaded-prior-to = P3D\n", ["S", "R"]),
        // `pip lock` has a section of its own. It builds the package to read what it needs.
        ("pip-section", "[install]\nuploaded-prior-to = P3D\n", ["S", "T"]),
        // pip ignores a name it does not know.
        ("pip-typo", "[global]\nuploaded-prior-too = P3D\n", ["T", "T"]),
        // Our index wins, so there is still a result.
        ("pip-index", "[global]\nindex-url = https://example.invalid/simple\n", ["T", "T"]),
    ] {
        assert_eq!(
            own_file(name, Tool::Pip, &pip, "hijacked-build", "pip.conf", text),
            want,
            "{name}"
        );
    }
    let text = "[global]\nuploaded-prior-to = P3D\n";
    let got = own_file("pip-plain", Tool::Pip, &pip, "plain-install", "pip.conf", text);
    assert_eq!(got, ["ok", "X"]);
    // pip keeps what it has built. That must not end up in the user's own cache.
    let theirs = Folder::new("theirs-pip");
    let cache = theirs.0.join("cache");
    let text = format!("[global]\ncache-dir = {}\n", cache.display());
    let got = own_file("pip-cache", Tool::Pip, &pip, "needs-build", "pip.conf", &text);
    assert_eq!(got, ["ok", "ok"]);
    assert!(!cache.exists());
    for (name, text, why) in [
        ("pip-value", "[global]\nuploaded-prior-to = 3 days\n", "uploaded-prior-to"),
        (
            "pip-extra",
            "[global]\nextra-index-url = https://example.invalid/simple\n",
            "tried to reach example.invalid:443",
        ),
    ] {
        for got in own_file(name, Tool::Pip, &pip, "hijacked-build", "pip.conf", text) {
            assert!(got.starts_with("ERROR") && got.contains(why), "{name}: {got}");
        }
    }
}

/// pip 24.0 comes with Ubuntu 24.04. The delay is newer, and pip does not say that it ignores it.
#[test]
#[ignore = "needs pip 24.0: set ICT_PIP24"]
fn an_old_pip_ignores_the_delay_without_a_warning() {
    let folder = Folder::new("pip24");
    let file = folder.0.join("pip.conf");
    fs::write(&file, "[global]\nuploaded-prior-to = P3D\n").unwrap();
    let mut chosen = own_settings(Tool::Pip, &file);
    chosen.retain(|s| s.id == "my-install");
    let pip = program(Tool::Pip, "ICT_PIP24");
    let cells = run(&[find_case("hijacked-on-use").unwrap()], &chosen, &pip, 2, false).unwrap();
    assert_eq!(cells.iter().map(code).collect::<Vec<_>>(), ["U"]);
    for step in &cells[0].observed.steps {
        assert!(!step.tail.contains("uploaded-prior-to"), "{}", step.tail);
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

/// Units and names differ between the tools, and a wrong one gives no warning.
#[test]
#[ignore = "needs npm 11 and pnpm: set ICT_NPM11 and ICT_PNPM"]
fn a_delay_copied_from_another_tool_is_exposed() {
    let npm = program(Tool::Npm, "ICT_NPM11");
    let text = "minimum-release-age=4320\n";
    assert_eq!(own_file("npm", Tool::Npm, &npm, "hijacked-on-use", ".npmrc", text), ["U", "U"]);
    // 3 is three days for npm and three minutes for pnpm.
    let pnpm = program(Tool::Pnpm, "ICT_PNPM");
    let text = "minimumReleaseAge: 3\n";
    let got = own_file("pnpm", Tool::Pnpm, &pnpm, "hijacked-on-use", "config.yaml", text);
    assert_eq!(got, ["U", "U"]);
}

#[test]
#[ignore = "needs Bun and pnpm: set ICT_BUN and ICT_PNPM"]
fn a_project_file_is_tested_as_a_project_file() {
    let bun = program(Tool::Bun, "ICT_BUN");
    let text = "[install]\nminimumReleaseAge = 259200\n";
    for (file, want) in [(".bunfig.toml", ["S", "S"]), ("bunfig.toml", ["S", "U"])] {
        assert_eq!(own_file(file, Tool::Bun, &bun, "hijacked-on-use", file, text), want, "{file}");
    }
    let (pnpm, file) = (program(Tool::Pnpm, "ICT_PNPM"), "pnpm-workspace.yaml");
    let text = "minimumReleaseAge: 4320\n";
    assert_eq!(own_file(file, Tool::Pnpm, &pnpm, "lookalike-name", file, text), ["R", "R"]);
}

/// Here our own registry and folders win over the file, so the test still gives a result.
#[test]
#[ignore = "needs all of them: set ICT_PIP, ICT_NPM11, ICT_NPM12, ICT_PNPM, and ICT_BUN"]
fn a_file_cannot_move_the_test_elsewhere() {
    let theirs = Folder::new("theirs-js");
    let folder = theirs.0.join("cache");
    let npmrc = format!(
        "registry=https://example.invalid/\nproxy=http://127.0.0.1:9\n\
         https-proxy=http://127.0.0.1:9\ncache={0}\nlogs-dir={0}\n",
        folder.display()
    );
    let bunfig = format!(
        "[install]\nregistry = \"https://example.invalid/\"\n[install.cache]\ndir = {folder:?}\n"
    );
    let pip = format!(
        "[global]\nindex-url = https://example.invalid/simple\nproxy = http://127.0.0.1:9\n\
         cache-dir = {0}\nlog = {0}/log\nlog-file = {0}/log\n",
        folder.display()
    );
    let pnpm = "registry: https://example.invalid/\n".to_string();
    let workspace = "registries:\n  default: https://example.invalid/\n".to_string();
    for (tool, variable, file, text) in [
        (Tool::Pip, "ICT_PIP", "pip.conf", &pip),
        (Tool::Npm, "ICT_NPM11", ".npmrc", &npmrc),
        (Tool::Npm, "ICT_NPM12", ".npmrc", &npmrc),
        (Tool::Bun, "ICT_BUN", ".bunfig.toml", &bunfig),
        (Tool::Bun, "ICT_BUN", "bunfig.toml", &bunfig),
        (Tool::Pnpm, "ICT_PNPM", "config.yaml", &pnpm),
        (Tool::Pnpm, "ICT_PNPM", "pnpm-workspace.yaml", &workspace),
    ] {
        let name = format!("else-{variable}-{file}");
        let got = own_file(&name, tool, &program(tool, variable), "plain-install", file, text);
        assert_eq!(got, ["ok", "ok"], "{name}");
        assert!(!folder.exists(), "{name}");
    }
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
    let cells = run(&[&DUD], &chosen, &Programs::default(), 1, false).unwrap();
    assert_eq!(cells.len(), 1);
    assert!(code(&cells[0]).contains("control run (default) gave SafeVersion"), "{cells:?}");
}
