use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use nexus_agents::Agent;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite};

use super::{prepare_copilot_probe, prepare_copilot_run};
use crate::agents::acp_probe::{self, Peer, setting};
use crate::models::{Effort, Model};
use crate::probe::{self, End};

pub(super) async fn discover(
    program: &Path,
    path: &str,
    env: Option<&HashMap<String, String>>,
) -> io::Result<Option<Vec<Model>>> {
    let mut env = env.cloned().unwrap_or_else(|| std::env::vars().collect());
    env.insert("PATH".into(), path.into());
    let files = prepare_copilot_run(&mut env)?;
    prepare_copilot_probe(&mut env);
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut command = crate::command(program);
    command.args(["--acp"]).env_clear().envs(env).current_dir(files.path());
    let command = probe::command_async(Agent::Copilot, command, false, deadline, End::Immediate).await?;
    let (mut child, mut peer) = acp_probe::spawn(command.into(), deadline)?;
    let mut models = None;
    let discovered = tokio::time::timeout_at(deadline.into(), models_on(&mut peer, files.path(), &mut models)).await;
    let _ = child.kill().await;
    discovered.unwrap_or(Ok(()))?;
    Ok(models)
}

async fn models_on(
    peer: &mut Peer<impl AsyncWrite + Unpin, impl AsyncBufRead + Unpin>,
    cwd: &Path,
    catalog: &mut Option<Vec<Model>>,
) -> io::Result<()> {
    if peer.initialize(json!({})).await?.is_none() {
        return Ok(());
    }
    let Some(open) = peer.open(cwd).await?.result() else {
        return Ok(());
    };
    let Some(session) = open["sessionId"].as_str() else {
        return Ok(());
    };
    let models = catalog.insert(read_models(&open));
    let current = setting(&open, "model").and_then(|model| model["currentValue"].as_str());
    for model in models {
        if Some(model.id.as_str()) == current {
            model.efforts = efforts(&open);
            continue;
        }
        if let Some(snapshot) = peer
            .ask(
                "session/set_config_option",
                json!({
                    "sessionId":session,"configId":"model","value":model.id
                }),
            )
            .await?
            .result()
            && setting(&snapshot, "model").and_then(|model| model["currentValue"].as_str()) == Some(&model.id)
        {
            model.efforts = efforts(&snapshot);
        }
    }
    Ok(())
}

fn read_models(reply: &Value) -> Vec<Model> {
    let mut seen = HashSet::new();
    setting(reply, "model")
        .and_then(|model| model["options"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model["value"].as_str()?;
            seen.insert(id).then(|| Model {
                id: id.into(),
                name: model["name"].as_str().unwrap_or(id).into(),
                efforts: Vec::new(),
                synthetic_default: false,
                resolved_id: None,
                fast: false,
            })
        })
        .collect()
}

fn efforts(reply: &Value) -> Vec<Effort> {
    setting(reply, "reasoning_effort")
        .and_then(|effort| effort["options"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|option| option["value"].as_str().and_then(Effort::parse))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    #[tokio::test]
    async fn cancelling_a_late_effort_lookup_keeps_the_opened_catalog() {
        let (client, stub) = tokio::io::duplex(4096);
        let (input, output) = tokio::io::split(client);
        let mut peer = Peer::new(output, BufReader::new(input));
        let (requests, mut replies) = tokio::io::split(stub);
        let mut requests = BufReader::new(requests).lines();
        let stub = async {
            for (method, result) in [
                ("initialize", json!({"protocolVersion":1})),
                (
                    "session/new",
                    json!({"sessionId":"fixture","configOptions":[
                        {"id":"model","currentValue":"first","options":[{"value":"first"},{"value":"second"}]},
                        {"id":"reasoning_effort","options":[{"value":"low"}]},
                    ]}),
                ),
            ] {
                let line = requests
                    .next_line()
                    .await
                    .expect("read ACP request")
                    .expect("request line");
                let request: Value = serde_json::from_str(&line).expect("ACP request JSON");
                assert_eq!(request["method"], method);
                let reply = json!({"jsonrpc":"2.0","id":request["id"],"result":result,"error":null});
                replies
                    .write_all(format!("{reply}\n").as_bytes())
                    .await
                    .expect("reply to ACP request");
            }
            let pending = requests
                .next_line()
                .await
                .expect("read ACP request")
                .expect("request line");
            let pending: Value = serde_json::from_str(&pending).expect("effort request JSON");
            assert_eq!(pending["method"], "session/set_config_option");
        };

        let mut catalog = None;
        tokio::select! {
            () = stub => (),
            result = models_on(&mut peer, Path::new("/fixture"), &mut catalog) => panic!("effort request ended: {result:?}"),
        }
        let models = catalog.expect("the catalog arrived before the cancelled effort request");
        assert_eq!(
            models.iter().map(|model| model.id.as_str()).collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(models[0].efforts, [Effort::Low]);
        assert!(models[1].efforts.is_empty());
    }

    #[test]
    fn catalog_deduplicates_auto_and_accepts_models_with_no_effort_option() {
        let free = json!({"configOptions":[{"id":"model","currentValue":"auto",
            "options":[{"value":"auto","name":"Auto"},{"value":"auto","name":"Auto"}]}]});
        let models = read_models(&free);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "auto");
        assert!(efforts(&free).is_empty());
    }

    #[test]
    fn the_options_reported_by_a_model_supply_its_reasoning_levels() {
        let reply = |choices: &[&str]| {
            json!({"configOptions":[{"id":"reasoning_effort",
            "options": choices.iter().map(|choice| json!({"value":choice})).collect::<Vec<_>>()}]})
        };
        assert_eq!(
            efforts(&reply(&["low", "medium", "high", "xhigh", "max"])),
            [Effort::Low, Effort::Medium, Effort::High, Effort::Xhigh, Effort::Max]
        );
        assert_eq!(efforts(&reply(&["low", "medium"])), [Effort::Low, Effort::Medium]);
    }
}
