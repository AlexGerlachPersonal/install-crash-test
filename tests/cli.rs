//! The command line: exit codes and refusals.

use std::fs;
use std::process::{Command, Output};

use install_crash_test::cases::CASES;
use install_crash_test::settings::settings;

fn tool(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_install-crash-test")).args(args).output().unwrap()
}

fn code(args: &[&str]) -> i32 {
    tool(args).status.code().unwrap()
}

#[test]
fn require_decides_between_exit_codes_0_and_1() {
    let base = ["--tool", "uv", "--require", "hijacked-build", "--setting"];
    assert_eq!(code(&[&base[..], &["cooldown"]].concat()), 0);
    assert_eq!(code(&[&base[..], &["default"]].concat()), 1);
}

#[test]
fn a_require_nobody_tests_is_not_a_pass() {
    assert_eq!(code(&["--tool", "uv", "--setting", "locked", "--require", "lookalike-name"]), 2);
    assert_eq!(code(&["--tool", "cargo", "--setting", "locked", "--require", "internal-name"]), 2);
}

#[test]
fn unknown_names_are_errors_and_not_empty_runs() {
    for args in [
        ["--case", "nope"],
        ["--setting", "nope"],
        ["--require", "nope"],
        ["--tool", "yarn"],
        ["--program", "npm"],
        ["--program", "npm=/does/not/exist"],
        ["--program", "yarn=/bin/sh"],
        ["--format", "xml"],
        ["--jobs", "0"],
        ["--uv-config", "/does/not/exist"],
        ["--nope", "x"],
    ] {
        let out = tool(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty() && !out.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn a_uv_file_that_reaches_beyond_the_test_folder_is_refused() {
    let file = std::env::temp_dir().join(format!("ict-reach-{}.toml", std::process::id()));
    let run = |text: &str| {
        fs::write(&file, text).unwrap();
        tool(&["--uv-config", file.to_str().unwrap(), "--case", "plain-install"])
    };
    for text in [
        "https-proxy = \"http://127.0.0.1:9\"\n",
        "http-proxy = \"http://127.0.0.1:9\"\n",
        "no-proxy = [\"example.invalid\"]\n",
        "\n[pip]\ntarget = \"/nowhere\"\n",
        "[pip]\nprefix = \"/nowhere\"\n",
        "pip.system = true\n",
        "\"https-proxy\" = \"http://127.0.0.1:9\"\n",
        "pip = { link-mode = \"copy\", target = \"/nowhere\" }\n",
    ] {
        let out = run(text);
        assert_eq!(out.status.code(), Some(2), "{text}");
        let message = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(message.contains("beyond its own folder"), "{message}");
    }
    let harmless = [
        "# target and https-proxy are set elsewhere\n",
        "# don't set target here\n",
        "link-mode = \"copy\" # system\n",
        "exclude-newer-package = { \"system\" = \"3 days\", 'target' = \"3 days\" }\n",
    ]
    .map(|text| run(text).status.code());
    fs::remove_file(&file).unwrap();
    assert_eq!(harmless, [Some(0); 4]);
}

/// The files are checked before anything is run, so this needs none of the tools.
#[test]
fn files_that_reach_beyond_the_test_folder_are_refused() {
    for (tool, line) in [
        ("pip", "target = /nowhere"),
        ("pip", "prefix: /nowhere"),
        ("pip", "ROOT=/nowhere"),
        ("pip", "user = true"),
        ("pip", "report = /nowhere/report.json"),
        ("pip", "output = /nowhere/pylock.toml"),
        ("pip", "requirements_from_script = app.py"),
        ("pip", "editable = /nowhere"),
        ("npm", "prefix=/nowhere"),
        ("npm", "  global = true"),
        ("npm", "location=global"),
        ("npm", "\"prefix\"=/nowhere"),
        ("pnpm", "storeDir: /nowhere"),
        ("pnpm", "store-dir: /nowhere"),
        ("pnpm", "'modulesDir': /nowhere"),
        ("pnpm", "httpsProxy: http://127.0.0.1:9"),
        ("bun", "globalDir = \"/nowhere\""),
        ("bun", "install.globalBinDir = \"/nowhere\""),
    ] {
        let file = std::env::temp_dir().join(format!("ict-js-{}-{tool}", std::process::id()));
        fs::write(&file, format!("# prefix, storeDir and globalDir\n{line}\n")).unwrap();
        let out = tool_with_file(tool, &file);
        fs::remove_file(&file).unwrap();
        assert_eq!(out.status.code(), Some(2), "{line}");
        let message = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(message.contains("line 2") && message.contains("beyond"), "{message}");
    }
}

fn tool_with_file(name: &str, file: &std::path::Path) -> Output {
    tool(&[&format!("--{name}-config"), file.to_str().unwrap(), "--case", "plain-install"])
}

/// By default the tools that are there are tested, and the missing ones are named. A tool that was
/// asked for must be there.
#[test]
fn a_missing_tool_is_said_and_never_passed_over() {
    let folder = std::env::temp_dir().join(format!("ict-path-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let on_path = |name: &str| {
        let path = std::env::var_os("PATH").unwrap();
        std::env::split_paths(&path).map(|p| p.join(name)).find(|p| p.is_file()).unwrap()
    };
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_install-crash-test"))
            .args(["--setting", "default", "--case", "plain-install"])
            .args(args)
            .env("PATH", &folder)
            .output()
            .unwrap()
    };
    let none = run(&[]);
    for name in ["uv", "python3"] {
        std::os::unix::fs::symlink(on_path(name), folder.join(name)).unwrap();
    }
    let (only_uv, asked) = (run(&[]), run(&["--tool", "uv", "--tool", "bun"]));
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!((none.status.code(), asked.status.code()), (Some(2), Some(2)));
    assert_eq!(only_uv.status.code(), Some(0), "{only_uv:?}");
    let message = String::from_utf8_lossy(&only_uv.stderr).into_owned();
    for name in ["cargo", "pip", "npm", "pnpm", "bun"] {
        assert!(message.contains(&format!("Not tested: {name} ")), "{message}");
    }
}

#[test]
fn the_version_is_the_one_in_cargo_toml() {
    for flag in ["-V", "--version"] {
        let out = tool(&[flag]);
        assert_eq!(out.status.code(), Some(0));
        let said = String::from_utf8(out.stdout).unwrap();
        let version = said.strip_prefix("install-crash-test ").unwrap().trim_end();
        assert!(include_str!("../Cargo.toml").contains(&format!("\nversion = \"{version}\"\n")));
    }
}

#[test]
fn help_and_list_explain_everything() {
    for flag in ["-h", "--help"] {
        let out = tool(&[flag]);
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8(out.stdout).unwrap();
        for option in ["--tool", "--program", "--case", "--setting", "--require", "--pip-config"] {
            assert!(text.contains(option), "{option}");
        }
    }
    let out = tool(&["list"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    for case in CASES {
        assert!(text.contains(case.title) && text.contains(case.seen_in), "{}", case.id);
    }
    for s in settings() {
        assert!(text.contains(&format!("{} {}\n    {}", s.tool.name(), s.id, s.title)));
    }
}

#[test]
fn a_selection_without_any_test_is_an_error() {
    for args in
        [["--tool", "cargo", "--case", "internal-name"], ["--tool", "uv", "--case", "good-yanked"]]
    {
        let out = tool(&args);
        assert_eq!((out.status.code(), out.stdout.len()), (Some(2), 0), "{args:?}");
    }
    // Exists, but tells nothing about its version.
    assert_eq!(code(&["--program", "uv=/bin/false", "--tool", "uv"]), 2);
}

#[test]
fn details_show_the_commands_and_what_was_fetched() {
    let out = tool(&["run", "--tool", "uv", "--setting", "cooldown", "--details"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stderr).unwrap();
    for part in [
        "uv / hijacked-build / cooldown: stopped",
        "pip install --python .venv ict-demo-lib>=1.0.0",
        "fetched: ict-demo-lib 1.0.0",
        "program said: ict-demo-lib 1.0.0",
        "uv / lookalike-name / cooldown: refused",
        "program said: -",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

/// Reads the JSON with a real parser. The run has results of every kind, and an error text with
/// quotes and line breaks in it.
#[test]
fn json_is_valid_whatever_the_results_are() {
    let file = std::env::temp_dir().join(format!("ict-json-{}.toml", std::process::id()));
    fs::write(&file, "exclude-newer = \"soon\"\n").unwrap();
    let broken = tool(&["--uv-config", file.to_str().unwrap(), "--format", "json"]);
    fs::remove_file(&file).unwrap();
    let mixed = ["--tool", "uv", "--setting", "locked", "--setting", "cooldown"];
    let mixed = tool(&[&mixed[..], &["--format", "json"]].concat());
    assert_eq!((broken.status.code(), mixed.status.code()), (Some(2), Some(0)));
    for (out, wanted) in [(broken, "ERROR"), (mixed, "BLOCKED n/a refused stopped works")] {
        let read = "import json, sys; d = json.loads(sys.argv[1])['results']; \
                    assert all(r['detail'] for r in d if r['result'] in ('ERROR', 'n/a', 'stopped')); \
                    print(*sorted({r['result'] for r in d} - {'GOT IN later'}))";
        let text = String::from_utf8(out.stdout).unwrap();
        let python = Command::new("python3").args(["-I", "-c", read, &text]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&python.stdout).trim(), wanted, "{python:?}");
    }
}

#[test]
fn json_carries_every_result() {
    let out = tool(&["--tool", "uv", "--case", "plain-install", "--format", "json"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.matches("\"result\": \"works\"").count(), 8, "{text}");
}

/// Runs with an empty folder as the temporary folder, and returns what is left in it.
fn in_folder(name: &str, files: &[(&str, &str)], args: &[&str]) -> (Output, Vec<String>) {
    let folder = std::env::temp_dir().join(format!("ict-cli-{}-{name}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    for (file, text) in files {
        fs::write(folder.join(file), text).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_install-crash-test"))
        .args(args)
        .env("TMPDIR", &folder)
        .output()
        .unwrap();
    let left = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    fs::remove_dir_all(&folder).unwrap();
    (out, left)
}

#[test]
fn the_test_folder_is_removed_unless_kept() {
    let args = ["--tool", "uv", "--setting", "default", "--case", "plain-install"];
    let (out, left) = in_folder("clean", &[], &args);
    assert_eq!((out.status.code(), left.len()), (Some(0), 0), "{left:?}");
    let (out, left) = in_folder("keep", &[], &[&args[..], &["--keep"]].concat());
    assert_eq!((out.status.code(), left.len()), (Some(0), 1), "{left:?}");
}

#[test]
fn settings_in_a_folder_above_the_test_are_refused() {
    let (out, _) = in_folder("above", &[("uv.toml", "")], &["--tool", "uv"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("would change the results"));
}

#[test]
fn exported_variables_do_not_leak_into_the_test() {
    let out = Command::new(env!("CARGO_BIN_EXE_install-crash-test"))
        .args(["--tool", "cargo", "--tool", "uv", "--setting", "default"])
        .args(["--case", "hijacked-build", "--format", "json"])
        .env("UV_EXCLUDE_NEWER", "3 days")
        .env("CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE", "3 days")
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.matches("\"result\": \"GOT IN\"").count(), 2, "{text}");
}

#[test]
fn a_run_with_errors_exits_with_2() {
    let elsewhere = "[[index]]\nurl = \"https://example.invalid/simple\"\n";
    let file = std::env::temp_dir().join(format!("ict-elsewhere-{}.toml", std::process::id()));
    fs::write(&file, elsewhere).unwrap();
    let out = tool(&["--uv-config", file.to_str().unwrap(), "--case", "plain-install"]);
    fs::remove_file(&file).unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("say nothing about your settings"));
}
