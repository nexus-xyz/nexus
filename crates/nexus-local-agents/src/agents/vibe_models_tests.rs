use super::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[test]
fn default_uses_the_opening_model_and_its_own_levels() {
    let opened = json!({"sessionId":"fixture","configOptions":[
        {"id":"model","currentValue":"second","options":[
            {"value":"first","name":"First","_meta":{"thinking_levels":["off","high","future"]}},
            {"value":"second","name":"Second","_meta":{"thinking_levels":null}},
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
    changed["configOptions"][0]["currentValue"] = json!("no-longer-available");
    let available = read_models(&changed);
    assert_eq!(available[0].resolved_id.as_deref(), Some("no-longer-available"));
    assert!(available[0].efforts.is_empty());
    assert_eq!(available[1].id, "first");
    assert_eq!(available[1].efforts, [Effort::Disabled, Effort::High]);
    changed["configOptions"][0]["currentValue"] = Value::Null;
    assert!(read_models(&changed).is_empty());
}

#[tokio::test]
async fn the_catalog_uses_session_new_and_reports_vibes_sign_in_request() {
    for (mut opening, expected) in [
        (json!({"result":{"sessionId":"fixture"}}), Ok("fixture")),
        (
            json!({"error":{"code":-32000,"message":"Please sign in."}}),
            Err(SIGN_IN),
        ),
        (json!({"error":{"code":-32603},"result":null}), Err(NO_CATALOG)),
    ] {
        let (client, stub) = tokio::io::duplex(4096);
        let (read, write) = tokio::io::split(client);
        let mut peer = Peer::new(write, BufReader::new(read));
        let (read, mut write) = tokio::io::split(stub);
        let mut requests = BufReader::new(read).lines();
        let fixture = async {
            for (method, mut response) in [
                ("initialize", json!({"result":{"protocolVersion":1}})),
                ("session/new", std::mem::take(&mut opening)),
            ] {
                let line = requests.next_line().await.expect("read request").expect("request line");
                let request: Value = serde_json::from_str(&line).expect("request JSON");
                assert_eq!(request["method"], method);
                if method == "session/new" {
                    assert_eq!(request["params"]["mcpServers"], json!([]));
                }
                response["id"] = request["id"].clone();
                response["jsonrpc"] = json!("2.0");
                write
                    .write_all(format!("{response}\n").as_bytes())
                    .await
                    .expect("write response");
            }
        };
        let discover = open_catalog(&mut peer, Path::new("/fixture"));
        let ((), result) = tokio::join!(fixture, discover);
        match expected {
            Ok(session) => assert_eq!(result.expect("opened fixture")["sessionId"], session),
            Err(problem) => assert_eq!(result.expect_err("catalog open failed").to_string(), problem),
        }
    }
}
