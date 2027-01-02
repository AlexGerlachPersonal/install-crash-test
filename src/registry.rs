//! A package registry on 127.0.0.1 that speaks just enough of the protocols of crates.io,
//! PyPI, and npm, and the dead end for every request that tries to leave the machine.
//!
//! Each case gets its own server, so the log of one case never mixes with another.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::archive::{sha256_hex, sha256_integrity};
use crate::cases::{Index, Release};
use crate::package::{crate_file, npm_file, npm_manifest, python_file};
use crate::time::{now, stamp};

/// What the package manager asked for.
#[derive(Clone, Debug, Default)]
pub struct Log {
    /// Names looked up in an index.
    pub looked_up: Vec<String>,
    /// `name version` of every package file handed out.
    pub downloaded: Vec<String>,
    /// Hosts outside this machine it tried to reach. All were refused.
    pub outside: Vec<String>,
    /// Requests the registry does not know. A sign that the test itself is broken.
    pub unknown: Vec<String>,
}

struct State {
    releases: &'static [Release],
    started: u64,
    attack: AtomicBool,
    stop: AtomicBool,
    log: Mutex<Log>,
    base: String,
}

pub struct Registry {
    state: Arc<State>,
    addr: SocketAddr,
}

impl Registry {
    /// Serves `releases` as they were before the attack.
    pub fn start(releases: &'static [Release]) -> std::io::Result<Registry> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let state = Arc::new(State {
            releases,
            started: now(),
            attack: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            log: Mutex::default(),
            base: format!("http://{addr}"),
        });
        let shared = Arc::clone(&state);
        thread::spawn(move || {
            for stream in listener.incoming() {
                if shared.stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let shared = Arc::clone(&shared);
                thread::spawn(move || {
                    // A client that hangs up early is its own problem; the case will show it.
                    let _ = shared.answer(stream);
                });
            }
        });
        Ok(Registry { state, addr })
    }

    /// From now on, the new releases exist.
    pub fn begin_attack(&self) {
        self.state.attack.store(true, Ordering::SeqCst);
    }

    /// `http://127.0.0.1:PORT`. Also the proxy address for everything that is not local.
    pub fn url(&self) -> &str {
        &self.state.base
    }

    pub fn log(&self) -> Log {
        self.state.log.lock().expect("a request handler panicked").clone()
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::SeqCst);
        // Wakes the listener so that it sees the flag.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1));
    }
}

const JSON: &str = "application/json";
const SIMPLE: &str = "application/vnd.pypi.simple.v1+json";
const BYTES: &str = "application/octet-stream";

type Answer = (u16, &'static str, Vec<u8>);

impl State {
    fn answer(&self, stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        let mut reader = BufReader::new(stream);
        let mut request = String::new();
        reader.read_line(&mut request)?;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
                break;
            }
        }
        let mut parts = request.split_whitespace();
        let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
            return Ok(()); // the wake-up call from `drop`
        };
        let (status, kind, body) = self.route(method, target);
        let mut out = reader.into_inner();
        write!(
            out,
            "HTTP/1.1 {status} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            if status == 200 { "OK" } else { "Refused" },
            body.len()
        )?;
        if method != "HEAD" {
            out.write_all(&body)?;
        }
        out.flush()
    }

    fn route(&self, method: &str, target: &str) -> Answer {
        let mut log = self.log.lock().expect("a request handler panicked");
        // A proxied request for our own address is still a local one.
        let target = target.strip_prefix(&self.base).unwrap_or(target);
        if method == "CONNECT" || !target.starts_with('/') {
            log.outside.push(target.to_string());
            return (
                403,
                "text/plain",
                b"install-crash-test: nothing leaves this machine".to_vec(),
            );
        }
        let parts: Vec<&str> = target.trim_matches('/').split('/').collect();
        match parts[..] {
            ["index", "config.json"] => {
                let body = format!("{{\"dl\":\"{}/crates/{{crate}}/{{version}}\"}}", self.base);
                (200, JSON, body.into_bytes())
            }
            ["index", .., name] => {
                log.looked_up.push(name.to_string());
                found("text/plain", self.crates_index(name))
            }
            ["crates", name, version] => {
                let release =
                    self.offered(Index::Public).find(|r| (r.name, r.version) == (name, version));
                if release.is_some() {
                    log.downloaded.push(format!("{name} {version}"));
                }
                found(BYTES, release.map(crate_file))
            }
            [index @ ("simple" | "internal"), name] => {
                log.looked_up.push(name.to_string());
                found(SIMPLE, self.python_index(index, name))
            }
            ["npm", name] => {
                log.looked_up.push(name.to_string());
                found(JSON, self.npm_index(name))
            }
            ["npm", name, "-", file] => {
                let release = self
                    .offered(Index::Public)
                    .find(|r| r.name == name && file == format!("{name}-{}.tgz", r.version));
                if let Some(r) = release {
                    log.downloaded.push(format!("{} {}", r.name, r.version));
                }
                found(BYTES, release.map(npm_file))
            }
            ["files", index, file] => {
                let release = self.offered(which(index)).find(|r| python_file(r).0 == file);
                if let Some(r) = release {
                    log.downloaded.push(format!("{} {}", r.name, r.version));
                }
                found(BYTES, release.map(|r| python_file(r).1))
            }
            _ => {
                log.unknown.push(format!("{method} {target}"));
                (404, "text/plain", Vec::new())
            }
        }
    }

    fn offered(&self, index: Index) -> impl Iterator<Item = &'static Release> {
        let attack = self.attack.load(Ordering::SeqCst);
        self.releases.iter().filter(move |r| r.index == index && (attack || !r.arrives_later))
    }

    fn published(&self, r: &Release) -> String {
        stamp(self.started - r.age * 3_600)
    }

    fn crates_index(&self, name: &str) -> Option<Vec<u8>> {
        let attack = self.attack.load(Ordering::SeqCst);
        let lines: Vec<String> = self
            .offered(Index::Public)
            .filter(|r| r.name == name)
            .map(|r| {
                let deps: Vec<String> = r
                    .deps
                    .iter()
                    .map(|d| {
                        format!(
                            "{{\"name\":\"{d}\",\"req\":\"^1\",\"features\":[],\"optional\":false,\
                             \"default_features\":true,\"target\":null,\"kind\":\"normal\"}}"
                        )
                    })
                    .collect();
                format!(
                    "{{\"name\":\"{name}\",\"vers\":\"{}\",\"deps\":[{}],\"cksum\":\"{}\",\
                     \"features\":{{}},\"yanked\":{},\"pubtime\":\"{}\"}}\n",
                    r.version,
                    deps.join(","),
                    sha256_hex(&crate_file(r)),
                    attack && r.yanked_later,
                    self.published(r),
                )
            })
            .collect();
        (!lines.is_empty()).then(|| lines.concat().into_bytes())
    }

    fn npm_index(&self, name: &str) -> Option<Vec<u8>> {
        let releases: Vec<_> = self.offered(Index::Public).filter(|r| r.name == name).collect();
        // The cases list the versions of a package from old to new.
        let (first, latest) = (releases.first()?, releases.last()?);
        let versions: Vec<String> = releases
            .iter()
            .map(|r| {
                format!(
                    "\"{0}\":{{{1},\"dist\":{{\"tarball\":\"{2}/npm/{name}/-/{name}-{0}.tgz\",\
                     \"integrity\":\"{3}\"}}}}",
                    r.version,
                    npm_manifest(r),
                    self.base,
                    sha256_integrity(&npm_file(r)),
                )
            })
            .collect();
        let times: Vec<String> = releases
            .iter()
            .map(|r| format!("\"{}\":\"{}\"", r.version, self.published(r)))
            .collect();
        Some(
            format!(
                "{{\"name\":\"{name}\",\"dist-tags\":{{\"latest\":\"{}\"}},\"versions\":{{{}}},\
                 \"modified\":\"{m}\",\"time\":{{\"created\":\"{}\",\"modified\":\"{m}\",{}}}}}",
                latest.version,
                versions.join(","),
                self.published(first),
                times.join(","),
                m = self.published(latest),
            )
            .into_bytes(),
        )
    }

    fn python_index(&self, index: &str, name: &str) -> Option<Vec<u8>> {
        let releases: Vec<_> = self.offered(which(index)).filter(|r| r.name == name).collect();
        let versions: Vec<String> = releases.iter().map(|r| format!("\"{}\"", r.version)).collect();
        let files: Vec<String> = releases
            .iter()
            .map(|r| {
                let (file, body) = python_file(r);
                format!(
                    "{{\"filename\":\"{file}\",\"url\":\"{}/files/{index}/{file}\",\"size\":{},\
                     \"hashes\":{{\"sha256\":\"{}\"}},\"upload-time\":\"{}\"}}",
                    self.base,
                    body.len(),
                    sha256_hex(&body),
                    self.published(r),
                )
            })
            .collect();
        (!files.is_empty()).then(|| {
            format!(
                "{{\"meta\":{{\"api-version\":\"1.1\"}},\"name\":\"{name}\",\"versions\":[{}],\"files\":[{}]}}",
                versions.join(","),
                files.join(",")
            )
            .into_bytes()
        })
    }
}

fn which(index: &str) -> Index {
    if index == "internal" { Index::Internal } else { Index::Public }
}

fn found(kind: &'static str, body: Option<Vec<u8>>) -> Answer {
    match body {
        Some(body) => (200, kind, body),
        None => (404, "text/plain", Vec::new()),
    }
}
