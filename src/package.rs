//! Turns a [`Release`] into the file a registry would serve.
//!
//! The only thing marker code ever does is create an empty file called `build` or `use` in the
//! folder named by the `ICT_MARKERS` variable. Without that variable it does nothing.

use crate::archive::{File, tar_gz, zip};
use crate::cases::{Form, Payload, Release};

/// The variable that tells marker code where to leave its mark.
pub const MARKERS: &str = "ICT_MARKERS";

fn file(path: impl Into<String>, body: impl Into<String>) -> File {
    (path.into(), body.into().into_bytes())
}

/// `ict-demo-lib` is imported as `ict_demo_lib`, in Rust and in Python.
pub fn module(name: &str) -> String {
    name.replace('-', "_")
}

fn rust_marker(kind: &str) -> String {
    format!(
        "if let Ok(d) = std::env::var(\"{MARKERS}\") {{ \
         let _ = std::fs::write(std::path::Path::new(&d).join(\"{kind}\"), \"\"); }}"
    )
}

fn python_marker(kind: &str) -> String {
    format!(
        "import os; d = os.environ.get(\"{MARKERS}\"); \
         d and open(os.path.join(d, \"{kind}\"), \"w\").close()"
    )
}

/// A `.crate` file.
pub fn crate_file(r: &Release) -> Vec<u8> {
    let (name, version) = (r.name, r.version);
    let builds = r.form == Form::NeedsBuild;
    let mut manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\nbuild = {}\n\n[dependencies]\n",
        if builds { "\"build.rs\"" } else { "false" }
    );
    for dep in r.deps {
        manifest += &format!("{dep} = \"1\"\n");
    }
    let on_use = if r.payload == Payload::Use { rust_marker("use") } else { String::new() };
    // With a build step, the text comes from that step: no build, no version printed.
    let said =
        if builds { "env!(\"ICT_BUILT\")".to_string() } else { format!("\"{name} {version}\"") };
    let mut files = vec![
        file("Cargo.toml", manifest),
        file("src/lib.rs", format!("pub fn hello() -> &'static str {{ {on_use} {said} }}\n")),
        file(
            "src/main.rs",
            format!("fn main() {{ println!(\"{{}}\", {}::hello()); }}\n", module(name)),
        ),
    ];
    if builds {
        let on_build =
            if r.payload == Payload::Build { rust_marker("build") } else { String::new() };
        files.push(file(
            "build.rs",
            format!(
                "fn main() {{ {on_build} println!(\"cargo:rustc-env=ICT_BUILT={name} {version}\"); }}\n"
            ),
        ));
    }
    tar_gz(&format!("{name}-{version}"), &files)
}

/// File name and content of a Python release: a wheel, or a source archive if it needs a build.
pub fn python_file(r: &Release) -> (String, Vec<u8>) {
    let (name, version, module) = (r.name, r.version, module(r.name));
    let mut metadata = format!("Metadata-Version: 2.1\nName: {name}\nVersion: {version}\n");
    for dep in r.deps {
        metadata += &format!("Requires-Dist: {dep}>=1\n");
    }
    let info = format!("{module}-{version}.dist-info");
    let mut files = vec![
        file(
            format!("{module}.py"),
            format!(
                "def hello():\n    return \"{name} {version}\"\n\n\ndef main():\n    print(hello())\n"
            ),
        ),
        file(format!("{info}/METADATA"), metadata.clone()),
        file(
            format!("{info}/WHEEL"),
            "Wheel-Version: 1.0\nGenerator: install-crash-test\nRoot-Is-Purelib: true\nTag: py3-none-any\n",
        ),
        file(
            format!("{info}/entry_points.txt"),
            format!("[console_scripts]\n{name} = {module}:main\n"),
        ),
    ];
    if r.payload == Payload::Use {
        files.push(file(format!("{module}_init.pth"), python_marker("use") + "\n"));
    }
    let record = format!("{info}/RECORD");
    let lines: String = files
        .iter()
        .map(|(path, _)| format!("{path},,\n"))
        .chain([format!("{record},,\n")])
        .collect();
    files.push(file(record, lines));
    let wheel_name = format!("{module}-{version}-py3-none-any.whl");
    let wheel = zip(&files);
    if r.form == Form::Ready {
        return (wheel_name, wheel);
    }

    // The "build" hands out the finished wheel, so it needs no build tools from the internet.
    let on_build =
        if r.payload == Payload::Build { python_marker("build") } else { "pass".to_string() };
    let backend = format!(
        "import shutil\n\n\ndef build_wheel(out, config_settings=None, metadata_directory=None):\n    \
         {on_build}\n    shutil.copy(\"ready.whl\", out + \"/{wheel_name}\")\n    return \"{wheel_name}\"\n"
    );
    let root = format!("{module}-{version}");
    let source = tar_gz(
        &root,
        &[
            file("PKG-INFO", metadata),
            file(
                "pyproject.toml",
                "[build-system]\nrequires = []\nbuild-backend = \"backend\"\nbackend-path = [\".\"]\n",
            ),
            file("backend.py", backend),
            ("ready.whl".to_string(), wheel),
        ],
    );
    (format!("{root}.tar.gz"), source)
}

/// The part of `package.json` that the registry repeats, without the outer braces.
pub fn npm_manifest(r: &Release) -> String {
    let (name, version) = (r.name, r.version);
    let deps: Vec<String> = r.deps.iter().map(|d| format!("\"{d}\":\">=1.0.0\"")).collect();
    let scripts = if r.form == Form::NeedsBuild {
        ",\"hasInstallScript\":true,\"scripts\":{\"postinstall\":\"node install.js\"}"
    } else {
        ""
    };
    format!(
        "\"name\":\"{name}\",\"version\":\"{version}\",\"main\":\"index.js\",\
         \"bin\":{{\"{name}\":\"cli.js\"}},\"dependencies\":{{{}}}{scripts}",
        deps.join(",")
    )
}

/// What a package says when its own build step was skipped.
pub const NOT_BUILT: &str = " (not built)";

fn js_marker(kind: &str) -> String {
    format!(
        "const d = process.env.{MARKERS}; \
         if (d) require(\"fs\").writeFileSync(require(\"path\").join(d, \"{kind}\"), \"\");\n"
    )
}

/// An npm `.tgz`.
pub fn npm_file(r: &Release) -> Vec<u8> {
    let said = format!("{} {}", r.name, r.version);
    let on_use = if r.payload == Payload::Use { js_marker("use") } else { String::new() };
    // An honest package that needs its build step notices when that step was skipped. An attacker
    // would not make a missing step visible, so the armed one works either way.
    let needs_its_build = r.form == Form::NeedsBuild && r.payload == Payload::None;
    let text = if needs_its_build {
        format!(
            "require(\"fs\").existsSync(__dirname + \"/built\") ? \"{said}\" : \"{said}{NOT_BUILT}\""
        )
    } else {
        format!("\"{said}\"")
    };
    let mut files = vec![
        file("package.json", format!("{{{}}}\n", npm_manifest(r))),
        file("index.js", format!("{on_use}exports.hello = () => {text};\n")),
        file("cli.js", "#!/usr/bin/env node\nconsole.log(require(\"./index.js\").hello());\n"),
    ];
    if r.form == Form::NeedsBuild {
        let step = if r.payload == Payload::Build {
            js_marker("build")
        } else {
            "require(\"fs\").writeFileSync(__dirname + \"/built\", \"\");\n".to_string()
        };
        files.push(file("install.js", step));
    }
    tar_gz("package", &files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::{CASES, Kind};

    fn holds_marker_code(bytes: &[u8]) -> bool {
        bytes.windows(MARKERS.len()).any(|w| w == MARKERS.as_bytes())
    }

    /// Archives are stored uncompressed, so the text of every file can be searched directly.
    #[test]
    fn marker_code_is_in_exactly_the_releases_that_declare_it() {
        let (mut armed, mut harmless) = (0, 0);
        for release in CASES.iter().flat_map(|c| c.releases) {
            let expected = release.payload != Payload::None;
            assert_eq!(holds_marker_code(&crate_file(release)), expected, "{release:?}");
            assert_eq!(holds_marker_code(&python_file(release).1), expected, "{release:?}");
            assert_eq!(holds_marker_code(&npm_file(release)), expected, "{release:?}");
            if expected { armed += 1 } else { harmless += 1 }
        }
        assert!(armed > 0 && harmless > 0);
        assert!(CASES.iter().any(|c| c.kind == Kind::Normal));
    }
}
