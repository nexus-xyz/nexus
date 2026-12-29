use super::*;

#[test]
fn a_message_is_cut_and_names_its_files_without_their_folders() {
    let long = "é".repeat(MAX_MESSAGE + 50);
    let read = message(&format!(
        "{long}{FILES}\n- /home/ada/.nexus/attachments/t_1/1-notes.pdf"
    ))
    .expect("message");
    assert_eq!(read.matches('é').count(), MAX_MESSAGE);
    assert!(read.contains("Attached file: 1-notes.pdf"), "{read}");
    assert!(!read.contains("/home/ada"), "{read}");
    assert_eq!(message("  \n"), None);
    assert_eq!(message("/review the last commit"), None);
}

#[test]
fn only_a_usable_title_is_taken_from_an_answer() {
    assert_eq!(title_in("\nFix login on phones.\n"), Some("Fix login on phones".into()));
    assert_eq!(
        title_in("Title: \"Fix login on phones\""),
        Some("Fix login on phones".into())
    );
    assert_eq!(title_in(""), None);
    assert_eq!(title_in(&"I can help you with that login page. ".repeat(4)), None);
}

#[test]
fn codex_names_with_the_newest_luna_it_offers() {
    let models = json!({ "data": [
        { "id": "gpt-6-sol" }, { "id": "gpt-5.6-luna" }, { "id": "gpt-6-luna" }, { "id": "gpt-7-luna", "hidden": true },
    ]});
    assert_eq!(codex_model(&models), Some("gpt-6-luna"));
    assert_eq!(codex_model(&json!({ "data": [{ "id": "gpt-6-sol" }] })), None);
}

#[test]
fn gateway_names_with_the_cheapest_model_the_organization_allows() {
    let model = |id: &str, allowed: bool, input: f64, output: f64| {
        json!({ "id": id, "allowed": allowed, "status": "supported", "surfaces": ["chat"],
                "pricing": { "input": input, "output": output } })
    };
    let mut models = json!({ "data": [
        model("anthropic/claude-haiku-5.5", true, 0.1, 0.5),
        model("deepseek/deepseek-v4-flash-0731", true, 0.05, 0.2),
        // Cheaper, but of no family that names sessions.
        model("other/tiny-1", true, 0.01, 0.01),
    ]});
    assert_eq!(gateway_model(&models), Some("deepseek/deepseek-v4-flash-0731"));
    models["data"][1]["allowed"] = false.into();
    assert_eq!(gateway_model(&models), Some("anthropic/claude-haiku-5.5"));
    models["data"][0]["allowed"] = false.into();
    assert_eq!(gateway_model(&models), None);
}

/// A Gateway that answers a model list, then a chat completion, and hands back what it was sent.
fn fake_gateway() -> (String, std::thread::JoinHandle<Vec<String>>) {
    use std::io::{BufRead as _, Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let answers = [
        json!({ "data": [{ "id": "deepseek/deepseek-v4-flash-0731", "pricing": { "input": 0.1, "output": 0.2 } }] }),
        json!({ "choices": [{ "message": { "role": "assistant", "content": "Fix login on phones" } }] }),
    ];
    let server = std::thread::spawn(move || {
        let answer = |body: Value| {
            let (stream, _) = listener.accept().expect("connection");
            let mut stream = std::io::BufReader::new(stream);
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).expect("head");
                if line.trim().is_empty() {
                    break;
                }
                let line = line.to_ascii_lowercase();
                if let Some(said) = line.strip_prefix("content-length:") {
                    length = said.trim().parse().expect("length");
                }
                head.push_str(&line);
            }
            let mut sent = vec![0; length];
            stream.read_exact(&mut sent).expect("body");
            let body = body.to_string();
            let head_out = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length:";
            write!(stream.get_mut(), "{head_out} {}\r\n\r\n{body}", body.len()).expect("answer");
            format!("{head}{}", String::from_utf8_lossy(&sent))
        };
        answers.into_iter().map(answer).collect()
    });
    (url, server)
}

#[tokio::test]
async fn nexus_agents_session_is_named_through_gateway_with_its_own_sign_in() {
    let (url, server) = fake_gateway();
    let env = [("NEXUS_API_KEY", "nxs_session"), ("NEXUS_URL", url.as_str())];
    let spawn = Spawn {
        program: "nexus".into(),
        args: vec![],
        env: env.map(|(name, value)| (name.to_string(), value.to_string())).into(),
        cwd: "/".into(),
    };
    let title = gateway(&spawn, "The first message").await;
    let sent = server.join().expect("server");
    assert_eq!(title.as_deref(), Some("Fix login on phones"));
    assert!(
        sent.iter()
            .all(|request| request.contains("authorization: bearer nxs_session"))
    );
    assert!(sent[1].starts_with("post /v1/chat/completions"), "{}", sent[1]);
    assert!(sent[1].contains("deepseek/deepseek-v4-flash-0731"), "{}", sent[1]);
}

#[test]
fn no_name_and_no_text_for_the_model_shows_a_key() {
    // Made up. The last two are no `redact_shapes` shape.
    let keys = [
        "ghp_abcdefghijklmnopqrstu".to_string(),
        "sk-abcdefghijklmnop".to_string(),
        "AKIAIOSFODNN7EXAMPLE".to_string(),
        format!("{}-0123456789-abc", "xoxb"),
    ];
    for key in keys {
        let said = format!("Deploy fails with {key}, check why");
        let clean = "Deploy fails with [redacted], check why";
        assert_eq!(crate::title_of(&said), clean);
        assert_eq!(title_in(&said).as_deref(), Some(clean));
        let branch = crate::branch_for("nexus/", &said, "t_0123456789ab");
        assert_eq!(branch, "nexus/deploy-fails-with-redacted-check-89ab");
        let read = message(&said).expect("message");
        assert!(read.contains(clean), "{read}");

        // A cut must not leave a part of the key.
        let start = &key[..12];
        let late = format!("{} {key}", "a".repeat(MAX_MESSAGE - 14));
        assert!(!message(&late).expect("message").contains(start), "{key}");
        let late = format!("{} {key}", "a".repeat(45));
        assert!(!crate::title_of(&late).contains(start), "{key}");

        // Nothing is left to name: the cleaned first words stay.
        assert_eq!(title_in(&key), None);
        assert_eq!(message(&key), None);
        assert_eq!(crate::title_of(&key), "[redacted]");
    }
    assert_eq!(
        title_in("Fix the expired login token").as_deref(),
        Some("Fix the expired login token")
    );
}

/// The app's own folders, with the person's sign-in, are closed to every start of an agent.
#[cfg(unix)]
#[tokio::test]
async fn the_cli_that_names_starts_in_the_agent_sandbox_or_not_at_all() {
    crate::agent_sandbox::tests::install_fixture();
    let folder = tempfile::tempdir().expect("folder");
    let program = folder.path().join("agent-sandbox-probe-test");
    crate::process::write_fake_script(
        &program,
        r#"#!/bin/sh
cat > /dev/null
printf '{"type":"result","subtype":"success","is_error":false,"result":"box %s"}\n' "$SANDBOXED"
"#,
    );
    let mut spawn = Spawn {
        program,
        args: vec![],
        env: [("PATH".to_string(), "/usr/bin:/bin".to_string())].into(),
        cwd: folder.path().into(),
    };
    let mut run = Run::default();
    let answer = run.ask(Titler::ClaudeCli, spawn.clone(), "The first message").await;
    assert_eq!(answer.as_deref(), Some("box 1"));
    run.end(true).await;

    spawn.env.insert("BLOCK_PROBE".into(), "1".into());
    let mut run = Run::default();
    assert_eq!(run.ask(Titler::ClaudeCli, spawn, "The first message").await, None);
    assert!(run.child.is_none(), "it started without its sandbox");
}
