use truenas_exporter::config::Config;

#[test]
fn test_config_load() {
    // This assumes config/Default.toml exists relative to where cargo test is run
    let config_res = Config::load("config/Default.toml");
    assert!(config_res.is_ok(), "Failed to load default config");
}

#[tokio::test]
async fn nfs3_accepts_older_nested_and_current_rmtab_responses() {
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{json, Value};
    use tokio::net::TcpListener;
    use tokio_tungstenite::{accept_async, tungstenite::Message};
    use truenas_exporter::{config::TrueNasConfig, truenas::TrueNasClient};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let mock = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(socket).await.unwrap();
        ws.next().await.unwrap().unwrap();
        ws.send(Message::Text(json!({"msg":"connected"}).to_string().into()))
            .await
            .unwrap();

        for (method, result) in [
            ("auth.login_with_api_key", json!(true)),
            (
                "nfs.get_nfs3_clients",
                json!([{"id":"legacy-client","info":{
                    "address":"192.0.2.40","name":"old-client","status":"confirmed",
                    "seconds from last renew":42
                }}]),
            ),
            (
                "nfs.get_nfs3_clients",
                json!([{"ip":"192.0.2.50","export":"/mnt/test/share"}]),
            ),
        ] {
            let message = ws.next().await.unwrap().unwrap();
            let request: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
            assert_eq!(request["method"], method);
            ws.send(Message::Text(
                json!({"id":request["id"],"msg":"result","result":result})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        }
    });

    let config: TrueNasConfig = serde_json::from_value(json!({
        "host": host,
        "api_key": "test-key",
        "use_tls": false,
        "verify_ssl": false,
    }))
    .unwrap();
    let client = TrueNasClient::new(config);
    let older = client.query_nfs3_clients().await.unwrap();
    assert_eq!(older[0].id, "legacy-client");
    assert_eq!(older[0].info.seconds_since_renew, 42);
    let current = client.query_nfs3_clients().await.unwrap();
    assert_eq!(current[0].info.address, "192.0.2.50");
    mock.await.unwrap();
}
