use super::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[test]
fn default_uses_the_opening_model_and_its_own_levels() {
    let opened = json!({"sessionId":"fixture","configOptions":[
        {"id":"model","currentValue":"second","options":[
            {"value":"first","name":"First","_meta":{"thinking_levels":["off","high","future"]}},
            {"value":"second","name":"Second"},
            {"value":"third"},
            {"value":"fourth","_meta":{"thinking_levels":[]}}
        ]},
        {"id":"thinking","options":[{"value":"low"},{"value":"medium"}]}
    ]});
    let models = read_models(&opened);
    let efforts = |id| {
        models
            .iter()
            .find(|model| model.id == id)
            .expect("model fixture")
            .efforts
            .as_slice()
    };
    assert_eq!(models[0].id, "second");
    assert_eq!(efforts("second"), [Effort::Low, Effort::Medium]);
    assert_eq!(efforts("first"), [Effort::Disabled, Effort::High]);
    assert!(efforts("third").is_empty());
    assert!(efforts("fourth").is_empty());
    let mut changed = opened;
    changed["configOptions"][0]["currentValue"] = json!("fourth");
    assert!(read_models(&changed)[0].efforts.is_empty());
    changed["configOptions"][0]["currentValue"] = Value::Null;
    assert!(read_models(&changed).is_empty());
}

#[tokio::test]
async fn a_stored_key_and_an_unavailable_sign_in_do_not_open_a_session() {
    async fn check(state: &str, authenticated: bool, expected: &str) {
        let (client, stub) = tokio::io::duplex(4096);
        let (read, write) = tokio::io::split(client);
        let mut peer = Peer::new(write, BufReader::new(read));
        let (read, mut write) = tokio::io::split(stub);
        let mut requests = BufReader::new(read).lines();
        let fixture = async {
            for (method, result) in [
                ("initialize", json!({"protocolVersion":1})),
                ("_auth/status", json!({"authState":state,"authenticated":authenticated})),
            ] {
                let line = requests.next_line().await.expect("read request").expect("request line");
                let request: Value = serde_json::from_str(&line).expect("request JSON");
                assert_eq!(request["method"], method);
                if method == "initialize" {
                    assert_eq!(
                        request["params"]["clientCapabilities"]["_meta"]["auth-status-cli-oidc"],
                        true
                    );
                }
                let response = json!({"jsonrpc":"2.0","id":request["id"],"result":result});
                write
                    .write_all(format!("{response}\n").as_bytes())
                    .await
                    .expect("write response");
            }
            assert!(
                requests.next_line().await.expect("read remaining requests").is_none(),
                "a session was opened"
            );
        };
        let discover = async move { open_catalog(&mut peer, Path::new("/fixture")).await };
        let ((), result) = tokio::join!(fixture, discover);
        assert!(
            result
                .expect_err("authentication refused the probe")
                .to_string()
                .contains(expected)
        );
    }
    check("os_keyring", true, "Use a Mistral plan sign-in").await;
    check("vibe_home_env_file", true, "Use a Mistral plan sign-in").await;
    check("signed_out", false, "It asks for a Mistral sign-in").await;
}
