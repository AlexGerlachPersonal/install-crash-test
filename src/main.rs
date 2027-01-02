use std::path::PathBuf;
use std::process::ExitCode;

use install_crash_test::cases::{ALL, CASES, Case, Kind, Tool};
use install_crash_test::runner::{Outcome, Programs, find_case, run};
use install_crash_test::settings::{Setting, check_own_file, own_settings, settings};
use install_crash_test::{package, report};

const HELP: &str = "\
Crash test for package-install settings: harmless copies of real attack shapes,
served from this machine and installed by your own package managers.

Usage: install-crash-test [run] [options]
       install-crash-test list

Options:
  --tool NAME           Test only this tool: cargo, uv, pip, npm, pnpm, or bun
                        (repeatable).
                        Default: every one of them that is installed
  --program NAME=PATH   Use this copy of a tool instead of the one on PATH (repeatable)
  --case ID             Test only this case (repeatable)
  --setting ID          Test only this setting (repeatable)
  --cargo-config FILE   Test your own config file instead of the built-in settings.
                        Also --uv-config, --pip-config, --npm-config (.npmrc), --pnpm-config
                        (config.yaml or pnpm-workspace.yaml) and --bun-config
                        (.bunfig.toml for your home folder, bunfig.toml for a project)
  --require ID          Exit with 1 unless every tested setting handles this case (repeatable)
  --format text|markdown|json
  --details             Also show every command and what it did
  --jobs N              Installs at the same time (default: up to 4)
  --keep                Keep the temporary folder
  -h, --help            Show this help
  -V, --version         Show the version

Exit codes: 0 the test ran, 1 a --require was not met, 2 the test itself failed.
";

#[derive(Default)]
struct Options {
    list: bool,
    tools: Vec<Tool>,
    cases: Vec<&'static Case>,
    settings: Vec<String>,
    files: Vec<(Tool, PathBuf)>,
    programs: Programs,
    require: Vec<&'static Case>,
    format: Option<String>,
    details: bool,
    jobs: Option<usize>,
    keep: bool,
}

fn tool(name: &str) -> Result<Tool, String> {
    Tool::from_name(name)
        .ok_or(format!("no tool called {name}; use cargo, uv, pip, npm, pnpm, or bun"))
}

fn parse(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut args = args.peekable();
    match args.peek().map(String::as_str) {
        Some("run") => drop(args.next()),
        Some("list") => {
            options.list = true;
            args.next();
        }
        _ => {}
    }
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        let case = |id: String| find_case(&id).ok_or(format!("no case called {id}; see `list`"));
        match flag.as_str() {
            "-h" | "--help" => return Ok(None),
            "--details" => options.details = true,
            "--keep" => options.keep = true,
            "--case" => options.cases.push(case(value()?)?),
            "--require" => options.require.push(case(value()?)?),
            "--setting" => options.settings.push(value()?),
            "--tool" => options.tools.push(tool(&value()?)?),
            "--program" => {
                let given = value()?;
                let (name, path) =
                    given.split_once('=').ok_or("--program needs NAME=PATH, like npm=/opt/npm")?;
                // Not `canonicalize`: rustup's cargo is a link that must keep its name.
                let full = std::path::absolute(path).ok().filter(|p| p.is_file());
                let full = full.ok_or(format!("--program {name}: there is no file {path}"))?;
                options.programs.0.insert(tool(name)?, full);
            }
            "--cargo-config" | "--uv-config" | "--pip-config" | "--npm-config"
            | "--pnpm-config" | "--bun-config" => {
                let tool = tool(flag.trim_start_matches("--").trim_end_matches("-config"))?;
                let given = value()?;
                let path = PathBuf::from(&given)
                    .canonicalize()
                    .map_err(|e| format!("cannot open {given}: {e}"))?;
                check_own_file(tool, &path)?;
                options.files.push((tool, path));
            }
            "--format" => {
                let given = value()?;
                if !["text", "markdown", "json"].contains(&given.as_str()) {
                    return Err(format!("no format called {given}"));
                }
                options.format = Some(given);
            }
            "--jobs" => {
                let given = value()?;
                let count = given.parse().ok().filter(|n| (1..=64).contains(n));
                options.jobs = Some(count.ok_or(format!("--jobs needs 1 to 64, not {given}"))?);
            }
            other => return Err(format!("unknown option {other}; see --help")),
        }
    }
    Ok(Some(options))
}

fn list() {
    for (kind, title) in [(Kind::Attack, "Attacks"), (Kind::Normal, "Normal installs")] {
        println!("{title}");
        for case in CASES.iter().filter(|c| c.kind == kind) {
            let tools: Vec<&str> = case.tools.iter().map(|t| t.name()).collect();
            println!("  {} [{}]\n    {}", case.id, tools.join(", "), case.title);
            println!("    Seen in: {}", case.seen_in);
        }
    }
    println!("Settings");
    for s in settings() {
        println!("  {} {}\n    {}\n    {}", s.tool.name(), s.id, s.title, s.docs);
    }
    println!(
        "\nAttack code only creates an empty file in the folder named by {}.",
        package::MARKERS
    );
}

/// The columns to test. Asking for something that does not exist is an error, not an empty run.
fn choose(options: &Options) -> Result<Vec<Setting>, String> {
    let mut chosen: Vec<Setting> = if options.files.is_empty() {
        settings()
    } else {
        options.files.iter().flat_map(|(tool, file)| own_settings(*tool, file)).collect()
    };
    if !options.tools.is_empty() {
        chosen.retain(|s| options.tools.contains(&s.tool));
    }
    for id in &options.settings {
        if !chosen.iter().any(|s| s.id == id) {
            return Err(format!("no setting called {id} in this selection; see `list`"));
        }
    }
    if !options.settings.is_empty() {
        chosen.retain(|s| options.settings.iter().any(|id| id == s.id));
    }
    if chosen.is_empty() {
        return Err("nothing to test with these options".to_string());
    }
    Ok(chosen)
}

fn main_or_error() -> Result<ExitCode, String> {
    if std::env::args().skip(1).any(|a| a == "-V" || a == "--version") {
        println!("install-crash-test {}", env!("CARGO_PKG_VERSION"));
        return Ok(ExitCode::SUCCESS);
    }
    let Some(options) = parse(std::env::args().skip(1))? else {
        print!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    };
    if options.list {
        list();
        return Ok(ExitCode::SUCCESS);
    }
    let mut chosen = choose(&options)?;
    let mut cases: Vec<&'static Case> =
        if options.cases.is_empty() { CASES.iter().collect() } else { options.cases.clone() };
    for case in &options.require {
        if !cases.iter().any(|c| c.id == case.id) {
            cases.push(case);
        }
    }
    let mut versions = Vec::new();
    for &tool in ALL.iter().filter(|&&tool| chosen.iter().any(|s| s.tool == tool)) {
        let asked_for = options.tools.contains(&tool)
            || options.programs.0.contains_key(&tool)
            || options.files.iter().any(|(t, _)| *t == tool);
        match options.programs.version(tool) {
            Ok(version) => versions.push((tool, version)),
            Err(why) if asked_for => return Err(why),
            Err(why) => eprintln!("Not tested: {} ({why})", tool.name()),
        }
    }
    chosen.retain(|s| versions.iter().any(|(tool, _)| *tool == s.tool));
    if chosen.is_empty() {
        return Err("none of the package managers was found".to_string());
    }
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let cells = run(
        &cases,
        &chosen,
        &options.programs,
        options.jobs.unwrap_or(cores.min(4)),
        options.keep,
    )?;
    if cells.is_empty() {
        return Err("none of these cases applies to the chosen tools".to_string());
    }

    match options.format.as_deref() {
        Some("json") => print!("{}", report::json(&cells, &versions)),
        Some("markdown") => print!("{}", report::markdown(&cells, &chosen, &versions)),
        _ => print!("{}", report::text(&cells, &chosen, &versions)),
    }
    if options.details {
        eprint!("{}", report::details(&cells));
    }

    if cells.iter().any(|c| matches!(c.outcome, Outcome::Error(_))) {
        eprintln!("\nSome tests failed to run. Their results say nothing about your settings.");
        return Ok(ExitCode::from(2));
    }
    let mut unmet = false;
    for case in &options.require {
        let tested: Vec<_> = cells
            .iter()
            .filter(|c| c.case.id == case.id && !matches!(c.outcome, Outcome::NotApplicable(_)))
            .collect();
        if tested.is_empty() {
            return Err(format!("--require {}: no chosen setting tests it", case.id));
        }
        for cell in tested.iter().filter(|c| !c.outcome.is_good()) {
            let what = report::short(&cell.outcome);
            eprintln!("Not met: {} {} {}: {what}", cell.tool.name(), cell.setting, case.id);
            unmet = true;
        }
    }
    Ok(ExitCode::from(u8::from(unmet)))
}

fn main() -> ExitCode {
    main_or_error().unwrap_or_else(|message| {
        eprintln!("install-crash-test: {message}");
        ExitCode::from(2)
    })
}
