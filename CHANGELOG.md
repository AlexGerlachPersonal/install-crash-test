# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[semantic versioning](https://semver.org/).

A change that alters a result in the README is always listed, with the reason: a new version of a
package manager, or a mistake in this tool.

## [Unreleased]

### Added

- pip: 7 settings, which makes 44 built-in settings in all, and `--pip-config` for your own `pip.conf`.
  Results for pip 26.3.1. One test uses pip 24.0, which ignores the delay without a warning.

### Changed

- The download command in the README fails if there is nothing to download, instead of saving the error page.

## [0.1.0] - 2027-01-02

The first release.

### Added

- A registry on 127.0.0.1 with harmless fake packages for cargo, uv, npm, pnpm, and Bun, and a proxy that
  refuses every request to another machine.
- 11 cases: 8 attack shapes from public reports and 3 normal installs.
- 37 built-in settings, each linked to its documentation.
- Tests of your own configuration file for all five tools, with `--require` for use in CI.
- A minimum for test coverage in CI: 95% of the lines in `src/`.
- Results as text, Markdown, and JSON.
- A failed install shows the package manager's own message when its result is unclear.
- Results for cargo 1.100.1, uv 0.13.13, npm 11.21.3 and 12.2.3, pnpm 12.30.1, and Bun 1.5.0.
- A ready-made program for Linux on x86-64, with a signed record of how GitHub built it.
- `--version`.

[Unreleased]: https://github.com/AlexGerlachPersonal/install-crash-test/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/AlexGerlachPersonal/install-crash-test/releases/tag/v0.1.0
