//! Lets the real package manager install each case, and decides what happened.
//!
//! The decision never rests on log text. Marker files show whether attack code ran, and the
//! installed program prints its own version. Whatever cannot be decided that way is an error,
//! never a "stopped".

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use crate::archive::sha256_hex;
use crate::cases::{CASES, Case, Index, Kind, Lockfile, Payload, Tool};
use crate::package::{MARKERS, NOT_BUILT, module, python_file};
use crate::registry::{Log, Registry};
use crate::settings::{Config, How, Place, Setting, settings};

/// The setting under which an attack must get in, or its row proves nothing.
///
/// cargo, uv, and pip protect nothing by default, except that uv does not mix indexes. npm, pnpm, and
/// Bun do, so for them it is the setting with every protection switched off.
fn control_id(case: &Case, tool: Tool) -> &'static str {
    if tool.is_js() {
        "open"
    } else if tool == Tool::Uv && case.releases.iter().any(|r| r.index == Index::Internal) {
        "any-index"
    } else {
        "default"
    }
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
    /// The package manager declined to install. pnpm may have downloaded the file by then.
    Refused,
    /// The bad version is there, but its install code did not run.
    Defused,
    /// A normal install worked.
    Works,
    /// A normal install was turned down.
    Blocked,
    /// A normal package was installed but does not work, because its build step was skipped.
    Broken,
    /// The case says nothing about this setting.
    NotApplicable(&'static str),
    /// The test did not work, so there is no result.
    Error(String),
}

impl Outcome {
    /// The setting did what one would hope for.
    pub fn is_good(&self) -> bool {
        matches!(
            self,
            Outcome::SafeVersion(_) | Outcome::Refused | Outcome::Defused | Outcome::Works
        )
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

/// The code pnpm gives when a version is younger than `minimumReleaseAge`.
const PNPM_TOO_NEW: &str = "ERR_PNPM_NO_MATURE_MATCHING_VERSION";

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
    let why = seen.steps.iter().find(|s| !s.succeeded).map(|s| s.tail.as_str()).unwrap_or_default();
    if !seen.log.looked_up.iter().any(|name| name == case.ask) {
        return error(format!("never asked the test registry for {}. {why}", case.ask));
    }
    let good = case.good.map(|version| format!("{} {version}", case.ask));
    let downloaded = |kind: Option<Payload>| {
        let armed = case.releases.iter().filter(|r| match kind {
            Some(kind) => r.payload == kind,
            None => r.payload != Payload::None,
        });
        let mut names = armed.map(|r| format!("{} {}", r.name, r.version));
        names.find(|r| seen.log.downloaded.contains(r))
    };
    // Proof that the attack is in place: its file was fetched and the program says the new version.
    let new = case.releases.iter().rfind(|r| r.name == case.ask && r.arrives_later);
    let says_bad = new.is_some_and(|r| seen.said == Some(format!("{} {}", r.name, r.version)));
    match case.kind {
        Kind::Attack if seen.ran_on_install => Outcome::GotIn(When::Install),
        Kind::Attack if seen.ran_on_use => Outcome::GotIn(When::Use),
        Kind::Normal if seen.ran_on_install || seen.ran_on_use => {
            error("marker code ran in a case that has none".to_string())
        }
        // Also after a failed install: pnpm puts the package in place, skips its script, and then
        // reports an error.
        Kind::Attack if says_bad && downloaded(Some(Payload::Build)).is_some() => Outcome::Defused,
        Kind::Attack if says_bad => {
            let said = seen.said.as_deref().unwrap_or_default();
            error(format!("the bad version is there ({said}), but its code did not run"))
        }
        Kind::Normal
            if seen.installed && seen.said == good.as_ref().map(|g| g.clone() + NOT_BUILT) =>
        {
            Outcome::Broken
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
        // pnpm starts a download as soon as it has picked a version, and may turn that version
        // down for its age only afterwards. Which one comes first is a matter of luck. This is the
        // one place where a message counts, and it can only confirm a failed install.
        Kind::Attack => match downloaded(None) {
            Some(bad) if !why.contains(PNPM_TOO_NEW) => {
                error(format!("fetched {bad} and then failed; not counted as stopped. {why}"))
            }
            _ => Outcome::Refused,
        },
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
    programs: &Programs,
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
                && control_id(case, setting.tool) == setting.id
                && !chosen.iter().any(in_plan)
            {
                plan.push((case, setting.clone(), false));
            }
        }
    }

    if chosen.iter().any(|s| s.tool == Tool::Pip) {
        check_pip_files(Path::new("/"))?;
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
                    let cell = run_one(case, setting, programs, &scratch.path.join(at.to_string()));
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
    for cell in cells.iter().filter(|c| c.setting == control_id(c.case, c.tool)) {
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

/// pip adds these files to the one it is told to use. It can only ignore all of them or none.
///
/// One setting is fine: `break-system-packages`, which GitHub's own runners have. It is about the
/// Python of the system, and every test here has an environment of its own.
fn check_pip_files(root: &Path) -> Result<(), String> {
    for name in ["etc/pip.conf", "Library/Application Support/pip/pip.conf"] {
        let file = root.join(name);
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("pip always reads {}: {e}", file.display())),
        };
        for (at, line) in text.lines().enumerate() {
            let line = line.trim();
            let key = line.split(['=', ':']).next().unwrap_or_default().trim();
            let harmless = key.replace('_', "-").eq_ignore_ascii_case("break-system-packages");
            if !(line.is_empty() || line.starts_with(['#', ';', '[']) || harmless) {
                return Err(format!(
                    "pip always reads {}, and line {} (`{key}`) could change the results",
                    file.display(),
                    at + 1
                ));
            }
        }
    }
    Ok(())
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
        // Package managers also read settings from the folders above the project.
        for folder in base.ancestors() {
            for name in [
                ".cargo/config.toml",
                ".cargo/config",
                "uv.toml",
                "pyproject.toml",
                "pnpm-workspace.yaml",
                "package.json",
            ] {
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

fn run_one(case: &'static Case, setting: &Setting, programs: &Programs, folder: &Path) -> Cell {
    let cell = |outcome, observed| Cell {
        case,
        tool: setting.tool,
        setting: setting.id,
        outcome,
        observed,
    };
    match case.lockfile {
        Lockfile::Never(why) if setting.how.needs_lockfile() => {
            return cell(Outcome::NotApplicable(why), Observed::default());
        }
        Lockfile::OnlyUpdate(why) if setting.how.is_locked() => {
            return cell(Outcome::NotApplicable(why), Observed::default());
        }
        _ => {}
    }
    let observed = Bench::new(case, setting, programs, folder)
        .and_then(Bench::go)
        .unwrap_or_else(|e| Observed { broken: Some(e), ..Observed::default() });
    cell(judge(case, &observed), observed)
}

/// One install in its own folder, with its own registry, home, and caches.
struct Bench<'a> {
    case: &'static Case,
    setting: &'a Setting,
    programs: &'a Programs,
    folder: &'a Path,
    config: Option<PathBuf>,
    registry: Registry,
    steps: Vec<Step>,
    last_output: String,
}

const TIME_LIMIT: Duration = Duration::from_secs(90);

impl<'a> Bench<'a> {
    fn new(
        case: &'static Case,
        setting: &'a Setting,
        programs: &'a Programs,
        folder: &'a Path,
    ) -> Result<Self, String> {
        let io = |e: std::io::Error| format!("cannot set up the test folder: {e}");
        for sub in ["markers", "project/src"] {
            fs::create_dir_all(folder.join(sub)).map_err(io)?;
        }
        let registry = Registry::start(case.releases).map_err(io)?;
        let config = match &setting.config {
            Config::None => None,
            Config::File(path) => Some(path.clone()),
            Config::Text(text) => {
                let path = folder.join("setting.toml");
                fs::write(&path, text).map_err(io)?;
                Some(path)
            }
        };
        let bench = Bench {
            case,
            setting,
            programs,
            folder,
            config,
            registry,
            steps: Vec::new(),
            last_output: String::new(),
        };
        bench.make_home().map_err(io)?;
        Ok(bench)
    }

    /// A home folder with nothing in it but our registry and the setting under test.
    fn make_home(&self) -> std::io::Result<()> {
        let home = self.folder.join("home");
        let project = self.project();
        for sub in ["cargo", "pnpm"] {
            fs::create_dir_all(home.join(sub))?;
        }
        fs::write(
            home.join("cargo/config.toml"),
            format!(
                "[source.crates-io]\nreplace-with = \"test\"\n\n[source.test]\nregistry = \"sparse+{}/index/\"\n",
                self.registry.url()
            ),
        )?;
        // Two files, because npm refuses to load the same one twice.
        for name in ["empty-user", "empty-global"] {
            fs::write(home.join(name), "")?;
        }
        // pnpm and Bun have no option to name a file, so it goes where they look for it.
        let place = match (self.setting.tool, self.setting.place) {
            (Tool::Pnpm, Place::Home) => home.join("pnpm/config.yaml"),
            (Tool::Pnpm, Place::Project) => project.join("pnpm-workspace.yaml"),
            (Tool::Bun, Place::Home) => home.join(".bunfig.toml"),
            (Tool::Bun, Place::Project) => project.join("bunfig.toml"),
            _ => return Ok(()),
        };
        if let Some(path) = &self.config {
            fs::copy(path, place)?;
        }
        Ok(())
    }

    fn go(mut self) -> Result<Observed, String> {
        // The project as it was before the news, then as the user wants it now.
        self.write_project("1.0.0")?;
        if self.setting.how.needs_lockfile() {
            let ok = match self.setting.tool {
                Tool::Cargo => self.tool(&["generate-lockfile"])?,
                Tool::Uv => self.tool(&["lock"])?,
                Tool::Pip if self.setting.how == How::PipHashes => self.write_hashes()?,
                Tool::Pip => self.make_venv()? && self.pip(&["lock", "-r", "requirements.txt"])?,
                Tool::Npm => self.tool(&["install", "--package-lock-only"])?,
                Tool::Pnpm | Tool::Bun => self.tool(&["install", "--lockfile-only"])?,
            };
            if !ok {
                return Err(format!("could not write the first lockfile: {}", self.last_tail()));
            }
            // The lockfile is old, or came from a colleague. A cache that is seconds old would
            // give that away: pnpm rightly asks no registry again about versions from last week.
            fs::rename(self.folder.join("home"), self.folder.join("home-before"))
                .and_then(|()| self.make_home())
                .map_err(|e| format!("cannot set up a new home folder: {e}"))?;
        }
        self.registry.begin_attack();
        self.write_project(self.case.at_least)?;

        let wanted = format!("{}>={}", self.case.ask, self.case.at_least);
        let at_least = format!(">={}", self.case.at_least);
        let bin = self.folder.join("bin");
        let bin_text = bin.display().to_string();
        // A runner like npx is given the bare name, as most people do, unless a version matters.
        let to_run = match self.case.at_least {
            "1.0.0" => self.case.ask.to_string(),
            version => format!("{}@^{version}", self.case.ask),
        };
        let installed = match self.setting.how {
            How::CargoBuild => self.tool(&["build"])?,
            How::CargoLocked => self.tool(&["build", "--locked"])?,
            How::CargoUpdate => self.tool(&["update"])? && self.tool(&["build"])?,
            How::CargoInstall => {
                self.tool(&["install", self.case.ask, "--version", &at_least, "--root", &bin_text])?
            }
            How::PipInstall => self.make_venv()? && self.pip(&["install", &wanted])?,
            How::PipHashes => self.make_venv()? && self.pip(&["install", "-r", "hashes.txt"])?,
            How::PipLocked => self.pip(&["install", "-r", "pylock.toml"])?,
            How::PipLock | How::PipUpdate => {
                self.make_venv()?
                    && self.pip(&["lock", "-r", "requirements.txt"])?
                    && self.pip(&["install", "-r", "pylock.toml"])?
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
            How::JsInstall => self.tool(&["install"])?,
            How::JsLocked if self.setting.tool == Tool::Npm => self.tool(&["ci"])?,
            How::JsLocked => self.tool(&["install", "--frozen-lockfile"])?,
            How::JsUpdate => self.tool(&["update"])?,
            How::JsRun if self.setting.tool == Tool::Npm => {
                self.tool(&["exec", "--yes", "--", &to_run])?
            }
            How::JsRun if self.setting.tool == Tool::Pnpm => self.tool(&["dlx", &to_run])?,
            How::JsRun => self.tool(&["x", &to_run])?,
        };
        let marked = |kind: &str| self.folder.join("markers").join(kind).exists();
        let ran_on_install = marked("build");

        let project = self.project();
        let program = match (self.setting.how, self.setting.tool) {
            (How::JsRun, _) => None, // has just run
            (How::CargoInstall, _) => Some(vec![bin.join("bin").join(self.case.ask)]),
            (How::UvTool, _) => Some(vec![bin.join(self.case.ask)]),
            (_, Tool::Cargo) => Some(vec![project.join("target/debug/app")]),
            (_, Tool::Uv | Tool::Pip) => Some(vec![project.join(".venv/bin").join(self.case.ask)]),
            (_, Tool::Npm | Tool::Pnpm) => Some(vec!["node".into(), project.join("app.js")]),
            // Without the option, Bun fetches what the install left out.
            (_, Tool::Bun) => {
                let bun = self.programs.path(Tool::Bun);
                Some(vec![bun, "--no-install".into(), project.join("app.js")])
            }
        };
        let fetched = self.registry.log().downloaded;
        let said = match program {
            None if installed => self.last_output.lines().last().map(|l| l.trim().to_string()),
            // After a failed install, what npm, pnpm, and Bun left behind may still run.
            Some(parts) if installed || self.setting.tool.is_js() => {
                let mut parts = parts.into_iter();
                let mut command = self.command(parts.next().expect("never empty").into());
                command.args(parts);
                let (ok, out) = self.finish(command)?;
                ok.then(|| out.trim().to_string())
            }
            _ => None,
        };
        let ran_on_use = marked("use");
        if self.registry.log().downloaded != fetched {
            return Err("starting the program fetched more packages; the result is unclear".into());
        }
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

    /// An empty Python environment in the project. Made by Python itself, without a pip inside.
    fn make_venv(&mut self) -> Result<bool, String> {
        if self.project().join(".venv").exists() {
            return Ok(true);
        }
        let mut command = self.command("python3".into());
        command.args(["-m", "venv", "--without-pip", ".venv"]);
        match self.finish(command)? {
            (true, _) => Ok(true),
            _ => Err(format!("could not create an environment: {}", self.last_tail())),
        }
    }

    /// pip, working on the environment in the project.
    fn pip(&mut self, args: &[&str]) -> Result<bool, String> {
        self.tool(&[&["--python", ".venv/bin/python"], args].concat())
    }

    /// What pip-compile or a colleague would have left: exact versions with the hashes of that day.
    fn write_hashes(&self) -> Result<bool, String> {
        let old = self.case.releases.iter().filter(|r| !r.arrives_later);
        let text: String = old
            .map(|r| {
                let hash = sha256_hex(&python_file(r).1);
                format!("{}=={} --hash=sha256:{hash}\n", r.name, r.version)
            })
            .collect();
        fs::write(self.project().join("hashes.txt"), text)
            .map_err(|e| format!("cannot write hashes.txt: {e}"))?;
        Ok(true)
    }

    fn write_project(&self, at_least: &str) -> Result<(), String> {
        let ask = self.case.ask;
        let mut files_extra = Vec::new();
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
            Tool::Pip => vec![("requirements.txt", format!("{ask}>={at_least}\n"))],
            Tool::Npm | Tool::Pnpm | Tool::Bun => {
                let approved = self.setting.approved;
                let list = |form: fn(&str) -> String| {
                    approved.iter().map(|name| form(name)).collect::<Vec<_>>()
                };
                let approvals = match self.setting.tool {
                    _ if approved.is_empty() => String::new(),
                    Tool::Npm => {
                        let names = list(|n| format!("{n:?}: true")).join(", ");
                        format!(",\n  \"allowScripts\": {{{names}}}")
                    }
                    Tool::Bun => format!(",\n  \"trustedDependencies\": {approved:?}"),
                    _ => {
                        let names = list(|n| format!("  {n}: true\n")).concat();
                        files_extra.push(("pnpm-workspace.yaml", format!("allowBuilds:\n{names}")));
                        String::new()
                    }
                };
                // A runner like npx is mostly used outside the projects that list the package.
                let wants = match self.setting.how {
                    How::JsRun => String::new(),
                    _ => format!("{ask:?}: \">={at_least}\""),
                };
                vec![
                    (
                        "package.json",
                        format!(
                            "{{\n  \"name\": \"app\",\n  \"version\": \"0.1.0\",\n  \"private\": true,\n  \
                             \"dependencies\": {{{wants}}}{approvals}\n}}\n"
                        ),
                    ),
                    ("app.js", format!("console.log(require(\"{ask}\").hello());\n")),
                ]
            }
        };
        for (path, text) in files.into_iter().chain(files_extra) {
            fs::write(self.project().join(path), text)
                .map_err(|e| format!("cannot write {path}: {e}"))?;
        }
        Ok(())
    }

    /// Runs the package manager with the setting's configuration file.
    fn tool(&mut self, args: &[&str]) -> Result<bool, String> {
        let mut command = self.command(self.programs.path(self.setting.tool).into());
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
            (Tool::Npm, _) => {
                // On the command line these win over the user's file.
                let url = self.registry.url();
                command.args([
                    format!("--registry={url}/npm/"),
                    format!("--proxy={url}"),
                    format!("--https-proxy={url}"),
                    "--noproxy=127.0.0.1".into(),
                    format!("--cache={}", self.folder.join("home/npm-cache").display()),
                    format!("--logs-dir={}", self.folder.join("home/npm-logs").display()),
                    "--fetch-retries=0".into(),
                    // Extra requests that have nothing to do with the install.
                    "--no-audit".into(),
                    "--no-fund".into(),
                    "--no-update-notifier".into(),
                ]);
            }
            // Their files are in place or named by a variable, and variables win over them.
            (Tool::Pip | Tool::Pnpm | Tool::Bun, _) => {}
        }
        command.args(args);
        let (ok, out) = self.finish(command)?;
        self.last_output = out;
        Ok(ok)
    }

    /// A command that sees none of the user's settings and has no way to the internet.
    fn command(&self, program: OsString) -> Command {
        let home = self.folder.join("home");
        let empty = home.join("empty-user");
        let user_npmrc = match (self.setting.tool, &self.config) {
            (Tool::Npm, Some(path)) => path,
            _ => &empty,
        };
        let pip_conf = match (self.setting.tool, &self.config) {
            (Tool::Pip, Some(path)) => path,
            _ => &empty,
        };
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
            .env("UV_DEFAULT_INDEX", format!("{url}/simple"))
            .env("XDG_CONFIG_DIRS", home.join("no-config"))
            .env("PIP_CONFIG_FILE", pip_conf)
            .env("PIP_INDEX_URL", format!("{url}/simple"))
            .env("PIP_PROXY", url)
            .env("PIP_CACHE_DIR", home.join("pip-cache"))
            .env("PIP_LOG", home.join("pip.log"))
            .env("PIP_RETRIES", "0")
            .env("PIP_NO_INPUT", "1")
            .env("PIP_DISABLE_PIP_VERSION_CHECK", "1")
            .env("NPM_CONFIG_USERCONFIG", user_npmrc)
            .env("NPM_CONFIG_GLOBALCONFIG", home.join("empty-global"))
            .env("PNPM_CONFIG_HOME", home.join("pnpm"))
            .env("PNPM_CONFIG_REGISTRY", format!("{url}/npm/"))
            .env("PNPM_CONFIG_STORE_DIR", home.join("pnpm-store"))
            .env("PNPM_CONFIG_FETCH_RETRIES", "0")
            .env("BUN_CONFIG_REGISTRY", format!("{url}/npm/"))
            .env("BUN_INSTALL", home.join("bun"))
            .env("BUN_INSTALL_CACHE_DIR", home.join("bun-cache"))
            .env("DO_NOT_TRACK", "1");
        if self.case.releases.iter().any(|r| r.index == Index::Internal) {
            command.env("UV_INDEX", format!("{url}/internal"));
            command.env("PIP_EXTRA_INDEX_URL", format!("{url}/internal"));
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

/// Where each package manager is. Anything not listed is looked up on PATH.
#[derive(Clone, Debug, Default)]
pub struct Programs(pub BTreeMap<Tool, PathBuf>);

impl Programs {
    fn path(&self, tool: Tool) -> PathBuf {
        self.0.get(&tool).cloned().unwrap_or_else(|| tool.name().into())
    }

    /// `cargo 1.100.1 (...)`, or a readable error if the tool is missing.
    pub fn version(&self, tool: Tool) -> Result<String, String> {
        let ask = |program: &Path| {
            // Not in the current folder: a project there may pin another version.
            let out = Command::new(program)
                .arg("--version")
                .current_dir(std::env::temp_dir())
                .output()
                .map_err(|e| format!("cannot run {}: {e}", program.display()))?;
            if !out.status.success() {
                return Err(format!("`{} --version` failed", program.display()));
            }
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        if tool == Tool::Pip {
            check_pip_files(Path::new("/"))?;
        }
        let version = ask(&self.path(tool))?;
        Ok(match tool {
            Tool::Cargo | Tool::Uv => version,
            // The rest of the line names the folder it is in, which is nobody's business.
            Tool::Pip => version.split(" from ").next().unwrap_or_default().to_string(),
            Tool::Bun => format!("bun {version}"),
            Tool::Npm | Tool::Pnpm => {
                format!("{} {version} (node {})", tool.name(), ask(Path::new("node"))?)
            }
        })
    }
}

pub fn find_case(id: &str) -> Option<&'static Case> {
    CASES.iter().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without its control run, a row would show results that nothing has proven.
    #[test]
    fn every_case_has_a_control_setting_that_exists() {
        for case in CASES {
            for &tool in case.tools {
                let id = control_id(case, tool);
                let exists = settings().iter().any(|s| s.tool == tool && s.id == id);
                assert!(exists, "{} {}: {id}", tool.name(), case.id);
            }
        }
    }

    #[test]
    fn a_pip_file_for_the_whole_system_stops_the_test() {
        let root = std::env::temp_dir().join(format!("ict-etc-{}", std::process::id()));
        fs::create_dir_all(root.join("etc")).unwrap();
        let file = root.join("etc/pip.conf");
        let without = check_pip_files(&root);
        let with = |text: &[u8]| {
            fs::write(&file, text).unwrap();
            check_pip_files(&root)
        };
        // The first is the file on GitHub's runners, word for word.
        let fine = [
            with(b"[global]\nbreak-system-packages = true\n"),
            with(b"# note\n; note\n\n[install]\nBreak_System_Packages: true\n"),
            with(b""),
        ];
        let refused = [
            with(b"[global]\nbreak-system-packages = true\nuploaded-prior-to = P3D\n"),
            with(b"[global]\nbreak-system-packages-too = true\n"),
            with(b"[global]\nbreak-system-packages =\n    true\n"),
            with(b"\xff"),
        ];
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(without, Ok(()));
        assert_eq!(fine, [Ok(()), Ok(()), Ok(())]);
        assert!(refused.iter().all(Result::is_err), "{refused:?}");
        let why = refused[0].clone().unwrap_err();
        assert!(why.contains("etc/pip.conf, and line 3 (`uploaded-prior-to`)"), "{why}");
    }
}
