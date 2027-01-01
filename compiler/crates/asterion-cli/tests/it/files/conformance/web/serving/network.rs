//! Programs that are both sides of their connections. Each checks what it sees, and says at its end that all of it
//! holds.

use super::programs::Run;

/// Runs a program of `programs/`.
fn holds(name: &str, source: &str) {
    let Run { printed, problems } = Run::of(name, source);
    assert_eq!(printed, "all of it holds\n", "{problems}");
}

// [PRG-17], [PRG-182]
#[test]
fn connections_carry_lines_and_bytes_and_have_limits() {
    holds("network_tcp", include_str!("../programs/tcp.ast"));
}

// [PRG-19], [PRG-62], [PRG-63], [PRG-183], [PRG-189], [PRG-194]
#[test]
fn a_service_keeps_its_limits_whatever_a_client_sends() {
    holds("network_service", include_str!("../programs/service.ast"));
}

// [PRG-18], [PRG-19]
#[test]
fn a_small_body_is_read_before_the_function_and_a_large_one_by_it() {
    holds("network_bodies", include_str!("../programs/bodies.ast"));
}

// [PRG-186], [PRG-187], [PRG-188]
#[test]
fn a_client_keeps_connections_and_goes_through_proxies() {
    holds("network_client", include_str!("../programs/client.ast"));
}
