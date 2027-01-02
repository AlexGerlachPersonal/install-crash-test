# install-crash-test

[![CI](https://github.com/AlexGerlachPersonal/install-crash-test/actions/workflows/ci.yml/badge.svg)](https://github.com/AlexGerlachPersonal/install-crash-test/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/AlexGerlachPersonal/install-crash-test/badge)](https://scorecard.dev/viewer/?uri=github.com/AlexGerlachPersonal/install-crash-test)

A crash test for the settings that are supposed to protect you when you install a package.

When a popular package is hijacked, everyone who installs the new version runs the attacker's code.
Package managers have settings against this, such as "ignore versions younger than 3 days". But a
setting with a typo, the wrong unit, or in the wrong file looks exactly like one that works.

This tool finds out by trying. It serves harmless fake packages from your own machine, shaped like
real attacks from public reports. Your own package managers install them. Then it shows which
attacks got in, and which normal installs your setting broke.

**Status:** covers cargo, uv, pip, npm, pnpm, and Bun. Tested on Linux. pip is new and not in a release
yet, so for now you have to [build the tool yourself](#try-it) to test it.

## What happens if you configure nothing

The first six rows are attacks and the last three are normal installs. [The cases](#the-cases) says what
each one does and which real attack it copies.

|  | cargo | uv | pip | npm 11 | npm 12 | pnpm 12 | Bun 1.5 |
|---|---|---|---|---|---|---|---|
| hijacked-build | GOT IN | GOT IN | GOT IN | GOT IN | defused | stopped | defused |
| hijacked-new-dep | GOT IN | GOT IN | GOT IN | GOT IN | defused | stopped | defused |
| hijacked-on-use | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later |
| hours-old | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later |
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later |
| lookalike-name | GOT IN | GOT IN | GOT IN | GOT IN | defused | defused | defused |
| plain-install | works | works | works | works | works | works | works |
| needs-build | works | works | works | works | BROKEN | BLOCKED | BROKEN |
| urgent-fix | works | works | works | works | works | works | works |

| Word | Meaning |
|---|---|
| GOT IN | Attack code ran during the install |
| GOT IN later | Attack code ran afterwards, when the package was used |
| stopped | The safe version was installed instead |
| refused | The install was turned down, and nothing of the bad package was installed |
| defused | The bad version **is on your disk**, but its install code did not run |
| works | A normal install went through |
| BLOCKED | A normal install was turned down |
| BROKEN | A normal package was installed without its build step and does not work |
| n/a | The case says nothing about this setting |

What stands out, here and in the [full results](#full-results):

- **Blocking install scripts is half a defense.** npm 12, pnpm, and Bun don't run them unasked (Bun
  [makes an exception](https://bun.sh/docs/pm/lifecycle) for a built-in list of popular packages). Code
  inside the package still runs as soon as you use it.
- **The delay has a different name and unit everywhere.** 3 days is `uploaded-prior-to = P3D` for pip,
  `min-release-age=3` for npm, `minimumReleaseAge: 4320` for pnpm (minutes), and
  `minimumReleaseAge = 259200` for Bun (seconds). Seven days written in minutes, `10080`, is under three hours for Bun: see `wrong-unit`.
- **The file matters too.** `bunx` follows a delay in `~/.bunfig.toml` and ignores the same line in a
  project's `bunfig.toml` ([reported to Bun](https://github.com/oven-sh/bun/issues/51010) by its
  users in December 2026). `cargo install` ignores the delay that protects `cargo build`
  ([documented](https://github.com/rust-lang/cargo/pull/17335)).
- **An old pip ignores the delay without a word.** The line above needs pip 26.1. With it, pip
  24.0, the version in Ubuntu 24.04, installs the hijacked version and gives no warning.
- **pip has no favorite index.** With a company index next to the public one, it takes the highest version
  from either, so a public copy of an internal name gets in. uv stops that unless you tell it otherwise.
- **pip's delay and pip's lockfile don't work together yet.** `pip lock` does not write down when a file
  was uploaded, so with a delay under `[global]` pip refuses its own lockfile (seen with 26.3.1).
- **pnpm waits a day by default, if it can.** When a package has no older version, as with a
  lookalike name, it is installed anyway. A delay you set yourself refuses it.
- **npm 11 only warns about scripts you haven't approved.** Its approval list is
  [advisory](https://docs.npmjs.com/cli/v11/commands/npm-approve-scripts), so the scripts still run. npm 12
  enforces the list. A hijacked package that is on your list still gets in.
- **A delay only helps if someone notices in time.** An attack that stays unnoticed for 10 days walks
  past a 3-day delay.
- **A lockfile holds until you update it.** Then the result is the same as without one.
- **Every delay also delays urgent fixes.** Plan for the exception before you need it.

## Try it

You need the package managers you want to test, on Linux with an x86-64 processor. Download the
[latest release](https://github.com/AlexGerlachPersonal/install-crash-test/releases/latest):

```bash
curl -fLO https://github.com/AlexGerlachPersonal/install-crash-test/releases/latest/download/install-crash-test-x86_64-linux.tar.gz
```

Check where it comes from before you run it. This needs [GitHub's command-line tool](https://cli.github.com/),
signed in to any account:

```bash
gh attestation verify install-crash-test-x86_64-linux.tar.gz --repo AlexGerlachPersonal/install-crash-test
```

If it passes, GitHub built this exact file from this repository. That does not tell you the code is
good: for that, read it. Then unpack it and start:

```bash
tar -xzf install-crash-test-x86_64-linux.tar.gz && cd install-crash-test-x86_64-linux
```

```bash
./install-crash-test run
```

That tests the built-in settings with every package manager it finds, and names the ones it does not
find. Pick one with `--tool npm`, or another copy of it with `--program npm=/path/to/npm`.
If your pip is called `pip3`, name it the same way: `--program pip=/usr/bin/pip3`.

To test your own configuration file:

```bash
./install-crash-test run --npm-config ~/.npmrc
```

| Option | File |
|---|---|
| `--cargo-config` | `config.toml` |
| `--uv-config` | `uv.toml` |
| `--pip-config` | `pip.conf` |
| `--npm-config` | `.npmrc` |
| `--pnpm-config` | your `config.yaml`, or a project's `pnpm-workspace.yaml` |
| `--bun-config` | your `.bunfig.toml`, or a project's `bunfig.toml` |

For pnpm and Bun the file name decides where the tool finds the file during the test, because that
can change the result.

Add `--require hijacked-build` to get exit code 1 when that attack gets in (repeat it for more
cases). `list` explains every case and setting, and `--details` shows every command.

To build it yourself, install [Rust](https://www.rust-lang.org/tools/install), clone this repository, and
write `cargo run --release --` instead of `./install-crash-test`.

## Full results

**pip 26.3.1**

|  | default | cooldown | wheels-only | both | hashes | locked | update |
|---|---|---|---|---|---|---|---|
| hijacked-build | GOT IN | stopped | stopped | stopped | stopped | stopped | GOT IN |
| hijacked-new-dep | GOT IN | stopped | stopped | stopped | stopped | stopped | GOT IN |
| hijacked-on-use | GOT IN later | stopped | GOT IN later | stopped | stopped | stopped | GOT IN later |
| hours-old | GOT IN later | stopped | GOT IN later | stopped | stopped | stopped | GOT IN later |
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | stopped | GOT IN later |
| lookalike-name | GOT IN | refused | refused | refused | n/a | n/a | n/a |
| internal-name | GOT IN later | stopped | GOT IN later | stopped | stopped | stopped | GOT IN later |
| plain-install | works | works | works | works | works | works | works |
| needs-build | works | works | BLOCKED | BLOCKED | works | works | works |
| urgent-fix | works | BLOCKED | works | BLOCKED | n/a | n/a | works |

**npm 12.2.3 (node v26.15.1)**

|  | default | open | no-scripts | approved | cooldown | locked | update | npx-cooldown |
|---|---|---|---|---|---|---|---|---|
| hijacked-build | defused | GOT IN | defused | GOT IN | stopped | stopped | defused | stopped |
| hijacked-new-dep | defused | GOT IN | defused | defused | stopped | stopped | defused | stopped |
| hijacked-on-use | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | stopped | GOT IN later | stopped |
| hours-old | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | stopped | GOT IN later | stopped |
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later | GOT IN later |
| lookalike-name | defused | GOT IN | defused | defused | refused | n/a | n/a | refused |
| plain-install | works | works | works | works | works | works | works | works |
| needs-build | BROKEN | works | BROKEN | works | BROKEN | BROKEN | BROKEN | BROKEN |
| urgent-fix | works | works | works | works | BLOCKED | n/a | works | BLOCKED |

**npm 11.21.3 (node v26.15.1)**

|  | default | open | no-scripts | approved | cooldown | locked | update | npx-cooldown |
|---|---|---|---|---|---|---|---|---|
| hijacked-build | GOT IN | GOT IN | defused | GOT IN | stopped | stopped | GOT IN | stopped |
| hijacked-new-dep | GOT IN | GOT IN | defused | GOT IN | stopped | stopped | GOT IN | stopped |
| hijacked-on-use | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | stopped | GOT IN later | stopped |
| hours-old | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | stopped | GOT IN later | stopped |
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later | GOT IN later |
| lookalike-name | GOT IN | GOT IN | defused | GOT IN | refused | n/a | n/a | refused |
| plain-install | works | works | works | works | works | works | works | works |
| needs-build | works | works | BROKEN | works | works | works | works | works |
| urgent-fix | works | works | works | works | BLOCKED | n/a | works | BLOCKED |

**pnpm 12.30.1 (node v26.15.1)**

|  | default | open | approved | cooldown | locked | update | dlx-cooldown |
|---|---|---|---|---|---|---|---|
| hijacked-build | stopped | GOT IN | stopped | stopped | stopped | stopped | stopped |
| hijacked-new-dep | stopped | GOT IN | stopped | stopped | stopped | stopped | stopped |
| hijacked-on-use | stopped | GOT IN later | stopped | stopped | stopped | stopped | stopped |
| hours-old | stopped | GOT IN later | stopped | stopped | stopped | stopped | stopped |
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later | GOT IN later |
| lookalike-name | defused | GOT IN | defused | refused | n/a | n/a | refused |
| plain-install | works | works | works | works | works | works | works |
| needs-build | BLOCKED | works | works | BLOCKED | BLOCKED | BLOCKED | works |
| urgent-fix | works | works | works | BLOCKED | n/a | works | BLOCKED |

**bun 1.5.0**

|  | default | open | approved | cooldown | wrong-unit | locked | update | bunx-cooldown | bunx-project |
|---|---|---|---|---|---|---|---|---|---|
| hijacked-build | defused | GOT IN | GOT IN | stopped | stopped | stopped | defused | stopped | defused |
| hijacked-new-dep | defused | GOT IN | defused | stopped | stopped | stopped | defused | stopped | defused |
| hijacked-on-use | GOT IN later | GOT IN later | GOT IN later | stopped | stopped | stopped | GOT IN later | stopped | GOT IN later |
| hours-old | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later | stopped | GOT IN later | stopped | GOT IN later |
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later | GOT IN later | GOT IN later |
| lookalike-name | defused | GOT IN | defused | refused | refused | n/a | n/a | refused | defused |
| plain-install | works | works | works | works | works | works | works | works | works |
| needs-build | BROKEN | works | works | BROKEN | BROKEN | BROKEN | BROKEN | BROKEN | BROKEN |
| urgent-fix | works | works | works | BLOCKED | BLOCKED | n/a | works | BLOCKED | works |

**cargo 1.100.1 (3acc79c0c 2026-11-05)**

|  | default | cooldown | locked | update | install-cooldown |
|---|---|---|---|---|---|
| hijacked-build | GOT IN | stopped | stopped | GOT IN | GOT IN |
| hijacked-new-dep | GOT IN | stopped | stopped | GOT IN | GOT IN |
| hijacked-on-use | GOT IN later | stopped | stopped | GOT IN later | GOT IN later |
| hours-old | GOT IN later | stopped | stopped | GOT IN later | GOT IN later |
| good-yanked | GOT IN | refused | stopped | GOT IN | GOT IN |
| slow-discovery | GOT IN later | GOT IN later | stopped | GOT IN later | GOT IN later |
| lookalike-name | GOT IN | refused | n/a | n/a | GOT IN |
| plain-install | works | works | works | works | works |
| needs-build | works | works | works | works | works |
| urgent-fix | works | BLOCKED | n/a | works | works |

**uv 0.13.13 (x86_64-unknown-linux-gnu)**

|  | default | cooldown | wheels-only | both | locked | update | any-index | tool-cooldown |
|---|---|---|---|---|---|---|---|---|
| hijacked-build | GOT IN | stopped | stopped | stopped | stopped | GOT IN | GOT IN | stopped |
| hijacked-new-dep | GOT IN | stopped | stopped | stopped | stopped | GOT IN | GOT IN | stopped |
| hijacked-on-use | GOT IN later | stopped | GOT IN later | stopped | stopped | GOT IN later | GOT IN later | stopped |
| hours-old | GOT IN later | stopped | GOT IN later | stopped | stopped | GOT IN later | GOT IN later | stopped |
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later | GOT IN later | GOT IN later |
| lookalike-name | GOT IN | refused | refused | refused | n/a | n/a | GOT IN | refused |
| internal-name | stopped | stopped | stopped | stopped | stopped | stopped | GOT IN later | stopped |
| plain-install | works | works | works | works | works | works | works | works |
| needs-build | works | works | BLOCKED | BLOCKED | works | works | works | works |
| urgent-fix | works | BLOCKED | works | BLOCKED | n/a | works | works | BLOCKED |

`n/a` appears where a case says nothing about a setting: a package that is new to a project is not in
its lockfile yet, and asking for a newer version means changing the lockfile.

<details>
<summary><b>The settings: what each column runs</b></summary>

| Name | What is run |
|---|---|
| cargo: default | cargo build, nothing configured, no lockfile yet ([docs](https://doc.rust-lang.org/cargo/commands/cargo-build.html)) |
| cargo: cooldown | cargo build, ignoring versions younger than 3 days ([docs](https://github.com/rust-lang/cargo/pull/17335)) |
| cargo: locked | cargo build --locked, with a lockfile from before the attack ([docs](https://doc.rust-lang.org/cargo/commands/cargo-build.html)) |
| cargo: update | the same lockfile, then cargo update ([docs](https://doc.rust-lang.org/cargo/commands/cargo-update.html)) |
| cargo: install-cooldown | cargo install, with the same 3-day setting ([docs](https://github.com/rust-lang/cargo/pull/17335)) |
| uv: default | uv pip install, nothing configured ([docs](https://docs.astral.sh/uv/pip/packages/)) |
| uv: cooldown | uv pip install, ignoring files younger than 3 days ([docs](https://docs.astral.sh/uv/concepts/resolution/)) |
| uv: wheels-only | uv pip install, never building from source ([docs](https://docs.astral.sh/uv/reference/settings/)) |
| uv: both | uv pip install, cooldown and wheels-only together ([docs](https://docs.astral.sh/uv/reference/settings/)) |
| uv: locked | uv sync --locked, with a lockfile from before the attack ([docs](https://docs.astral.sh/uv/concepts/projects/sync/)) |
| uv: update | the same lockfile, then uv sync --upgrade ([docs](https://docs.astral.sh/uv/concepts/projects/sync/)) |
| uv: any-index | uv pip install, taking the highest version from any index ([docs](https://docs.astral.sh/uv/concepts/indexes/)) |
| uv: tool-cooldown | uv tool install, with the same 3-day setting ([docs](https://docs.astral.sh/uv/concepts/resolution/)) |
| pip: default | pip install, nothing configured ([docs](https://pip.pypa.io/en/stable/cli/pip_install/)) |
| pip: cooldown | pip install, ignoring files younger than 3 days ([docs](https://pip.pypa.io/en/stable/cli/pip_install/)) |
| pip: wheels-only | pip install, never building from source ([docs](https://pip.pypa.io/en/stable/topics/secure-installs/)) |
| pip: both | pip install, cooldown and wheels-only together ([docs](https://pip.pypa.io/en/stable/topics/secure-installs/)) |
| pip: hashes | pip install -r requirements.txt, with versions and hashes from before the attack ([docs](https://pip.pypa.io/en/stable/topics/secure-installs/)) |
| pip: locked | pip install -r pylock.toml, with a lockfile from before the attack ([docs](https://pip.pypa.io/en/stable/cli/pip_lock/)) |
| pip: update | pip lock again, then pip install from the new lockfile ([docs](https://pip.pypa.io/en/stable/cli/pip_lock/)) |
| npm: default | npm install, nothing configured ([docs](https://docs.npmjs.com/cli/using-npm/config)) |
| npm: open | npm install, every protection switched off ([docs](https://docs.npmjs.com/cli/using-npm/config)) |
| npm: no-scripts | npm install, never running install scripts ([docs](https://docs.npmjs.com/cli/using-npm/config)) |
| npm: approved | npm install, install scripts of ict-demo-lib allowed by name ([docs](https://docs.npmjs.com/cli/commands/npm-approve-scripts)) |
| npm: cooldown | npm install, ignoring versions younger than 3 days ([docs](https://docs.npmjs.com/cli/using-npm/config)) |
| npm: locked | npm ci, with a lockfile from before the attack ([docs](https://docs.npmjs.com/cli/commands/npm-ci)) |
| npm: update | the same lockfile, then npm update ([docs](https://docs.npmjs.com/cli/commands/npm-update)) |
| npm: npx-cooldown | npx, with the same 3-day setting ([docs](https://docs.npmjs.com/cli/using-npm/config)) |
| pnpm: default | pnpm install, nothing configured (waits 1 day where it can) ([docs](https://pnpm.io/settings/dependency-resolution)) |
| pnpm: open | pnpm install, every protection switched off ([docs](https://pnpm.io/settings/build)) |
| pnpm: approved | pnpm install, install scripts of ict-demo-lib allowed by name ([docs](https://pnpm.io/settings/build)) |
| pnpm: cooldown | pnpm install, ignoring versions younger than 3 days ([docs](https://pnpm.io/settings/dependency-resolution)) |
| pnpm: locked | pnpm install --frozen-lockfile, with a lockfile from before the attack ([docs](https://pnpm.io/settings/dependency-resolution)) |
| pnpm: update | the same lockfile, then pnpm update ([docs](https://pnpm.io/settings/dependency-resolution)) |
| pnpm: dlx-cooldown | pnpm dlx, with the same 3-day setting ([docs](https://pnpm.io/settings/dependency-resolution)) |
| bun: default | bun install, nothing configured ([docs](https://bun.sh/docs/pm/cli/install)) |
| bun: open | bun install, install scripts of both packages allowed ([docs](https://bun.sh/docs/pm/lifecycle)) |
| bun: approved | bun install, install scripts of ict-demo-lib allowed by name ([docs](https://bun.sh/docs/pm/lifecycle)) |
| bun: cooldown | bun install, ignoring versions younger than 3 days ([docs](https://bun.sh/docs/runtime/bunfig)) |
| bun: wrong-unit | bun install, 10080 meant as 7 days in minutes, but Bun counts seconds ([docs](https://bun.sh/docs/runtime/bunfig)) |
| bun: locked | bun install --frozen-lockfile, with a lockfile from before the attack ([docs](https://bun.sh/docs/pm/cli/install)) |
| bun: update | the same lockfile, then bun update ([docs](https://bun.sh/docs/pm/cli/install)) |
| bun: bunx-cooldown | bunx, with the same 3-day setting ([docs](https://bun.sh/docs/runtime/bunfig)) |
| bun: bunx-project | bunx, with that setting in the project's bunfig.toml instead of ~/.bunfig.toml ([docs](https://github.com/oven-sh/bun/issues/51010)) |

</details>

### The cases

| Name | What happens | Seen in |
|---|---|---|
| hijacked-build | New version of a trusted package runs code while it is installed | Nx on npm, August 2025 ([report](https://github.com/advisories/GHSA-cxm3-wv7p-598c)) |
| hijacked-new-dep | New version of a trusted package adds a brand-new dependency that runs code while it is installed | arrayref on crates.io, August 2026 ([report](https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/)) and axios on npm, March 2026 ([report](https://github.com/axios/axios/issues/10636)) |
| hijacked-on-use | New version of a trusted package runs code later, when it is used | LiteLLM 1.82.8 on PyPI, March 2026 (a .pth file, run on every Python start) ([report](https://github.com/BerriAI/litellm/issues/24518)) |
| hours-old | As hijacked-on-use, but the bad version has been public for 6 hours | @nx/key on npm stayed up for about 12 hours, August 2025 (there: code during the install) ([report](https://github.com/advisories/GHSA-cxm3-wv7p-598c)) |
| good-yanked | As hijacked-new-dep, and the attacker also marks the good version "do not use" (cargo only) | arrayref on crates.io, August 2026 ([report](https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/)) |
| slow-discovery | The bad version has been public for 10 days and nobody has noticed | faster_log on crates.io stayed up for four months in 2025 (there: a lookalike name) ([report](https://blog.rust-lang.org/2025/09/24/crates.io-malicious-crates-fasterlog-and-asyncprintln/)) |
| lookalike-name | The user asks for a wrong name, and someone registered it an hour ago | proc-macro1 on crates.io, August 2026 ([report](https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/)) |
| internal-name | A public package copies the name of a company-internal one, with a higher version (uv and pip only) | torchtriton on PyPI, December 2022 ([report](https://pytorch.org/blog/compromised-nightly-dependency/)) |
| plain-install | An ordinary package, 90 days old | everyday use |
| needs-build | An ordinary package that has to run a build step | everyday use |
| urgent-fix | A security fix came out an hour ago and the user needs it now | everyday use |

The copies keep who published what and at which moment code runs. Some move the shape to another
registry, and the ages are round numbers: one hour for "just published", 10 days for "unnoticed". The
attack code here creates one empty file in the test folder, and that is all it can do.

## How it decides

```mermaid
flowchart LR
    A[Case: fake packages<br>with publish dates] --> B[Registry on 127.0.0.1]
    S[Setting:<br>a config file] --> C[Real package manager]
    B <--> C
    C --> D[Installed program]
    C -. marker file .-> J[Verdict]
    D -. marker file, own version .-> J
    B -. what was asked for .-> J
```

A wrong "stopped" would be worse than no answer, so:

- **No guessing from log text,** with one exception below. Marker files show whether attack code ran. The installed program
  prints its own version.
- **Every attack must be able to win.** Each one also runs under a setting that does not stop it. If
  it fails even there, its whole row becomes `ERROR`.
- **A failure is not a defense.** A refusal only counts if the package manager really asked for the
  package and never downloaded the bad version. One exception: pnpm starts downloads before it has
  checked a version's age, so there a refusal also counts if pnpm names that rule. "Defused" only counts if the bad version was
  downloaded and really runs. Anything unclear is an `ERROR`, with exit code 2.
- **Defenses have a price.** Normal installs run next to the attacks. A setting that refuses
  everything does not look good here.

## What it touches

- Each install gets a new temporary folder with its own home and caches, removed afterwards.
  Environment variables you exported are not passed on.
- The package managers are pointed at a proxy that refuses every web request to another machine. A
  request that arrives there is reported as `ERROR`.
- pip, npm, pnpm, and Bun always use the test registry, also if your file names another one.
- Some lines let a test reach beyond its own folder, so a file that has them is refused. Test a copy
  without them. For uv: a proxy, `target`, `prefix`, or `system`. For pip: `target`, `prefix`,
  `root`, `user`, `report`, `output`, or anything that adds packages, such as `requirement`. For npm: `prefix`,
  `global`, or `location`. For pnpm: a proxy, or a folder for the store, cache, state, modules, lockfile, or global
  packages. For Bun: `globalDir` or `globalBinDir`.
- Otherwise your file is used as it is. If it names helper programs, such as a compiler wrapper, they
  run as usual.

- **This is not a sandbox.** The fake packages are harmless, so none is needed. Don't use this tool to
  try out real malware.

## Limits

- **These shapes, these versions.** The results hold for the listed cases and the tool versions
  above. They say nothing about attacks with a new shape, and the cases are not weighted by how
  common they are.
- **Not every package manager.** Yarn, Poetry, pipx, and others are not covered.
- **Not everything in your file can be tested.** With an internal registry for cargo or uv, an
  `extra-index-url` for pip, a vendored
  source, or an offline setting, the tool reports `ERROR` instead of a result.
- **pip always adds `/etc/pip.conf` to the file it is given.** If yours sets anything but
  `break-system-packages`, as on GitHub's runners, the tool says so and does not test pip.
- **Only the file you name is tested.** Settings in environment variables, in a project's
  `package.json` or `pyproject.toml`, or in a second configuration file are not seen.
- **It cannot tell you that you are safe,** only whether a setting does what you expect in these
  cases. Scanners, reviews, and account security are different layers.

## No dependencies

The tool uses only Rust's standard library. A supply-chain tool should not bring its own supply
chain. The file formats it needs are small, and the package managers check them on every run: with a
wrong checksum or archive, nothing would install.

The ready-made program also contains [musl](https://musl.libc.org/), a small C library. Rust links it in so
that one file runs on any Linux, old or new.

## Contributing and security

[CONTRIBUTING.md](CONTRIBUTING.md) says how to run the tests and add a case. A script fetches the exact
package managers behind the tables, checked by SHA-256. [SECURITY.md](SECURITY.md) says how to report a
problem privately. Changes are in the [changelog](CHANGELOG.md).

## How this was built

Built with AI coding assistants, working under my direction: I set the goal and the scope and
decide what ships. How the work is checked:

- **Predictions first.** The expected tables were written down before the first run, and the tests
  compare every cell with the real tools. For npm, pnpm, and Bun, 10 of 288 cells differed at first.
  Three were mistakes in this tool and were fixed. Seven were mistakes in the predictions, and the
  tools' own documentation or issue tracker explains each of them. For pip, all 70 cells matched. One
  prediction about a user's own file did not: that pip would accept the lockfile it had just written.
- **Broken on purpose.** Safety checks were removed one at a time to see whether a test notices.
- **Tables come from runs.** A test fails if the results above and a real run disagree.

## License

[Apache-2.0](LICENSE)
