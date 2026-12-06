//! The CLI sends nothing anywhere: no crate it ships can make a network request, and
//! `scripts/check-house.sh` keeps sockets out of its own code. The one process it starts is
//! Apple's `cktool`, held there too.

use std::process::Command;

/// Crates whose only job is talking HTTP or a socket protocol on top of it. Any of them in the
/// shipped tree means some code path could phone out.
const NETWORK_CLIENTS: &[&str] = &[
    "attohttpc",
    "awc",
    "curl",
    "curl-sys",
    "ehttp",
    "h2",
    "h3",
    "http-client",
    "hyper",
    "isahc",
    "minreq",
    "quinn",
    "reqwest",
    "surf",
    "tokio-tungstenite",
    "tungstenite",
    "ureq",
];

/// Every crate built into the binary on any platform, leaving out dev and build dependencies.
fn shipped_crates() -> Vec<String> {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--package",
            "sync-bench",
            "--edges",
            "normal",
            "--target",
            "all",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .output()
        .unwrap_or_else(|error| panic!("couldn't run cargo tree for sync-bench: {error}"));

    let succeeded = output.status.success();
    assert!(
        succeeded,
        "cargo tree for sync-bench failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn no_shipped_crate_is_a_network_client() {
    let mut clients: Vec<String> = shipped_crates()
        .into_iter()
        .filter(|name| NETWORK_CLIENTS.contains(&name.as_str()))
        .collect();
    clients.sort();
    clients.dedup();

    assert!(
        clients.is_empty(),
        "The free CLI sends nothing anywhere, but it now ships {clients:?}. Find what \
         pulled it in with `cargo tree -p sync-bench -i <crate>` and drop that dependency or the \
         feature that brings it."
    );
}

#[test]
fn the_tree_it_checks_is_the_real_one() {
    let crates = shipped_crates();

    assert!(
        crates.iter().any(|name| name == "clap"),
        "cargo tree didn't list clap, so the network check above read the wrong tree: {crates:?}"
    );
}
