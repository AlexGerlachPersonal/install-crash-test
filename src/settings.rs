//! The columns of the report: which command is run, with which configuration.

use std::fs;
use std::path::{Path, PathBuf};

use crate::cases::{HELPER, LIB, Tool};

/// The command a setting is tested with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    CargoBuild,
    CargoLocked,
    CargoUpdate,
    CargoInstall,
    UvPip,
    UvLocked,
    UvUpdate,
    UvTool,
    PipInstall,
    /// From a requirements file with exact versions and their hashes.
    PipHashes,
    /// From a `pylock.toml`.
    PipLocked,
    /// `pip lock`, then an install from the new `pylock.toml`.
    PipLock,
    /// The same, in a project that already has a `pylock.toml`.
    PipUpdate,
    /// `install` in a project that lists the package. For npm, pnpm, and Bun.
    JsInstall,
    JsLocked,
    JsUpdate,
    /// Fetch a package and run it at once: `npx`, `pnpm dlx`, `bunx`.
    JsRun,
}

impl How {
    pub fn is_locked(self) -> bool {
        matches!(
            self,
            How::CargoLocked | How::UvLocked | How::PipHashes | How::PipLocked | How::JsLocked
        )
    }

    pub fn needs_lockfile(self) -> bool {
        self.is_locked()
            || matches!(self, How::CargoUpdate | How::UvUpdate | How::PipUpdate | How::JsUpdate)
    }
}

/// The configuration file handed to the package manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Config {
    None,
    Text(&'static str),
    File(PathBuf),
}

/// Where the package manager finds the file. Matters only for pnpm and Bun, which have no option
/// to name one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Among the user's own files: `~/.bunfig.toml`, or pnpm's `config.yaml`.
    Home,
    /// Next to the project's `package.json`: `bunfig.toml` or `pnpm-workspace.yaml`.
    Project,
}

/// One column of the report.
#[derive(Clone, Debug)]
pub struct Setting {
    pub id: &'static str,
    pub tool: Tool,
    pub title: &'static str,
    pub docs: &'static str,
    pub how: How,
    pub config: Config,
    pub place: Place,
    /// Packages whose install scripts the project allows. For npm, pnpm, and Bun.
    pub approved: &'static [&'static str],
}

const CARGO_COOLDOWN: &str = "[registry]\nglobal-min-publish-age = \"3 days\"\n";
const UV_COOLDOWN: &str = "exclude-newer = \"3 days\"\n";
const PIP_COOLDOWN: &str = "[global]\nuploaded-prior-to = P3D\n";
const NPM_COOLDOWN: &str = "min-release-age=3\n";
const PNPM_COOLDOWN: &str = "minimumReleaseAge: 4320\n";
const BUN_COOLDOWN: &str = "[install]\nminimumReleaseAge = 259200\n";

const CARGO_AGE: &str = "https://github.com/rust-lang/cargo/pull/17335";
const CARGO_BUILD: &str = "https://doc.rust-lang.org/cargo/commands/cargo-build.html";
const CARGO_UPDATE: &str = "https://doc.rust-lang.org/cargo/commands/cargo-update.html";
const UV_AGE: &str = "https://docs.astral.sh/uv/concepts/resolution/";
const UV_INDEXES: &str = "https://docs.astral.sh/uv/concepts/indexes/";
const UV_PIP: &str = "https://docs.astral.sh/uv/pip/packages/";
const UV_SETTINGS: &str = "https://docs.astral.sh/uv/reference/settings/";
const UV_SYNC: &str = "https://docs.astral.sh/uv/concepts/projects/sync/";
const PIP_INSTALL: &str = "https://pip.pypa.io/en/stable/cli/pip_install/";
const PIP_SECURE: &str = "https://pip.pypa.io/en/stable/topics/secure-installs/";
const PIP_LOCK: &str = "https://pip.pypa.io/en/stable/cli/pip_lock/";
const NPM_CONFIG: &str = "https://docs.npmjs.com/cli/using-npm/config";
const NPM_SCRIPTS: &str = "https://docs.npmjs.com/cli/commands/npm-approve-scripts";
const NPM_CI: &str = "https://docs.npmjs.com/cli/commands/npm-ci";
const NPM_UPDATE: &str = "https://docs.npmjs.com/cli/commands/npm-update";
const PNPM_AGE: &str = "https://pnpm.io/settings/dependency-resolution";
const PNPM_BUILD: &str = "https://pnpm.io/settings/build";
const BUN_INSTALL: &str = "https://bun.sh/docs/pm/cli/install";
const BUN_SCRIPTS: &str = "https://bun.sh/docs/pm/lifecycle";
const BUNX_ISSUE: &str = "https://github.com/oven-sh/bun/issues/51010";
const BUN_CONFIG: &str = "https://bun.sh/docs/runtime/bunfig";

/// Every built-in setting. `Config` texts are what a user would paste into the tool's own file.
pub fn settings() -> Vec<Setting> {
    use Config::{None, Text};
    let mut all = Vec::new();
    let mut add = |tool, how, id, title, docs, config| {
        let approved: &'static [&'static str] = match (tool, id) {
            (Tool::Npm | Tool::Pnpm | Tool::Bun, "approved") => &[LIB],
            (Tool::Bun, "open") => &[LIB, HELPER],
            _ => &[],
        };
        let place = if id == "bunx-project" { Place::Project } else { Place::Home };
        all.push(Setting { id, tool, title, docs, how, config, place, approved });
    };

    let t = Tool::Cargo;
    add(
        t,
        How::CargoBuild,
        "default",
        "cargo build, nothing configured, no lockfile yet",
        CARGO_BUILD,
        None,
    );
    add(
        t,
        How::CargoBuild,
        "cooldown",
        "cargo build, ignoring versions younger than 3 days",
        CARGO_AGE,
        Text(CARGO_COOLDOWN),
    );
    add(
        t,
        How::CargoLocked,
        "locked",
        "cargo build --locked, with a lockfile from before the attack",
        CARGO_BUILD,
        None,
    );
    add(t, How::CargoUpdate, "update", "the same lockfile, then cargo update", CARGO_UPDATE, None);
    add(
        t,
        How::CargoInstall,
        "install-cooldown",
        "cargo install, with the same 3-day setting",
        CARGO_AGE,
        Text(CARGO_COOLDOWN),
    );

    let t = Tool::Uv;
    add(t, How::UvPip, "default", "uv pip install, nothing configured", UV_PIP, None);
    add(
        t,
        How::UvPip,
        "cooldown",
        "uv pip install, ignoring files younger than 3 days",
        UV_AGE,
        Text(UV_COOLDOWN),
    );
    add(
        t,
        How::UvPip,
        "wheels-only",
        "uv pip install, never building from source",
        UV_SETTINGS,
        Text("no-build = true\n"),
    );
    add(
        t,
        How::UvPip,
        "both",
        "uv pip install, cooldown and wheels-only together",
        UV_SETTINGS,
        Text("exclude-newer = \"3 days\"\nno-build = true\n"),
    );
    add(
        t,
        How::UvLocked,
        "locked",
        "uv sync --locked, with a lockfile from before the attack",
        UV_SYNC,
        None,
    );
    add(t, How::UvUpdate, "update", "the same lockfile, then uv sync --upgrade", UV_SYNC, None);
    add(
        t,
        How::UvPip,
        "any-index",
        "uv pip install, taking the highest version from any index",
        UV_INDEXES,
        Text("index-strategy = \"unsafe-best-match\"\n"),
    );
    add(
        t,
        How::UvTool,
        "tool-cooldown",
        "uv tool install, with the same 3-day setting",
        UV_AGE,
        Text(UV_COOLDOWN),
    );

    let t = Tool::Pip;
    add(t, How::PipInstall, "default", "pip install, nothing configured", PIP_INSTALL, None);
    add(
        t,
        How::PipInstall,
        "cooldown",
        "pip install, ignoring files younger than 3 days",
        PIP_INSTALL,
        Text(PIP_COOLDOWN),
    );
    add(
        t,
        How::PipInstall,
        "wheels-only",
        "pip install, never building from source",
        PIP_SECURE,
        Text("[global]\nonly-binary = :all:\n"),
    );
    add(
        t,
        How::PipInstall,
        "both",
        "pip install, cooldown and wheels-only together",
        PIP_SECURE,
        Text("[global]\nuploaded-prior-to = P3D\nonly-binary = :all:\n"),
    );
    add(
        t,
        How::PipHashes,
        "hashes",
        "pip install -r requirements.txt, with versions and hashes from before the attack",
        PIP_SECURE,
        None,
    );
    add(
        t,
        How::PipLocked,
        "locked",
        "pip install -r pylock.toml, with a lockfile from before the attack",
        PIP_LOCK,
        None,
    );
    add(
        t,
        How::PipUpdate,
        "update",
        "pip lock again, then pip install from the new lockfile",
        PIP_LOCK,
        None,
    );

    let t = Tool::Npm;
    add(t, How::JsInstall, "default", "npm install, nothing configured", NPM_CONFIG, None);
    add(
        t,
        How::JsInstall,
        "open",
        "npm install, every protection switched off",
        NPM_CONFIG,
        Text("dangerously-allow-all-scripts=true\n"),
    );
    add(
        t,
        How::JsInstall,
        "no-scripts",
        "npm install, never running install scripts",
        NPM_CONFIG,
        Text("ignore-scripts=true\n"),
    );
    add(
        t,
        How::JsInstall,
        "approved",
        "npm install, install scripts of ict-demo-lib allowed by name",
        NPM_SCRIPTS,
        None,
    );
    add(
        t,
        How::JsInstall,
        "cooldown",
        "npm install, ignoring versions younger than 3 days",
        NPM_CONFIG,
        Text(NPM_COOLDOWN),
    );
    add(t, How::JsLocked, "locked", "npm ci, with a lockfile from before the attack", NPM_CI, None);
    add(t, How::JsUpdate, "update", "the same lockfile, then npm update", NPM_UPDATE, None);
    add(
        t,
        How::JsRun,
        "npx-cooldown",
        "npx, with the same 3-day setting",
        NPM_CONFIG,
        Text(NPM_COOLDOWN),
    );

    let t = Tool::Pnpm;
    add(
        t,
        How::JsInstall,
        "default",
        "pnpm install, nothing configured (waits 1 day where it can)",
        PNPM_AGE,
        None,
    );
    add(
        t,
        How::JsInstall,
        "open",
        "pnpm install, every protection switched off",
        PNPM_BUILD,
        Text("minimumReleaseAge: 0\ndangerouslyAllowAllBuilds: true\n"),
    );
    add(
        t,
        How::JsInstall,
        "approved",
        "pnpm install, install scripts of ict-demo-lib allowed by name",
        PNPM_BUILD,
        None,
    );
    add(
        t,
        How::JsInstall,
        "cooldown",
        "pnpm install, ignoring versions younger than 3 days",
        PNPM_AGE,
        Text(PNPM_COOLDOWN),
    );
    add(
        t,
        How::JsLocked,
        "locked",
        "pnpm install --frozen-lockfile, with a lockfile from before the attack",
        PNPM_AGE,
        None,
    );
    add(t, How::JsUpdate, "update", "the same lockfile, then pnpm update", PNPM_AGE, None);
    add(
        t,
        How::JsRun,
        "dlx-cooldown",
        "pnpm dlx, with the same 3-day setting",
        PNPM_AGE,
        Text(PNPM_COOLDOWN),
    );

    let t = Tool::Bun;
    add(t, How::JsInstall, "default", "bun install, nothing configured", BUN_INSTALL, None);
    add(
        t,
        How::JsInstall,
        "open",
        "bun install, install scripts of both packages allowed",
        BUN_SCRIPTS,
        None,
    );
    add(
        t,
        How::JsInstall,
        "approved",
        "bun install, install scripts of ict-demo-lib allowed by name",
        BUN_SCRIPTS,
        None,
    );
    add(
        t,
        How::JsInstall,
        "cooldown",
        "bun install, ignoring versions younger than 3 days",
        BUN_CONFIG,
        Text(BUN_COOLDOWN),
    );
    add(
        t,
        How::JsInstall,
        "wrong-unit",
        "bun install, 10080 meant as 7 days in minutes, but Bun counts seconds",
        BUN_CONFIG,
        Text("[install]\nminimumReleaseAge = 10080\n"),
    );
    add(
        t,
        How::JsLocked,
        "locked",
        "bun install --frozen-lockfile, with a lockfile from before the attack",
        BUN_INSTALL,
        None,
    );
    add(t, How::JsUpdate, "update", "the same lockfile, then bun update", BUN_INSTALL, None);
    add(
        t,
        How::JsRun,
        "bunx-cooldown",
        "bunx, with the same 3-day setting",
        BUN_CONFIG,
        Text(BUN_COOLDOWN),
    );
    add(
        t,
        How::JsRun,
        "bunx-project",
        "bunx, with that setting in the project's bunfig.toml instead of ~/.bunfig.toml",
        BUNX_ISSUE,
        Text(BUN_COOLDOWN),
    );
    all
}

/// Columns that test the user's own configuration file.
pub fn own_settings(tool: Tool, file: &Path) -> Vec<Setting> {
    let columns = match tool {
        Tool::Cargo => [
            ("my-build", "cargo build, with your file", How::CargoBuild),
            ("my-install", "cargo install, with your file", How::CargoInstall),
        ],
        Tool::Uv => [
            ("my-pip", "uv pip install, with your file", How::UvPip),
            ("my-tool", "uv tool install, with your file", How::UvTool),
        ],
        Tool::Pip => [
            ("my-install", "pip install, with your file", How::PipInstall),
            ("my-lock", "pip lock, then an install from it, with your file", How::PipLock),
        ],
        Tool::Npm => [
            ("my-install", "npm install, with your file", How::JsInstall),
            ("my-npx", "npx, with your file", How::JsRun),
        ],
        Tool::Pnpm => [
            ("my-install", "pnpm install, with your file", How::JsInstall),
            ("my-dlx", "pnpm dlx, with your file", How::JsRun),
        ],
        Tool::Bun => [
            ("my-install", "bun install, with your file", How::JsInstall),
            ("my-bunx", "bunx, with your file", How::JsRun),
        ],
    };
    // The file's name says where it belongs. A project file does not always count for bunx.
    let place = match file.file_name().and_then(|name| name.to_str()) {
        Some("bunfig.toml" | "pnpm-workspace.yaml") => Place::Project,
        _ => Place::Home,
    };
    columns
        .map(|(id, title, how)| Setting {
            id,
            tool,
            title,
            docs: "your own file",
            how,
            config: Config::File(file.to_path_buf()),
            place,
            approved: &[],
        })
        .to_vec()
}

/// Settings that would take the test off this machine or into a real folder of the user, and that
/// cannot be overruled from outside the file. Written without dashes and underscores, in lower case.
fn unsafe_keys(tool: Tool) -> &'static [&'static str] {
    match tool {
        Tool::Cargo => &[],
        Tool::Uv => &["httpproxy", "httpsproxy", "noproxy", "target", "prefix", "system"],
        // Other folders, a report or lockfile written elsewhere, and packages that nobody asked to test.
        Tool::Pip => &[
            "target",
            "prefix",
            "root",
            "user",
            "report",
            "output",
            "requirement",
            "requirementsfromscript",
            "editable",
            "group",
        ],
        Tool::Npm => &["prefix", "global", "location"],
        Tool::Pnpm => &[
            "proxy",
            "httpproxy",
            "httpsproxy",
            "noproxy",
            "storedir",
            "cachedir",
            "statedir",
            "globaldir",
            "globalbindir",
            "virtualstoredir",
            "globalvirtualstoredir",
            "modulesdir",
            "lockfiledir",
        ],
        Tool::Bun => &["globaldir", "globalbindir"],
    }
}

/// Refuses a configuration file that would let the test reach beyond its own folder.
pub fn check_own_file(tool: Tool, file: &Path) -> Result<(), String> {
    let text =
        fs::read_to_string(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    for (at, line) in text.lines().enumerate() {
        let found = keys(tool, line).into_iter().find(|key| {
            let plain = key.replace(['-', '_'], "").to_lowercase();
            unsafe_keys(tool).contains(&plain.as_str())
        });
        if let Some(key) = found {
            return Err(format!(
                "{} line {}: `{key}` would let the test reach beyond its own folder. \
                 Test a copy of the file without it",
                file.display(),
                at + 1
            ));
        }
    }
    Ok(())
}

/// The words of a line that can be setting names: no comments, no insides of strings.
fn keys(tool: Tool, line: &str) -> Vec<String> {
    // A quoted word at the start of a line is a name too.
    let mut line = line.trim_start().to_string();
    if let Some(open) = line.chars().next().filter(|c| *c == '"' || *c == '\'') {
        line = line.replacen(open, "", 2);
    }
    if tool == Tool::Pip {
        // `key = value` or `key: value`. Values have no quotes.
        let key = line.split(['=', ':']).next().unwrap_or_default();
        return vec![key.trim().to_string()];
    }
    if tool == Tool::Npm {
        // `key=value` or `key[]=value`; values have no quotes, comments start with ; or #.
        let key = line.split('=').next().unwrap_or_default().trim();
        return vec![key.trim_end_matches("[]").to_string()];
    }
    let mut words = vec![String::new()];
    let mut quote = None;
    for c in line.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '#' => break,
            None if c.is_ascii_alphanumeric() || c == '-' || c == '_' => {
                words.last_mut().expect("never empty").push(c);
            }
            None => {
                quote = (c == '"' || c == '\'').then_some(c);
                words.push(String::new());
            }
        }
    }
    words
}
