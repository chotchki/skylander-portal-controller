//! Ports: the server chooses its own, one it can't have fails the spawn at
//! once, and a restart waits for its old one. No browser: nothing here needs
//! more than the server and its hidden launcher.

use std::net::TcpListener;
use std::time::{Duration, Instant};

use skylander_e2e_tests::TestServer;

/// `host:port` of a server's URL.
fn authority(url: &str) -> &str {
    url.trim_start_matches("http://").split('/').next().unwrap()
}

#[tokio::test]
#[ignore = "starts the server and its hidden launcher"]
async fn the_server_chooses_its_port_and_tells_everyone() {
    let server = TestServer::spawn().expect("spawn");

    let env = std::fs::read_to_string(server.dev_data_dir().with_file_name(".env.dev")).unwrap();
    assert!(env.lines().any(|l| l == "BIND_PORT=0"), "{env}");

    let (_, port) = authority(&server.url).rsplit_once(':').unwrap();
    assert_ne!(port, "0");
    // The QR's URL carries the port the server got, not the one it asked for.
    let (_, qr_port) = authority(&server.join_url).rsplit_once(':').unwrap();
    assert_eq!(qr_port, port, "{} vs {}", server.join_url, server.url);

    server.phone_url().await.expect("the server answers there");
}

#[test]
#[ignore = "starts the server and its hidden launcher"]
fn a_port_somebody_holds_fails_the_spawn_at_once_and_names_the_bind() {
    // A first server says which address they bind.
    let first = TestServer::spawn().expect("spawn");
    let host = authority(&first.url).rsplit_once(':').unwrap().0;
    let holder = TcpListener::bind((host, 0)).expect("hold a port there");
    let held = holder.local_addr().unwrap();

    // The first spawn built the server, so this one is only its start.
    let start = Instant::now();
    let e = match TestServer::spawn_on_port(held.port()) {
        Ok(s) => panic!("served {} on a held port", s.url),
        Err(e) => e.to_string(),
    };
    let took = start.elapsed();
    eprintln!("the failed spawn took {took:?}");
    assert!(e.contains(&format!("bind {held}")), "{e}");
    assert!(took < Duration::from_secs(30), "took {took:?}");
}

#[tokio::test]
#[ignore = "starts the server and its hidden launcher"]
async fn a_restart_waits_for_the_port_it_had() {
    let mut server = TestServer::spawn().expect("spawn");
    let url = server.url.clone();

    server.kill_server();
    let mut holder = Some(TcpListener::bind(authority(&url)).expect("take the port"));
    let mut refused = 0;
    server
        .restart_server_with(|| {
            refused += 1;
            holder = None;
        })
        .expect("restart once the port is free");

    assert_eq!(refused, 1, "the port was held for the first try only");
    assert_eq!(server.url, url, "phones keep the old page");
    server.phone_url().await.expect("the server answers there");
}
