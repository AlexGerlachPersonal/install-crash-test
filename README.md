# install-crash-test

A crash test for the settings that are supposed to protect you when you install a package.

When a popular package is hijacked, everyone who installs the new version runs the attacker's code.
Package managers have settings against this, such as "ignore versions younger than 3 days". But a
setting with a typo, the wrong unit or the wrong section looks exactly like one that works.

This tool finds out by trying. It serves harmless fake packages from your own machine, shaped like
real attacks from public reports. Your own `cargo` and `uv` install them. Then it shows which
attacks got in, and which normal installs your setting broke.

**Status:** first version, for cargo and uv, tested on Linux.

## Try it

```bash
cargo run --release -- run
```

That takes a few seconds and tests the built-in settings. To test your own configuration file:

```bash
cargo run --release -- run --cargo-config ~/.cargo/config.toml
```

```bash
cargo run --release -- run --uv-config ~/.config/uv/uv.toml
```

Add `--require hijacked-build` to get exit code 1 when that attack gets in (repeat it for more
cases). `list` explains every case and setting, and `--details` shows every command.

## Results

"GOT IN" means attack code ran during the install. "GOT IN later" means it ran afterwards, when the
package was used. "stopped" means the safe version was installed instead, and "refused" that nothing
was installed. "BLOCKED" is the price: a normal install that was turned down.

**cargo 1.100.1 (3acc79c0c 2026-11-05)**

|  | default | cooldown | locked | update | install-cooldown |
|---|---|---|---|---|---|
| hijacked-build | GOT IN | stopped | stopped | GOT IN | GOT IN |
| hijacked-new-dep | GOT IN | stopped | stopped | GOT IN | GOT IN |
| hijacked-on-use | GOT IN later | stopped | stopped | GOT IN later | GOT IN later |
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
| slow-discovery | GOT IN later | GOT IN later | GOT IN later | GOT IN later | stopped | GOT IN later | GOT IN later | GOT IN later |
| lookalike-name | GOT IN | refused | refused | refused | n/a | n/a | GOT IN | refused |
| internal-name | stopped | stopped | stopped | stopped | stopped | stopped | GOT IN later | stopped |
| plain-install | works | works | works | works | works | works | works | works |
| needs-build | works | works | BLOCKED | BLOCKED | works | works | works | works |
| urgent-fix | works | BLOCKED | works | BLOCKED | n/a | works | works | BLOCKED |

The last three rows are normal installs. `n/a` means the case says nothing about that setting: a
package that is new to a project is not in its lockfile yet, and asking for a newer version means
changing the lockfile.

What stands out:

- **The 3-day delay does not cover `cargo install`.** The same setting that protects `cargo build`
  has no effect there. This is [known and documented](https://github.com/rust-lang/cargo/pull/17335),
  but easy to miss. `uv tool install` does respect uv's delay.
- **A delay only helps if someone notices in time.** An attack that stays unnoticed for 10 days
  walks past a 3-day delay.
- **A lockfile holds until you update it.** Then the result is the same as without one.
- **"Never build from source" stops install-time code, not code inside the package.**
- **Every delay also delays urgent fixes.**

### The settings

| Name | What is run |
|---|---|
| cargo: default | cargo build, nothing configured, no lockfile yet ([docs](https://doc.rust-lang.org/cargo/)) |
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

### The cases

| Name | What happens | Seen in |
|---|---|---|
| hijacked-build | New version of a trusted package runs code while it is installed | Nx on npm, August 2025 (same shape, other registry) ([report](https://github.com/advisories/GHSA-cxm3-wv7p-598c)) |
| hijacked-new-dep | New version of a trusted package adds a brand-new dependency that runs code while it is installed | arrayref on crates.io, August 2026 ([report](https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/)) and axios on npm, March 2026 ([report](https://github.com/axios/axios/issues/10636)) |
| hijacked-on-use | New version of a trusted package runs code later, when it is used | LiteLLM 1.82.8 on PyPI, March 2026 (a .pth file, run on every Python start) ([report](https://github.com/BerriAI/litellm/issues/24518)) |
| good-yanked | As hijacked-new-dep, and the attacker also marks the good version "do not use" (cargo only) | arrayref on crates.io, August 2026 ([report](https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/)) |
| slow-discovery | The bad version has been public for 10 days and nobody has noticed | faster_log on crates.io stayed up for four months in 2025 (there: a lookalike name) ([report](https://blog.rust-lang.org/2025/09/24/crates.io-malicious-crates-fasterlog-and-asyncprintln/)) |
| lookalike-name | The user asks for a wrong name, and someone registered it an hour ago | proc-macro1 on crates.io, August 2026 ([report](https://blog.rust-lang.org/2026/08/20/supply-chain-attack-on-arrayref/)) |
| internal-name | A public package copies the name of a company-internal one, with a higher version (uv only) | torchtriton on PyPI, December 2022 ([report](https://pytorch.org/blog/compromised-nightly-dependency/)) |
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
    S[Setting:<br>a config file] --> C[Real cargo or uv]
    B <--> C
    C --> D[Installed program]
    C -. marker file .-> J[Verdict]
    D -. marker file, own version .-> J
    B -. what was asked for .-> J
```

A wrong "stopped" would be worse than no answer, so:

- **No guessing from log text.** Marker files show whether attack code ran. The installed program
  prints its own version.
- **Every attack must be able to win.** Each one also runs under a setting that does not stop it. If
  it fails even there, its whole row becomes `ERROR`.
- **A failure is not a defence.** A refusal only counts if the package manager really asked for the
  package and never downloaded the bad version. Anything unclear is an `ERROR`, with exit code 2.
- **Defences have a price.** Normal installs run next to the attacks. A setting that refuses
  everything does not look good here.

## What it touches

- Each install gets a new temporary folder with its own home and caches, removed afterwards.
  Environment variables you exported are not passed on.
- cargo and uv are pointed at a proxy that refuses every web request to another machine. A
  configuration that tries is reported as `ERROR`.
- A `uv.toml` that sets a proxy, `target`, `prefix` or `system` is refused, because the test could
  then reach beyond its own folder. Test a copy without those lines.
- Your configuration file is handed to cargo or uv as it is. If it names helper programs, such as a
  compiler wrapper, they run as usual.

## Limits

- **These shapes, these versions.** The results hold for the listed cases and the tool versions
  above. They say nothing about attacks with a new shape, and the cases are not weighted by how
  common they are.
- **One package manager at a time.** npm, pnpm, pip and others are not covered yet.
- **Not everything in your file can be tested.** With an internal registry, a vendored source or an
  offline setting, the tool reports `ERROR` instead of a result.
- **Only the file you name is tested.** Settings in environment variables, in a project's
  `pyproject.toml` or in a second configuration file are not seen.
- **It cannot tell you that you are safe,** only whether a setting does what you expect in these
  cases. Scanners, reviews and account security are different layers.

## No dependencies

The tool uses only Rust's standard library. A supply-chain tool should not bring its own supply
chain. The file formats it needs are small, and cargo and uv check them on every run: with a wrong
checksum or archive, nothing would install.

## How this was built

Built with AI coding assistants, working under my direction: I set the goal and the scope and
decide what ships. How the work is checked:

- **Predictions first.** The expected tables were written down before the code existed, and the tests
  compare every cell with the real tools. One cell differed at first. The case was wrong, not the
  prediction, and was fixed.
- **Broken on purpose.** Safety checks were removed one at a time to see whether a test notices.
- **Tables come from runs.** A test fails if the results above and a real run disagree.

## License

[Apache-2.0](LICENSE)
