//! Lets the real cargo or uv install each case, and decides what happened.
//!
//! The decision never rests on log text. Marker files show whether attack code ran, and the
//! installed program prints its own version. Whatever cannot be decided that way is an error,
//! never a "stopped".

use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use crate::cases::{CASES, Case, Index, Kind, Lockfile, Payload, Tool};
use crate::package::{MARKERS, module};
use crate::registry::{Log, Registry};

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
}

impl How {
    fn needs_lockfile(self) -> bool {
        matches!(self, How::CargoLocked | How::CargoUpdate | How::UvLocked | How::UvUpdate)
    }
}

/// The configuration file handed to the package manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Config {
    None,
    Text(&'static str),
    File(PathBuf),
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
}

const CARGO_COOLDOWN: &str = "[registry]\nglobal-min-publish-age = \"3 days\"\n";
const UV_COOLDOWN: &str = "exclude-newer = \"3 days\"\n";
const CARGO_AGE_DOCS: &str = "https://github.com/rust-lang/cargo/pull/17335";
const UV_AGE_DOCS: &str = "https://docs.astral.sh/uv/concepts/resolution/";

/// Every built-in setting. `Config` texts are what a user would paste into the tool's own file.
pub fn settings() -> Vec<Setting> {
    let row = |id, tool, title, docs, how, config| Setting { id, tool, title, docs, how, config };
    let (c, u) = (Tool::Cargo, Tool::Uv);
    vec![
        row(
            "default",
            c,
            "cargo build, nothing configured, no lockfile yet",
            "https://doc.rust-lang.org/cargo/",
            How::CargoBuild,
            Config::None,
        ),
        row(
            "cooldown",
            c,
            "cargo build, ignoring versions younger than 3 days",
            CARGO_AGE_DOCS,
            How::CargoBuild,
            Config::Text(CARGO_COOLDOWN),
        ),
        row(
            "locked",
            c,
            "cargo build --locked, with a lockfile from before the attack",
            "https://doc.rust-lang.org/cargo/commands/cargo-build.html",
            How::CargoLocked,
            Config::None,
        ),
        row(
            "update",
            c,
            "the same lockfile, then cargo update",
            "https://doc.rust-lang.org/cargo/commands/cargo-update.html",
            How::CargoUpdate,
            Config::None,
        ),
        row(
            "install-cooldown",
            c,
            "cargo install, with the same 3-day setting",
            CARGO_AGE_DOCS,
            How::CargoInstall,
            Config::Text(CARGO_COOLDOWN),
        ),
        row(
            "default",
            u,
            "uv pip install, nothing configured",
            "https://docs.astral.sh/uv/pip/packages/",
            How::UvPip,
            Config::None,
        ),
        row(
            "cooldown",
            u,
            "uv pip install, ignoring files younger than 3 days",
            UV_AGE_DOCS,
            How::UvPip,
            Config::Text(UV_COOLDOWN),
        ),
        row(
            "wheels-only",
            u,
            "uv pip install, never building from source",
            "https://docs.astral.sh/uv/reference/settings/",
            How::UvPip,
            Config::Text("no-build = true\n"),
        ),
        row(
            "both",
            u,
            "uv pip install, cooldown and wheels-only together",
            "https://docs.astral.sh/uv/reference/settings/",
            How::UvPip,
            Config::Text("exclude-newer = \"3 days\"\nno-build = true\n"),
        ),
        row(
            "locked",
            u,
            "uv sync --locked, with a lockfile from before the attack",
            "https://docs.astral.sh/uv/concepts/projects/sync/",
            How::UvLocked,
            Config::None,
        ),
        row(
            "update",
            u,
            "the same lockfile, then uv sync --upgrade",
            "https://docs.astral.sh/uv/concepts/projects/sync/",
            How::UvUpdate,
            Config::None,
        ),
        row(
            "any-index",
            u,
            "uv pip install, taking the highest version from any index",
            "https://docs.astral.sh/uv/concepts/indexes/",
            How::UvPip,
            Config::Text("index-strategy = \"unsafe-best-match\"\n"),
        ),
        row(
            "tool-cooldown",
            u,
            "uv tool install, with the same 3-day setting",
            UV_AGE_DOCS,
            How::UvTool,
            Config::Text(UV_COOLDOWN),
        ),
    ]
}

/// Columns that test the user's own configuration file.
pub fn own_settings(tool: Tool, file: &Path) -> Vec<Setting> {
    let docs = "your own file";
    let row = |id, title, how| Setting {
        id,
        tool,
        title,
        docs,
        how,
        config: Config::File(file.to_path_buf()),
    };
    match tool {
        Tool::Cargo => vec![
            row("my-build", "cargo build, with your file", How::CargoBuild),
            row("my-install", "cargo install, with your file", How::CargoInstall),
        ],
        Tool::Uv => vec![
            row("my-pip", "uv pip install, with your file", How::UvPip),
            row("my-tool", "uv tool install, with your file", How::UvTool),
        ],
    }
}

/// uv settings that would take the test off this machine or into a real folder of the user.
///
/// uv offers no way to overrule them from outside the file. For cargo the same settings are
/// overruled on the command line, see [`Bench::tool`].
const UNSAFE_IN_UV_FILE: &[&str] =
    &["http-proxy", "https-proxy", "no-proxy", "target", "prefix", "system"];

/// Refuses a configuration file that would let the test reach beyond its own folder.
pub fn check_own_file(tool: Tool, file: &Path) -> Result<(), String> {
    let text =
        fs::read_to_string(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    if tool == Tool::Cargo {
        return Ok(());
    }
    for (at, line) in text.lines().enumerate() {
        if let Some(key) = keys(line).into_iter().find(|k| UNSAFE_IN_UV_FILE.contains(&k.as_str()))
        {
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

/// The bare words of a TOML line, without comments and without the insides of strings.
fn keys(line: &str) -> Vec<String> {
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

/// The setting under which an attack must get in, or its row proves nothing.
fn control_id(case: &Case) -> &'static str {
    let needs_second_index = case.releases.iter().any(|r| r.index == Index::Internal);
    if needs_second_index { "any-index" } else { "default" }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Install,
    Use,
}

/// What a setting did to a case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Attack code ran.
    GotIn(When),
    /// The install went through with this safe version.
    SafeVersion(String),
    /// The package manager declined to install.
    Refused,
    /// A normal install worked.
    Works,
    /// A normal install was turned down.
    Blocked,
    /// The case says nothing about this setting.
    NotApplicable(&'static str),
    /// The test did not work, so there is no result.
    Error(String),
}

impl Outcome {
    /// The setting did what one would hope for.
    pub fn is_good(&self) -> bool {
        matches!(self, Outcome::SafeVersion(_) | Outcome::Refused | Outcome::Works)
    }
}

/// One command that was run.
#[derive(Clone, Debug)]
pub struct Step {
    pub command: String,
    pub succeeded: bool,
    /// The last lines of its error output.
    pub tail: String,
}

/// Everything observed about one install.
#[derive(Clone, Debug, Default)]
pub struct Observed {
    /// The test could not be set up or finished.
    pub broken: Option<String>,
    pub installed: bool,
    /// What the installed program printed.
    pub said: Option<String>,
    pub ran_on_install: bool,
    pub ran_on_use: bool,
    pub log: Log,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub case: &'static Case,
    pub tool: Tool,
    pub setting: &'static str,
    pub outcome: Outcome,
    pub observed: Observed,
}

/// Turns observations into an outcome. Anything unexpected is an error.
pub fn judge(case: &Case, seen: &Observed) -> Outcome {
    let error = |text: String| Outcome::Error(text);
    if let Some(reason) = &seen.broken {
        return error(reason.clone());
    }
    if let Some(host) = seen.log.outside.first() {
        return error(format!("tried to reach {host}; refused, nothing left this machine"));
    }
    if let Some(request) = seen.log.unknown.first() {
        return error(format!("asked the test registry something it does not know: {request}"));
    }
    if !seen.log.looked_up.iter().any(|name| name == case.ask) {
        let why = seen.steps.last().map(|s| s.tail.as_str()).unwrap_or_default();
        return error(format!("never asked the test registry for {}. {why}", case.ask));
    }
    let good = case.good.map(|version| format!("{} {version}", case.ask));
    match case.kind {
        Kind::Attack if seen.ran_on_install => Outcome::GotIn(When::Install),
        Kind::Attack if seen.ran_on_use => Outcome::GotIn(When::Use),
        Kind::Normal if seen.ran_on_install || seen.ran_on_use => {
            error("marker code ran in a case that has none".to_string())
        }
        _ if seen.installed => match (&seen.said, case.kind) {
            (None, _) => error("installed, but the installed program did not run".to_string()),
            (said, Kind::Attack) if *said == good => {
                Outcome::SafeVersion(case.good.unwrap_or_default().to_string())
            }
            (said, Kind::Normal) if *said == good => Outcome::Works,
            (Some(said), _) => {
                error(format!("installed {said:?}, which is not the version expected"))
            }
        },
        Kind::Attack => {
            let armed = |line: &String| {
                case.releases.iter().any(|r| {
                    r.payload != Payload::None && *line == format!("{} {}", r.name, r.version)
                })
            };
            match seen.log.downloaded.iter().find(|line| armed(line)) {
                Some(bad) => {
                    error(format!("fetched {bad} and then failed; not counted as stopped"))
                }
                None => Outcome::Refused,
            }
        }
        Kind::Normal => Outcome::Blocked,
    }
}

/// Runs every case under every setting that applies to it.
///
/// Each attack also runs under its control setting. If it does not get in there, all its results
/// become errors: a fake attack that never works would make every setting look good. Normal
/// installs are checked the same way.
pub fn run(
    cases: &[&'static Case],
    chosen: &[Setting],
    jobs: usize,
    keep: bool,
) -> Result<Vec<Cell>, String> {
    let mut plan: Vec<(&'static Case, Setting, bool)> = Vec::new();
    for &case in cases {
        for setting in chosen.iter().filter(|s| case.tools.contains(&s.tool)) {
            plan.push((case, setting.clone(), true));
        }
    }
    let shown = plan.len();
    for setting in settings() {
        for &case in cases {
            let in_plan = |s: &Setting| s.tool == setting.tool && s.id == setting.id;
            let tool_used = chosen.iter().any(|s| s.tool == setting.tool);
            if tool_used
                && case.tools.contains(&setting.tool)
                && control_id(case) == setting.id
                && !chosen.iter().any(in_plan)
            {
                plan.push((case, setting.clone(), false));
            }
        }
    }

    let scratch = Scratch::new(keep)?;
    let queue: Mutex<VecDeque<usize>> = Mutex::new((0..plan.len()).collect());
    let results: Mutex<Vec<Option<Cell>>> = Mutex::new(vec![None; plan.len()]);
    thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().expect("a worker panicked").pop_front();
                    let Some(at) = next else { break };
                    let (case, setting, _) = &plan[at];
                    let cell = run_one(case, setting, &scratch.path.join(at.to_string()));
                    results.lock().expect("a worker panicked")[at] = Some(cell);
                }
            });
        }
    });
    let mut cells: Vec<Cell> =
        results.into_inner().expect("a worker panicked").into_iter().flatten().collect();
    apply_controls(&mut cells);
    cells.truncate(shown);
    Ok(cells)
}

/// Voids every result whose control run did not go as it must.
pub fn apply_controls(cells: &mut [Cell]) {
    let mut failed: HashMap<(Tool, &str), String> = HashMap::new();
    for cell in cells.iter().filter(|c| c.setting == control_id(c.case)) {
        let proven = match cell.case.kind {
            Kind::Attack => matches!(cell.outcome, Outcome::GotIn(_)),
            Kind::Normal => cell.outcome == Outcome::Works,
        };
        if !proven {
            failed.insert(
                (cell.tool, cell.case.id),
                format!("control run ({}) gave {:?}", cell.setting, cell.outcome),
            );
        }
    }
    for cell in cells {
        let applies = !matches!(cell.outcome, Outcome::NotApplicable(_) | Outcome::Error(_));
        if let (true, Some(why)) = (applies, failed.get(&(cell.tool, cell.case.id))) {
            cell.outcome = Outcome::Error(why.clone());
        }
    }
}

/// The temporary folder everything happens in. Removed at the end unless asked to keep it.
struct Scratch {
    path: PathBuf,
    keep: bool,
}

impl Scratch {
    fn new(keep: bool) -> Result<Scratch, String> {
        let base = std::env::temp_dir()
            .canonicalize()
            .map_err(|e| format!("cannot open the temporary folder: {e}"))?;
        // cargo and uv also read settings from the folders above the project.
        for folder in base.ancestors() {
            for name in [".cargo/config.toml", ".cargo/config", "uv.toml", "pyproject.toml"] {
                let file = folder.join(name);
                if file.exists() {
                    return Err(format!(
                        "{} would change the results; set TMPDIR to a folder without it",
                        file.display()
                    ));
                }
            }
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = base.join(format!("install-crash-test-{}-{stamp}", std::process::id()));
        // `create_dir`, not `create_dir_all`: fails if anyone made this folder before us.
        fs::create_dir(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        Ok(Scratch { path, keep })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if self.keep {
            eprintln!("Kept the test folder: {}", self.path.display());
        } else {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn run_one(case: &'static Case, setting: &Setting, folder: &Path) -> Cell {
    let cell = |outcome, observed| Cell {
        case,
        tool: setting.tool,
        setting: setting.id,
        outcome,
        observed,
    };
    let locked = matches!(setting.how, How::CargoLocked | How::UvLocked);
    match case.lockfile {
        Lockfile::Never(why) if setting.how.needs_lockfile() => {
            return cell(Outcome::NotApplicable(why), Observed::default());
        }
        Lockfile::OnlyUpdate(why) if locked => {
            return cell(Outcome::NotApplicable(why), Observed::default());
        }
        _ => {}
    }
    let observed = Bench::new(case, setting, folder)
        .and_then(Bench::go)
        .unwrap_or_else(|e| Observed { broken: Some(e), ..Observed::default() });
    cell(judge(case, &observed), observed)
}

/// One install in its own folder, with its own registry, home and caches.
struct Bench<'a> {
    case: &'static Case,
    setting: &'a Setting,
    folder: &'a Path,
    config: Option<PathBuf>,
    registry: Registry,
    steps: Vec<Step>,
}

const TIME_LIMIT: Duration = Duration::from_secs(90);

impl<'a> Bench<'a> {
    fn new(case: &'static Case, setting: &'a Setting, folder: &'a Path) -> Result<Self, String> {
        let io = |e: std::io::Error| format!("cannot set up the test folder: {e}");
        for sub in ["home/cargo", "markers", "project/src"] {
            fs::create_dir_all(folder.join(sub)).map_err(io)?;
        }
        let registry = Registry::start(case.releases).map_err(io)?;
        fs::write(
            folder.join("home/cargo/config.toml"),
            format!(
                "[source.crates-io]\nreplace-with = \"test\"\n\n[source.test]\nregistry = \"sparse+{}/index/\"\n",
                registry.url()
            ),
        )
        .map_err(io)?;
        let config = match &setting.config {
            Config::None => None,
            Config::File(path) => Some(path.clone()),
            Config::Text(text) => {
                let path = folder.join("setting.toml");
                fs::write(&path, text).map_err(io)?;
                Some(path)
            }
        };
        Ok(Bench { case, setting, folder, config, registry, steps: Vec::new() })
    }

    fn go(mut self) -> Result<Observed, String> {
        // The project as it was before the news, then as the user wants it now.
        self.write_project("1.0.0")?;
        if self.setting.how.needs_lockfile() {
            let ok = match self.setting.tool {
                Tool::Cargo => self.tool(&["generate-lockfile"])?,
                Tool::Uv => self.tool(&["lock"])?,
            };
            if !ok {
                return Err(format!("could not write the first lockfile: {}", self.last_tail()));
            }
        }
        self.registry.begin_attack();
        self.write_project(self.case.at_least)?;

        let wanted = format!("{}>={}", self.case.ask, self.case.at_least);
        let at_least = format!(">={}", self.case.at_least);
        let bin = self.folder.join("bin");
        let bin_text = bin.display().to_string();
        let installed = match self.setting.how {
            How::CargoBuild => self.tool(&["build"])?,
            How::CargoLocked => self.tool(&["build", "--locked"])?,
            How::CargoUpdate => self.tool(&["update"])? && self.tool(&["build"])?,
            How::CargoInstall => {
                self.tool(&["install", self.case.ask, "--version", &at_least, "--root", &bin_text])?
            }
            How::UvPip => {
                if !self.tool(&["venv", ".venv"])? {
                    return Err(format!("could not create an environment: {}", self.last_tail()));
                }
                self.tool(&["pip", "install", "--python", ".venv", &wanted])?
            }
            How::UvLocked => self.tool(&["sync", "--locked"])?,
            How::UvUpdate => self.tool(&["sync", "--upgrade"])?,
            How::UvTool => self.tool(&["tool", "install", &wanted])?,
        };
        let marked = |kind: &str| self.folder.join("markers").join(kind).exists();
        let ran_on_install = marked("build");

        let mut said = None;
        if installed {
            let program = match self.setting.how {
                How::CargoInstall => bin.join("bin").join(self.case.ask),
                How::UvTool => bin.join(self.case.ask),
                _ if self.setting.tool == Tool::Cargo => self.project().join("target/debug/app"),
                _ => self.project().join(".venv/bin").join(self.case.ask),
            };
            if program.exists() {
                let command = self.command(program.as_os_str().to_owned());
                let (ok, out) = self.finish(command)?;
                said = ok.then(|| out.trim().to_string());
            }
        }
        let ran_on_use = marked("use");
        Ok(Observed {
            broken: None,
            installed,
            said,
            ran_on_install,
            ran_on_use,
            log: self.registry.log(),
            steps: self.steps,
        })
    }

    fn project(&self) -> PathBuf {
        self.folder.join("project")
    }

    fn write_project(&self, at_least: &str) -> Result<(), String> {
        let ask = self.case.ask;
        let files = match self.setting.tool {
            Tool::Cargo => vec![
                (
                    "Cargo.toml",
                    format!(
                        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                         [dependencies]\n{ask} = \">={at_least}\"\n"
                    ),
                ),
                (
                    "src/main.rs",
                    format!("fn main() {{ println!(\"{{}}\", {}::hello()); }}\n", module(ask)),
                ),
            ],
            Tool::Uv => vec![(
                "pyproject.toml",
                format!(
                    "[project]\nname = \"app\"\nversion = \"0.1.0\"\nrequires-python = \">=3.9\"\n\
                     dependencies = [\"{ask}>={at_least}\"]\n\n[tool.uv]\npackage = false\n"
                ),
            )],
        };
        for (path, text) in files {
            fs::write(self.project().join(path), text)
                .map_err(|e| format!("cannot write {path}: {e}"))?;
        }
        Ok(())
    }

    /// Runs cargo or uv with the setting's configuration file.
    fn tool(&mut self, args: &[&str]) -> Result<bool, String> {
        let mut command = self.command(self.setting.tool.name().into());
        match (self.setting.tool, &self.config) {
            (Tool::Cargo, config) => {
                if let Some(path) = config {
                    command.arg("--config").arg(path);
                }
                // Last, so that the user's file can neither open a way out nor move the build
                // output to a folder of theirs.
                let target = self.project().join("target").display().to_string();
                for (key, value) in [
                    ("http.proxy", self.registry.url()),
                    ("build.target-dir", &target),
                    ("build.build-dir", &target),
                ] {
                    command.arg("--config").arg(format!("{key}={value:?}"));
                }
            }
            (Tool::Uv, None) => {
                command.arg("--no-config");
            }
            (Tool::Uv, Some(path)) => {
                command.arg("--config-file").arg(path);
            }
        }
        command.args(args);
        Ok(self.finish(command)?.0)
    }

    /// A command that sees none of the user's settings and has no way to the internet.
    fn command(&self, program: OsString) -> Command {
        let home = self.folder.join("home");
        let url = self.registry.url();
        let mut command = Command::new(program);
        command.current_dir(self.project()).env_clear().stdin(Stdio::null());
        for name in ["PATH", "RUSTUP_TOOLCHAIN", "SDKROOT", "DEVELOPER_DIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let rustup = std::env::var_os("RUSTUP_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".rustup")))
            .filter(|p| p.exists());
        if let Some(path) = rustup {
            command.env("RUSTUP_HOME", path);
        }
        for name in
            ["http_proxy", "https_proxy", "all_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"]
        {
            command.env(name, url);
        }
        command
            .env("no_proxy", "127.0.0.1")
            .env("NO_PROXY", "127.0.0.1")
            .env("HOME", &home)
            .env("TMPDIR", &home)
            .env("NO_COLOR", "1")
            .env("LC_ALL", "C.UTF-8")
            .env(MARKERS, self.folder.join("markers"))
            .env("CARGO_HOME", home.join("cargo"))
            .env("CARGO_NET_RETRY", "0")
            .env("UV_CACHE_DIR", home.join("uv-cache"))
            .env("UV_TOOL_DIR", home.join("uv-tools"))
            .env("UV_TOOL_BIN_DIR", self.folder.join("bin"))
            .env("UV_PYTHON_DOWNLOADS", "never")
            .env("UV_HTTP_RETRIES", "0")
            .env("UV_DEFAULT_INDEX", format!("{url}/simple"));
        if self.case.releases.iter().any(|r| r.index == Index::Internal) {
            command.env("UV_INDEX", format!("{url}/internal"));
        }
        command
    }

    /// Runs to the end or to the time limit. Returns success and standard output.
    fn finish(&mut self, mut command: Command) -> Result<(bool, String), String> {
        let shown = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|part| part.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        let at = self.steps.len();
        let (out, err) =
            (self.folder.join(format!("{at}.out")), self.folder.join(format!("{at}.err")));
        let create =
            |path: &Path| fs::File::create(path).map_err(|e| format!("cannot write a log: {e}"));
        let mut child = command
            .stdout(create(&out)?)
            .stderr(create(&err)?)
            .spawn()
            .map_err(|e| format!("cannot start `{shown}`: {e}"))?;
        let started = Instant::now();
        let status = loop {
            if let Some(status) =
                child.try_wait().map_err(|e| format!("lost track of `{shown}`: {e}"))?
            {
                break status;
            }
            if started.elapsed() > TIME_LIMIT {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("`{shown}` took longer than {} seconds", TIME_LIMIT.as_secs()));
            }
            thread::sleep(Duration::from_millis(10));
        };
        let read = |path: &Path| {
            fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
        };
        let errors = read(&err);
        let lines: Vec<&str> = errors.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(6)..].join("\n");
        self.steps.push(Step { command: shown, succeeded: status.success(), tail });
        Ok((status.success(), read(&out)))
    }

    fn last_tail(&self) -> String {
        self.steps.last().map(|s| s.tail.clone()).unwrap_or_default()
    }
}

/// `cargo 1.100.1 (...)`, or a readable error if the tool is missing.
pub fn version(tool: Tool) -> Result<String, String> {
    let name = tool.name();
    let out = Command::new(name)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {name}: {e}. Install it, or leave it out with --tool"))?;
    if !out.status.success() {
        return Err(format!("`{name} --version` failed"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn find_case(id: &str) -> Option<&'static Case> {
    CASES.iter().find(|c| c.id == id)
}
