//! A restarted server is the server the test spawned, extra settings and all
//! (openspec AX.107). No browser: the server and its hidden launcher are enough.

use skylander_e2e_tests::{TestServer, paired_client};

/// Whether the figure list calls Fright Rider unplaceable: it does when the
/// server makes files only for the kinds a real emulator is given.
async fn refuses_a_new_kind(server: &TestServer) -> bool {
    let figures: Vec<serde_json::Value> = paired_client(&server.url)
        .await
        .expect("pair")
        .get(format!("{}/api/figures", server.url))
        .send()
        .await
        .expect("the figure list")
        .json()
        .await
        .expect("figures");
    let rider = figures
        .iter()
        .find(|f| f["canonical_name"] == "Fright Rider")
        .expect("Fright Rider is listed");
    !rider["unavailable"].is_null()
}

/// `restart_server` once started the second server without these.
#[tokio::test(flavor = "current_thread")]
#[ignore = "starts the server and its hidden launcher"]
async fn a_restart_keeps_the_servers_own_environment() {
    let pack = tempfile::tempdir().unwrap();
    let mut server = TestServer::spawn_with_pack_and_real_kinds(pack.path()).expect("spawn");
    assert!(refuses_a_new_kind(&server).await, "the setting never held");

    server.restart_server().expect("restart");
    assert!(
        refuses_a_new_kind(&server).await,
        "the restarted server makes every kind"
    );
}

/// The settings written into its `.env.dev`: here the real-emulator driver over
/// an RPCS3 folder that isn't there, which refuses a launch. The mock takes it.
#[tokio::test(flavor = "current_thread")]
#[ignore = "starts the server and its hidden launcher"]
async fn a_restart_keeps_the_env_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let mut server = TestServer::spawn_on_rpcs3_folder(&tmp.path().join("rpcs3")).expect("spawn");
    server.restart_server().expect("restart");

    let reply = paired_client(&server.url)
        .await
        .expect("pair")
        .post(format!("{}/api/launch", server.url))
        .json(&serde_json::json!({ "serial": "BLUS30968" }))
        .send()
        .await
        .expect("launch");
    let status = reply.status();
    let body = reply.text().await.unwrap_or_default();
    assert!(
        !status.is_success() && body.contains("RPCS3 folder is missing"),
        "the launch: {status} {body}"
    );
}
