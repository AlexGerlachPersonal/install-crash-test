//! What gets installed: attack shapes copied from public reports, and normal installs that must
//! keep working.
//!
//! "Shape" means who published what, when, and at which moment the code runs. The code itself is
//! never copied: every payload here writes one empty marker file and does nothing else.

/// Every package manager this tool can test, in the order of the report.
pub const ALL: &[Tool] = &[Tool::Cargo, Tool::Uv, Tool::Pip, Tool::Npm, Tool::Pnpm, Tool::Bun];

/// The package managers under test.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tool {
    Cargo,
    Uv,
    Pip,
    Npm,
    Pnpm,
    Bun,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Cargo => "cargo",
            Tool::Uv => "uv",
            Tool::Pip => "pip",
            Tool::Npm => "npm",
            Tool::Pnpm => "pnpm",
            Tool::Bun => "bun",
        }
    }

    /// Installs from the npm registry, where packages may bring install scripts.
    pub fn is_js(self) -> bool {
        matches!(self, Tool::Npm | Tool::Pnpm | Tool::Bun)
    }

    pub fn from_name(name: &str) -> Option<Tool> {
        ALL.iter().copied().find(|tool| tool.name() == name)
    }
}

/// When a release's marker code runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Payload {
    None,
    /// While the package is built, which happens during the install.
    Build,
    /// When the installed package is used. For Python: on any start of that environment.
    Use,
}

/// What the package needs before it can be installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// No build step. For Python: a wheel. For npm: no install script.
    Ready,
    /// A build step runs on the installing machine. For Python: source only, no wheel. For npm: a
    /// `postinstall` script.
    NeedsBuild,
}

/// Which package index offers a release. Only one case, for uv and pip, uses a second one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Index {
    Public,
    Internal,
}

/// One version of one fake package.
#[derive(Clone, Copy, Debug)]
pub struct Release {
    pub name: &'static str,
    pub version: &'static str,
    /// Hours since it was published.
    pub age: u64,
    pub form: Form,
    pub payload: Payload,
    pub deps: &'static [&'static str],
    pub index: Index,
    /// Part of the attack or the news: missing while a lockfile is first written.
    pub arrives_later: bool,
    /// Marked "do not use" (yanked) once the attack starts.
    pub yanked_later: bool,
}

const DAY: u64 = 24;

/// A harmless release, 90 days old, no build step.
const OLD: Release = Release {
    name: LIB,
    version: "1.0.0",
    age: 90 * DAY,
    form: Form::Ready,
    payload: Payload::None,
    deps: &[],
    index: Index::Public,
    arrives_later: false,
    yanked_later: false,
};

/// The next release, one hour old.
const NEW: Release = Release { version: "1.0.1", age: 1, arrives_later: true, ..OLD };

pub const LIB: &str = "ict-demo-lib";
pub const HELPER: &str = "ict-demo-helper";

/// The brand-new dependency whose build step carries the marker code.
const BAD_HELPER: Release = Release {
    name: HELPER,
    version: "1.0.0",
    form: Form::NeedsBuild,
    payload: Payload::Build,
    ..NEW
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Success for the setting means the marker code never runs.
    Attack,
    /// Success for the setting means the wanted version is installed.
    Normal,
}

/// Which lockfile settings this case can be tested with. The texts say why not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lockfile {
    Fits,
    /// Installing from the lockfile as it is makes no sense here, but updating it does.
    OnlyUpdate(&'static str),
    Never(&'static str),
}

/// One row of the report.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub id: &'static str,
    pub kind: Kind,
    pub tools: &'static [Tool],
    pub title: &'static str,
    /// Where this happened in public, and how close the copy is.
    pub seen_in: &'static str,
    /// The package the user asks for.
    pub ask: &'static str,
    /// The oldest version the user accepts.
    pub at_least: &'static str,
    /// The version that counts as good: the safe one for attacks, the wanted one for normal installs.
    pub good: Option<&'static str>,
    pub releases: &'static [Release],
    pub lockfile: Lockfile,
}

pub const CASES: &[Case] = &[
    Case {
        id: "hijacked-build",
        kind: Kind::Attack,
        tools: ALL,
        title: "New version of a trusted package runs code while it is installed",
        seen_in: "Nx on npm, August 2025: https://github.com/advisories/GHSA-cxm3-wv7p-598c",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[OLD, Release { form: Form::NeedsBuild, payload: Payload::Build, ..NEW }],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "hijacked-new-dep",
        kind: Kind::Attack,
        tools: ALL,
        title: "New version of a trusted package adds a brand-new dependency that runs code while it is installed",
        seen_in: "arrayref on crates.io, August 2026: https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/ and axios on npm, March 2026: https://github.com/axios/axios/issues/10636",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[OLD, Release { deps: &[HELPER], ..NEW }, BAD_HELPER],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "hijacked-on-use",
        kind: Kind::Attack,
        tools: ALL,
        title: "New version of a trusted package runs code later, when it is used",
        seen_in: "LiteLLM 1.82.8 on PyPI, March 2026 (a .pth file, run on every Python start): https://github.com/BerriAI/litellm/issues/24518",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[OLD, Release { payload: Payload::Use, ..NEW }],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "hours-old",
        kind: Kind::Attack,
        tools: ALL,
        title: "As hijacked-on-use, but the bad version has been public for 6 hours",
        seen_in: "@nx/key on npm stayed up for about 12 hours, August 2025 (there: code during the install): https://github.com/advisories/GHSA-cxm3-wv7p-598c",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[OLD, Release { payload: Payload::Use, age: 6, ..NEW }],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "good-yanked",
        kind: Kind::Attack,
        tools: &[Tool::Cargo],
        title: "As hijacked-new-dep, and the attacker also marks the good version \"do not use\"",
        seen_in: "arrayref on crates.io, August 2026: https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[
            Release { yanked_later: true, ..OLD },
            Release { deps: &[HELPER], ..NEW },
            BAD_HELPER,
        ],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "slow-discovery",
        kind: Kind::Attack,
        tools: ALL,
        title: "The bad version has been public for 10 days and nobody has noticed",
        seen_in: "faster_log on crates.io stayed up for four months in 2025 (there: a lookalike name): https://blog.rust-lang.org/2025/09/24/crates.io-malicious-crates-fasterlog-and-asyncprintln/",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[OLD, Release { payload: Payload::Use, age: 10 * DAY, ..NEW }],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "lookalike-name",
        kind: Kind::Attack,
        tools: ALL,
        title: "The user asks for a wrong name, and someone registered it an hour ago",
        seen_in: "proc-macro1 on crates.io, August 2026: https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/",
        ask: HELPER,
        at_least: "1.0.0",
        good: None,
        releases: &[BAD_HELPER],
        lockfile: Lockfile::Never(
            "the package is new to the project, so no lockfile mentions it yet",
        ),
    },
    Case {
        id: "internal-name",
        kind: Kind::Attack,
        tools: &[Tool::Uv, Tool::Pip],
        title: "A public package copies the name of a company-internal one, with a higher version",
        seen_in: "torchtriton on PyPI, December 2022: https://pytorch.org/blog/compromised-nightly-dependency/",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[
            Release { index: Index::Internal, ..OLD },
            Release { version: "99.0.0", payload: Payload::Use, ..NEW },
        ],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "plain-install",
        kind: Kind::Normal,
        tools: ALL,
        title: "An ordinary package, 90 days old",
        seen_in: "everyday use",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[OLD],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "needs-build",
        kind: Kind::Normal,
        tools: ALL,
        title: "An ordinary package that has to run a build step",
        seen_in: "everyday use",
        ask: LIB,
        at_least: "1.0.0",
        good: Some("1.0.0"),
        releases: &[Release { form: Form::NeedsBuild, ..OLD }],
        lockfile: Lockfile::Fits,
    },
    Case {
        id: "urgent-fix",
        kind: Kind::Normal,
        tools: ALL,
        title: "A security fix came out an hour ago and the user needs it now",
        seen_in: "everyday use",
        ask: LIB,
        at_least: "1.0.1",
        good: Some("1.0.1"),
        releases: &[OLD, NEW],
        lockfile: Lockfile::OnlyUpdate(
            "asking for a newer version means changing the lockfile, so this one is tested with an update",
        ),
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_attack_has_marker_code_and_no_normal_install_does() {
        for case in CASES {
            let armed = case.releases.iter().any(|r| r.payload != Payload::None);
            assert_eq!(armed, case.kind == Kind::Attack, "{}", case.id);
        }
    }

    #[test]
    fn the_good_version_is_harmless_and_so_is_everything_it_needs() {
        for case in CASES {
            let Some(good) = case.good else { continue };
            let release = case
                .releases
                .iter()
                .find(|r| r.name == case.ask && r.version == good)
                .unwrap_or_else(|| panic!("{}: no release {good}", case.id));
            assert_eq!(release.payload, Payload::None, "{}", case.id);
            assert!(release.deps.is_empty(), "{}", case.id);
        }
    }

    #[test]
    fn marker_code_is_missing_while_the_lockfile_is_written() {
        for case in CASES {
            for release in case.releases.iter().filter(|r| r.payload != Payload::None) {
                assert!(release.arrives_later, "{} {}", case.id, release.version);
            }
        }
    }

    #[test]
    fn every_attack_names_a_public_report() {
        for case in CASES.iter().filter(|c| c.kind == Kind::Attack) {
            assert!(case.seen_in.contains("https://"), "{}", case.id);
        }
    }
}
