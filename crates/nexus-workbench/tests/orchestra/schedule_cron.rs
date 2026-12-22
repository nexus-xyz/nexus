//! An agent's cron schedule in an explicit IANA zone, through the tools as an agent calls them: it becomes a local
//! bot's trigger, off; the card shows its cron line and zone; and only the person's click turns it on. A fake
//! Gateway keeps the bots and their triggers in memory.

use std::sync::{Arc, Mutex};

use super::*;
use nexus_workbench::schedules::Clock;
use nexus_workbench::schedules::approval::ACTION;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The bots and triggers the fake Gateway keeps, and each write it took (`VERB path`).
#[derive(Default)]
struct Bots {
    bots: Vec<Value>,
    triggers: Vec<Value>,
    writes: Vec<String>,
    next: u32,
}

impl Bots {
    fn answer(&mut self, verb: &str, path: &str, body: Value) -> (u16, Value) {
        let parts: Vec<&str> = path
            .trim_start_matches("/v1/bots")
            .split('/')
            .filter(|p| !p.is_empty())
            .collect();
        if verb != "GET" {
            self.writes.push(format!("{verb} {path}"));
        }
        self.next += 1;
        let made = self.next;
        match (verb, parts.as_slice()) {
            ("GET", []) => (200, json!({ "bots": self.bots })),
            ("POST", []) => {
                let mut bot = body;
                bot["id"] = json!(format!("bot_{made}"));
                bot["paused"] = json!(false);
                self.bots.push(bot.clone());
                (201, bot)
            }
            ("GET", [bot]) => match self.bots.iter().find(|b| b["id"] == *bot) {
                Some(found) => (200, found.clone()),
                None => (
                    404,
                    json!({ "error": { "code": "bot_not_found", "message": "No bot" } }),
                ),
            },
            ("DELETE", [bot]) => {
                self.bots.retain(|b| b["id"] != *bot);
                self.triggers.retain(|t| t["botId"] != *bot);
                (200, json!({}))
            }
            ("GET", [bot, "triggers"]) => {
                let listed: Vec<&Value> = self.triggers.iter().filter(|t| t["botId"] == *bot).collect();
                (200, json!({ "triggers": listed }))
            }
            ("POST", [bot, "triggers"]) => {
                let mut trigger = body;
                trigger["id"] = json!(format!("trg_{made}"));
                trigger["botId"] = json!(bot);
                self.triggers.push(trigger.clone());
                (201, trigger)
            }
            ("PUT", [bot, "triggers", id]) => {
                let mut trigger = body;
                trigger["id"] = json!(id);
                trigger["botId"] = json!(bot);
                self.triggers.retain(|t| t["id"] != *id);
                self.triggers.push(trigger.clone());
                (200, trigger)
            }
            ("DELETE", [_, "triggers", id]) => {
                self.triggers.retain(|t| t["id"] != *id);
                (200, json!({}))
            }
            _ => (404, json!({ "error": { "code": "not_found", "message": "Not found" } })),
        }
    }
}

/// Serves `bots` on the loopback, one request per connection, and answers its address.
async fn serve(bots: Arc<Mutex<Bots>>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    nexus_task::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut buffer = [0u8; 4096];
            let head_end = loop {
                if let Some(at) = request.windows(4).position(|end| end == b"\r\n\r\n") {
                    break Some(at + 4);
                }
                match stream.read(&mut buffer).await {
                    Ok(0) | Err(_) => break None,
                    Ok(read) => request.extend_from_slice(&buffer[..read]),
                }
            };
            let Some(head_end) = head_end else { continue };
            let head = String::from_utf8_lossy(&request[..head_end]).to_string();
            let length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            while request.len() < head_end + length {
                match stream.read(&mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => request.extend_from_slice(&buffer[..read]),
                }
            }
            let mut words = head.split_whitespace();
            let (verb, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
            let body = serde_json::from_slice(&request[head_end..]).unwrap_or(Value::Null);
            let (status, answer) = bots.lock().expect("bots").answer(verb, path, body);
            let text = answer.to_string();
            let reply = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                text.len()
            );
            let _ = stream.write_all(reply.as_bytes()).await;
        }
    });
    url
}

/// A lead with local bots on, whose bots client reaches a fake Gateway, and whose schedules read `clock`.
async fn lead_with_bots(name: &str, clock: &Clock) -> (Lead, Arc<Mutex<Bots>>) {
    let s = setup_with(name, bounded(), true, |config| Config {
        orchestra_timing: timing(),
        schedule_clock: clock.clone(),
        bots: Some(true),
        local_bot_runs: true,
        ..config
    });
    let bots = Arc::new(Mutex::new(Bots::default()));
    let mut options = nexus_client::ClientOptions::new(&serve(bots.clone()).await);
    options.api_key = Some("key".into());
    *s.host.bots.lock().expect("bots") = Some(nexus_client::Client::new(options));
    s.workbench
        .set_session_start_preference(&s.project, nexus_workbench::session_choice::Preference::New)
        .expect("valid test fixture");
    record_launches(&s);
    (lead_from(s, "Plan the release").await, bots)
}

async fn call(lead: &Lead, tool: &str, args: Value) -> (bool, Value) {
    tool_answer(&post(&lead.at, &tool_call(tool, &args)).await)
}

/// "Run the triage at 09:00 on weekdays, New York time, and turn it on": the agent schedules a cron line in its zone,
/// it is made off as a local bot's trigger, the card shows the line and the zone, and only Turn on turns it on.
#[tokio::test]
async fn an_agents_cron_schedule_is_an_off_trigger_until_the_persons_click() {
    // Tuesday 2026-12-15 10:42 UTC: 05:42 in New York.
    let clock = Clock::fixed(1_797_331_320_000);
    let (lead, bots) = lead_with_bots("schedule-cron-card", &clock).await;
    let wb = lead.s.workbench.clone();

    // A bad zone or line is refused before anything is made.
    let (error, refused) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Triage", "cron": "0 9 * * 1-5", "timezone": "Mars/Olympus"}),
    )
    .await;
    assert!(
        error && refused["message"].as_str().unwrap_or_default().contains("timezone"),
        "{refused}"
    );
    let (error, _) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Triage", "cron": "0 25 * * *", "timezone": "UTC"}),
    )
    .await;
    assert!(error);
    let (error, _) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Triage", "cron": "0 9 * * *"}),
    )
    .await;
    assert!(error, "a cron line needs its zone");
    assert!(bots.lock().expect("bots").writes.is_empty());

    let (error, created) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Triage the new issues", "title": "Triage", "cron": "0 9 * * MON-FRI",
               "timezone": "America/New_York", "enabled": true}),
    )
    .await;
    assert!(!error, "{created}");
    assert_eq!(created["enabled"], false);
    assert_eq!(created["cron"], "0 9 * * 1-5", "the numeric line Gateway reads");
    assert_eq!(created["timezone"], "America/New_York");
    assert_eq!(created["nextRuns"][0], "2026-12-15T09:00:00-05:00");
    let id = created["id"].as_str().expect("trigger id").to_string();
    {
        let bots = bots.lock().expect("bots");
        assert_eq!(bots.bots[0]["runsOn"], "local");
        let trigger = &bots.triggers[0];
        assert_eq!(trigger["enabled"], false);
        assert_eq!(
            trigger["schedule"],
            json!({"cron": "0 9 * * 1-5", "timezone": "America/New_York"})
        );
        assert_eq!(trigger["filter"]["workbench"]["createdBy"], lead.id.as_str());
        assert_eq!(trigger["filter"]["workbench"]["projectId"], lead.s.project.as_str());
    }

    // list_schedules shows it, waiting for the person, with its next runs in its zone.
    let (_, listed) = call(&lead, "list_schedules", json!({})).await;
    let row = listed
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == id.as_str()))
        .cloned()
        .unwrap_or_else(|| panic!("{id} listed in {listed}"));
    assert_eq!(row["addedBy"], "agent");
    assert_eq!(row["waitsForPerson"], true);
    assert_eq!(row["cron"]["timezone"], "America/New_York");

    let (error, asked) = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    assert!(!error, "{asked}");
    assert_eq!(asked["status"], "pending");
    let request = asked["request"].as_str().expect("request id").to_string();
    let card = support::thread(&wb, &lead.id)
        .action_requests
        .into_iter()
        .find(|card| card.id == request)
        .expect("the card in the calling session");
    assert_eq!(card.action, ACTION);
    let shown = card.schedule.expect("the trigger on the card");
    let cron = shown.cron.expect("its cron line and zone");
    assert_eq!(
        (cron.line.as_str(), cron.timezone.as_str()),
        ("0 9 * * 1-5", "America/New_York")
    );
    assert_eq!(
        shown.next_run.as_deref(),
        Some("Tue 15 Dec 2026, 09:00 (America/New_York, UTC-05:00)")
    );
    assert_eq!(bots.lock().expect("bots").triggers[0]["enabled"], false);

    // The person's Turn on, on a blocking thread as the app's command runs it.
    let (answer, thread_id) = (wb.clone(), lead.id.clone());
    let turned = nexus_task::spawn_blocking(move || answer.answer_app_action(&thread_id, &request, true))
        .await
        .expect("joins")
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(turned["status"], "enabled", "{turned}");
    let saved = bots.lock().expect("bots").triggers[0].clone();
    assert_eq!(saved["enabled"], true);
    assert_eq!(saved["schedule"]["timezone"], "America/New_York");
    done(lead).await;
}

/// A card shows the trigger as it was: one changed after the card appeared stays off.
#[tokio::test]
async fn a_trigger_changed_after_its_card_stays_off() {
    let clock = Clock::fixed(1_797_331_320_000);
    let (lead, bots) = lead_with_bots("schedule-cron-changed", &clock).await;
    let wb = lead.s.workbench.clone();
    let (_, created) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Triage", "cron": "0 9 * * *", "timezone": "Europe/Lisbon"}),
    )
    .await;
    let id = created["id"].as_str().expect("trigger id").to_string();
    let (_, asked) = call(&lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    let request = asked["request"].as_str().expect("request id").to_string();
    // The zone changes after the person saw the card.
    bots.lock().expect("bots").triggers[0]["schedule"]["timezone"] = json!("Asia/Tokyo");
    let (answer, thread_id) = (wb.clone(), lead.id.clone());
    let refused = nexus_task::spawn_blocking(move || answer.answer_app_action(&thread_id, &request, true))
        .await
        .expect("joins");
    assert!(refused.is_err_and(|error| error.contains("changed")));
    assert_eq!(bots.lock().expect("bots").triggers[0]["enabled"], false);
    done(lead).await;
}
