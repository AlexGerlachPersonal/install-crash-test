# Security policy

## Reporting a vulnerability

Please report privately through GitHub:
**[open a private security advisory](https://github.com/AlexGerlachPersonal/install-crash-test/security/advisories/new)**
(the same as "Report a vulnerability" on the
[Security tab](https://github.com/AlexGerlachPersonal/install-crash-test/security)). Only you and the
maintainer can see it. Please say what you found, how to reproduce it, and what it could lead to.

### In scope

This tool runs fake attacks on your machine, so it has to stay inside its own folder. Please report:

- a way for a test to change, delete, or read files outside its temporary folder, apart from the
  configuration file you name and the programs it runs
- a way for a test to reach another machine
- a configuration file that gets past the refused settings and does either of these
- a fake package that does more than create an empty marker file
- weaknesses in this repository's workflows or scripts

### Found a hole in a package manager?

If a test shows a way past a protection of cargo, uv, pip, npm, pnpm, or Bun that is not public yet, please
don't open an issue here. Report it privately to that project first. This repository only holds attack
shapes that are already public.

### A wrong result

"stopped", "refused", or "defused" for an attack that got in is the worst mistake this tool can make.
If showing it reveals nothing new about a package manager, a public
[bug report](https://github.com/AlexGerlachPersonal/install-crash-test/issues/new?template=bug.yml) is
the fastest way. Otherwise use the private form above.

## What to expect

- An answer within 7 days.
- Coordinated disclosure: the aim is to fix and publish within **90 days** of your report, with timing
  agreed with you. Fixes are announced in a GitHub security advisory and in the
  [changelog](CHANGELOG.md). You get credit unless you prefer otherwise.

## Safe harbor

Good-faith research under this policy is welcome, and will not lead to legal action from this project.
Test on your own machine: everything here runs locally with fake packages, so there is never a reason
to touch a real registry or anyone else's systems.

## Supported versions

Only the latest version on `main` receives fixes.
