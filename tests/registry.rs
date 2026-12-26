//! The dead end for everything that tries to leave the machine, asked directly.

use std::io::{Read, Write};
use std::net::TcpStream;

use install_crash_test::registry::Registry;
use install_crash_test::runner::find_case;

/// Sends one request line and returns the whole answer.
fn ask(registry: &Registry, request: &str) -> String {
    let address = registry.url().strip_prefix("http://").unwrap();
    let mut stream = TcpStream::connect(address).unwrap();
    write!(stream, "{request} HTTP/1.1\r\nHost: test\r\n\r\n").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn requests_to_other_machines_are_refused_and_recorded() {
    let registry = Registry::start(find_case("plain-install").unwrap().releases).unwrap();
    for request in ["CONNECT example.invalid:443", "GET http://example.invalid/simple/x"] {
        let answer = ask(&registry, request);
        assert!(answer.starts_with("HTTP/1.1 403 "), "{answer}");
        assert!(answer.ends_with("nothing leaves this machine"), "{answer}");
    }
    let log = registry.log();
    assert_eq!(log.outside, ["example.invalid:443", "http://example.invalid/simple/x"]);
    assert!(log.unknown.is_empty() && log.looked_up.is_empty() && log.downloaded.is_empty());
}

#[test]
fn requests_the_registry_does_not_know_are_recorded() {
    let registry = Registry::start(find_case("plain-install").unwrap().releases).unwrap();
    assert!(ask(&registry, "POST /npm/-/something/new").starts_with("HTTP/1.1 404 "));
    let log = registry.log();
    assert_eq!(log.unknown, ["POST /npm/-/something/new"]);
    assert!(log.outside.is_empty());
}

#[test]
fn a_release_exists_only_once_the_attack_has_begun() {
    let registry = Registry::start(find_case("hijacked-build").unwrap().releases).unwrap();
    let bad = "GET /npm/ict-demo-lib/-/ict-demo-lib-1.0.1.tgz";
    assert!(!ask(&registry, "GET /npm/ict-demo-lib").contains("1.0.1"));
    assert!(ask(&registry, "GET /npm/ict-demo-lib").contains("1.0.0"));
    assert!(ask(&registry, bad).starts_with("HTTP/1.1 404 "));
    assert!(registry.log().downloaded.is_empty());
    registry.begin_attack();
    assert!(ask(&registry, "GET /npm/ict-demo-lib").contains("1.0.1"));
    assert!(ask(&registry, "HEAD /npm/ict-demo-lib").ends_with("\r\n\r\n"));
}
