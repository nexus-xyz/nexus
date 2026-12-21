//! Session tools on the Desktop's local session layer and the built-in engine.

use nexus_desktop_mcp::outside::{
    pull_owner::{Role, holders},
    tools::{
        ANSWER_APPROVAL, LIST, NAME, SEND, SHOW, SHOW_EVENTS, STOP, as_session, find, find_project, in_sight, listed,
        page_args, pull_arg, reject_custom_as_session, summary, text_arg, turn_page, turns,
    },
};
use nexus_workbench::{
    api::UpdateArgs,
    event::{Decision, StoredEvent, ThreadSummary, WbEvent},
    local_acp::is_custom_thread_id,
};
use serde_json::{Map, Value, json};

use super::GpuiOutside;
use crate::code_run::LocalSessions;

pub(super) async fn run(host: &GpuiOutside, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
    let engine = &host.api;
    let local = &host.sessions;
    let word = args.get("session_id").and_then(Value::as_str).unwrap_or_default();
    let custom = is_custom_thread_id(word);
    if name == ANSWER_APPROVAL {
        return answer_approval(local, word, args).await;
    }
    // Resolve canonical IDs before reading the engine, which may be the background service.
    let resolved = if custom && name != LIST {
        if name == SEND && as_session(args)?.is_some() {
            reject_custom_as_session(word)?;
        }
        Some(local.resolve(word).await?.summary)
    } else {
        None
    };
    let (mut threads, projects, facts) = engine.sessions().await?;
    let facts = facts.as_ref();
    let lookup = || match resolved {
        Some(thread) => Ok(thread),
        None => find(&threads, word).cloned(),
    };
    match name {
        LIST => {
            let as_session = as_session(args)?;
            if as_session.is_none() {
                local.append_custom(&mut threads, |session| session.summary).await;
            }
            let project = match args.get("project").and_then(Value::as_str) {
                Some(query) => Some(find_project(&projects, query)?.id.clone()),
                None => None,
            };
            let archived = args.get("archived").and_then(Value::as_bool).unwrap_or(false);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(50).clamp(1, 200) as usize;
            let rows: Vec<(ThreadSummary, Option<Role>)> = match pull_arg(args)? {
                // Archived holders too: an archived creator still names the pull request's history.
                Some(key) => holders(&threads, &key)
                    .into_iter()
                    .filter(|(thread, _)| project.as_deref().is_none_or(|id| thread.project_id == id))
                    .take(limit)
                    .map(|(thread, role)| (thread, Some(role)))
                    .collect(),
                None => listed(threads.clone(), project.as_deref(), archived, limit)
                    .into_iter()
                    .map(|thread| (thread, None))
                    .collect(),
            };
            let mut sessions: Vec<Value> = rows
                .iter()
                .map(|(thread, role)| {
                    let mut shown = summary(thread, &projects, facts);
                    if let Some(role) = role {
                        shown["pullRole"] = json!(role.as_str());
                    }
                    shown
                })
                .collect();
            if let Some((from, token)) = as_session {
                let ids: Vec<String> = rows.iter().map(|(thread, _)| thread.id.clone()).collect();
                // ponytail: a service too old for wb_session_reach gives its error as every row's reach.
                let reach = engine.session_reach(&from, &token, &ids).await;
                for (shown, id) in sessions.iter_mut().zip(&ids) {
                    shown["reach"] = match &reach {
                        Ok(reach) => reach.get(id).cloned().unwrap_or(Value::Null),
                        Err(error) => json!(error),
                    };
                }
            }
            Ok(json!({"sessions": sessions}))
        }
        SHOW => {
            let thread = lookup()?;
            let count = args.get("turns").and_then(Value::as_u64).unwrap_or(3).clamp(1, 20) as usize;
            let page = page_args(args)?;
            let events = if custom {
                let mut events = local.events(thread.id.clone(), 0).await?;
                events.drain(..events.len().saturating_sub(SHOW_EVENTS));
                events
            } else {
                engine.latest_events(thread.id.clone(), SHOW_EVENTS).await?
            };
            let mut shown = summary(&thread, &projects, facts);
            match page {
                Some((turn, part, offset)) => shown["page"] = turn_page(&events, turn, part, offset)?,
                None => {
                    shown["turns"] = Value::Array(turns(&events, count));
                    if custom {
                        let pending = local.pending_custom_approvals(thread.id).await?;
                        show_custom_activity(&mut shown, &events, &pending);
                    }
                }
            }
            Ok(shown)
        }
        SEND => {
            let thread = lookup()?;
            if let Some(project) = projects.iter().find(|project| project.id == thread.project_id) {
                in_sight(project)?;
            }
            let id = thread.id;
            let text = text_arg(args, "text")?;
            if let Some((from, token)) = as_session(args)? {
                // An agent's command: the target's inbox, as that session's, never the person's path.
                let sent = engine.send_as_session(&from, &token, &id, &text).await?;
                return Ok(json!({"sent": true, "sessionId": id, "from": from,
                                 "messageId": sent["messageId"], "status": sent["status"]}));
            }
            if custom {
                local.send(&id, &text, &Default::default(), false, None).await?;
            } else {
                engine.send_files(&id, &text, vec![], vec![]).await?;
            }
            Ok(json!({"sent": true, "sessionId": id}))
        }
        NAME => {
            let id = lookup()?.id;
            if custom {
                return Err("name_session is unavailable for custom ACP sessions.".into());
            }
            // A string sets it; "" or null clears it. The workbench refuses an invalid name or another session's.
            let name = match args.get("name") {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(name)) => name.clone(),
                Some(_) => return Err("name must be a string.".into()),
            };
            let thread = engine
                .thread_update(UpdateArgs {
                    thread_id: id,
                    name: Some(name),
                    ..UpdateArgs::default()
                })
                .await?;
            Ok(summary(&thread, &projects, facts))
        }
        STOP => {
            let id = lookup()?.id;
            local.interrupt(id.clone()).await?;
            Ok(json!({"stopped": true, "sessionId": id}))
        }
        _ => unreachable!("session tool dispatch"),
    }
}

fn show_custom_activity(shown: &mut Value, events: &[StoredEvent], available: &[String]) {
    let mut tools = Vec::new();
    let mut pending = Vec::new();
    for stored in events {
        match &stored.event {
            WbEvent::Tool { id, name, .. } => tools.push(json!({"id": id, "name": name})),
            WbEvent::Approval {
                request_id,
                tool_use_id,
                tool,
                description,
                ..
            } if available.contains(request_id) => {
                pending.push(json!({
                    "requestId": request_id, "toolCallId": tool_use_id, "tool": tool, "description": description,
                }));
            }
            _ => {}
        }
    }
    shown["toolCalls"] = json!(tools);
    shown["pendingApprovals"] = json!(pending);
}

async fn answer_approval(local: &LocalSessions, id: &str, args: &Map<String, Value>) -> Result<Value, String> {
    if !is_custom_thread_id(id) {
        return Err("answer_approval requires a custom ACP session ID.".into());
    }
    let request = text_arg(args, "request_id")?;
    let decision = match args.get("decision").and_then(Value::as_str) {
        Some("allow") => Decision::Allow,
        Some("deny") => Decision::Deny,
        _ => return Err("decision must be allow or deny.".into()),
    };
    for option in ["message", "suggestion", "answers"] {
        if args.contains_key(option) {
            return Err(format!("Custom ACP approvals do not support {option}."));
        }
    }
    local.approve(id.into(), request, decision, None, None, None).await?;
    Ok(json!({"answered": true, "sessionId": id}))
}
