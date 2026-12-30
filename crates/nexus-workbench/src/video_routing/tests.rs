use super::*;

#[tokio::test]
async fn discovery_and_invalid_calls_need_no_running_film() {
    let ask =
        |message: Value| async move { handle(&message, "1", |_, _| async { panic!("unexpected app work") }).await };
    let init = ask(json!({"id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], NAME);
    let list = ask(json!({"id":2,"method":"tools/list"})).await;
    for tool in list["result"]["tools"].as_array().expect("tools") {
        let name = tool["name"].as_str().expect("tool name");
        assert!(
            init["result"]["instructions"]
                .as_str()
                .is_some_and(|s| s.contains(name))
        );
        let message = json!({"id":3,"method":"tools/call","params":{"name":name}});
        let reply = handle(&message, "1", |command, args| async move {
            assert_eq!(command, name);
            assert_eq!(args, json!({}));
            Ok(json!({"error":"Allow playback first."}))
        })
        .await;
        assert_eq!(reply["result"]["content"][0]["text"], "Allow playback first.");
        assert_eq!(reply["result"]["isError"], true);
    }
    let other = ask(json!({"id":4,"method":"tools/call","params":{"name":"browser_open"}})).await;
    assert_eq!(other["result"]["isError"], true);
    assert!(
        ask(json!({"method":"tools/call","params":{"name":"video_export"}}))
            .await
            .is_null()
    );
}

#[tokio::test]
async fn refuses_a_missing_or_malformed_sheet() {
    for image in [
        Value::Null,
        json!({"data":"invalid","mimeType":"image/jpeg"}),
        json!({"data":"/9j/2Q==","mimeType":"image/png"}),
    ] {
        let message = json!({"id":1,"method":"tools/call","params":{"name":"video_frames"}});
        let reply = handle(&message, "1", |_, _| async { Ok(json!({"text":"A","image":image})) }).await;
        assert_eq!(reply["result"]["isError"], true);
    }
}
