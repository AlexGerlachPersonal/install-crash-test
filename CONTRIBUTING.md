# Contributing

Thank you for looking. Wrong results, new attack shapes, and small fixes are all welcome. This is a
one-person project, so for anything bigger than a small fix, please open an issue first.

**Found a new way past a package manager's protection?** Not here, please: it goes to that project,
privately. See [SECURITY.md](SECURITY.md).

## Set up and run the checks

You need Rust 1.100, [uv](https://docs.astral.sh/uv/), and Python 3.10 or newer.

```bash
cargo fmt --check
```

```bash
cargo clippy --all-targets
```

```bash
cargo test
```

The tests for pip, npm, pnpm, and Bun are listed as ignored until the tools are there. On Linux (x86-64) a
script fetches the exact versions, checks their SHA-256, and unpacks them into `target/tools`. It
installs nothing, and downloads about 155 MB:

```bash
scripts/get-tools.sh
```

```bash
. target/tools/env.sh && cargo test -- --include-ignored
```

CI also fails if the tests reach less than 95% of the lines in `src/`. To see which lines they miss
(needs `rustup component add llvm-tools`):

```bash
. target/tools/env.sh && scripts/coverage.sh
```

CI runs the same commands.

## Adding a case

- **It has to be public.** Link a report of a real attack with this shape. If the copy differs from the
  original, for example in the registry, say so.
- **It has to be harmless.** Attack code creates one empty marker file in the test folder. Nothing else.
- **It has to be able to win.** Under the control setting the attack must get in, or its row is `ERROR`.
- **Predict first.** Write the expected row in `tests/matrix.rs` before the first run. If a result
  differs, find out why before you change the prediction, and write the reason in that file. A result
  you can't explain is not finished.

Then update the tables in the README. A failing test prints the table it expects.

## Updating a package manager

The versions are pinned in `scripts/get-tools.sh` and in `.github/workflows/ci.yml`. Use a version that
has been out for at least 7 days. If a result changes, the
[changelog](CHANGELOG.md) says which and why.

## Making a release

For the maintainer. Set the version in `Cargo.toml`, `Cargo.lock`, and the changelog, and merge that. Then
push a signed tag for that commit, such as `v0.1.0`. [release.yml](.github/workflows/release.yml) builds the
program, compares its results with the README, signs it, and drafts a release. Write the notes, test the
file, and publish the draft.

CI builds and tests the same file on every pull request, so the tag should bring no surprises. To do that
yourself (needs `rustup target add x86_64-unknown-linux-musl`):

```bash
scripts/build-release.sh && . target/tools/env.sh && scripts/check-release.sh
```

## No dependencies

The tool uses only Rust's standard library, and a test makes sure of it. Please keep it that way.

## Using AI tools

AI help is fine; this project is [built with it](README.md#how-this-was-built). Say in the pull request
that you used it and for what. Read and run everything you submit: you answer for it, not the tool.

## How changes are merged

`main` accepts only [signed commits](https://docs.github.com/en/authentication/managing-commit-signature-verification/signing-commits)
that pass CI. If you can't sign yours, open the pull request anyway and say so.

By contributing you agree that your work is licensed under [Apache-2.0](LICENSE), like the rest of the
project.
