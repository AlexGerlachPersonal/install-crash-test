//! The command line: exit codes and refusals.

use std::fs;
use std::process::{Command, Output};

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
        ["--tool", "npm"],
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
        .args(["--setting", "default", "--case", "hijacked-build", "--format", "json"])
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
