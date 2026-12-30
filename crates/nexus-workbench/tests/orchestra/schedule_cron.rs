//! An agent's cron schedule in an explicit IANA zone, through the tools as an agent calls them: it becomes a local
//! bot's trigger, off; the card shows its cron line and zone; and only the person's click turns it on. A fake
//! Gateway keeps the bots and their triggers in memory.

use std::sync::{Arc, Mutex};

use super::*;
use nexus_workbench::schedules::Clock;
use nexus_workbench::schedules::approval::{ACTION, ScheduleCard};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The bots and triggers the fake Gateway keeps, each write it took (`VERB path` and its body), the local runs it hands
/// out, and the bots whose triggers fail to read.
#[derive(Default)]
struct Bots {
    bots: Vec<Value>,
    triggers: Vec<Value>,
    writes: Vec<(String, Value)>,
    claims: Vec<Value>,
    failing: Vec<String>,
    /// `GET /v1/bots` fails.
    list_fails: bool,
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
            self.writes.push((format!("{verb} {path}"), body.clone()));
        }
        self.next += 1;
        let made = self.next;
        match (verb, parts.as_slice()) {
            ("POST", ["local", "claim"]) => match self.claims.pop() {
                Some(claim) => (200, claim),
                None => (200, Value::Null),
            },
            ("POST", ["local", "runs", _, action]) => {
                (200, json!({ "ok": action, "leaseUntilMs": 9_000_000_000_000i64 }))
            }
            ("GET", [bot, "triggers"]) if self.failing.iter().any(|failing| failing == bot) => (
                500,
                json!({ "error": { "code": "internal", "message": "Gateway broke" } }),
            ),
            ("GET", []) if self.list_fails => (
                500,
                json!({ "error": { "code": "internal", "message": "Gateway broke" } }),
            ),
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
    *s.host.gateway.lock().expect("gateway") = Some(nexus_client::Client::new(options));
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
    let shown = ScheduleCard::of(&card).expect("the trigger on the card");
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
    let turned = answer(&lead, &request, true).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(turned["status"], "enabled", "{turned}");
    let saved = bots.lock().expect("bots").triggers[0].clone();
    assert_eq!(saved["enabled"], true);
    assert_eq!(saved["schedule"]["timezone"], "America/New_York");
    done(lead).await;
}

/// The agent's schedule, made and asked about: its id and the card's request.
async fn asked(lead: &Lead, cron: &str, zone: &str) -> (String, String) {
    let (error, created) = call(
        lead,
        "schedule_session",
        json!({"prompt": "Triage", "cron": cron, "timezone": zone}),
    )
    .await;
    assert!(!error, "{created}");
    let id = created["id"].as_str().expect("trigger id").to_string();
    let (_, asked) = call(lead, "request_schedule_enable", json!({"schedule_id": id})).await;
    (id, asked["request"].as_str().expect("request id").to_string())
}

async fn answer(lead: &Lead, request: &str, approve: bool) -> Result<Value, String> {
    let (wb, thread_id, request) = (lead.s.workbench.clone(), lead.id.clone(), request.to_string());
    nexus_task::spawn_blocking(move || wb.answer_app_action(&thread_id, &request, approve))
        .await
        .expect("joins")
}

/// Gateway hands out a run of the first trigger, as it stands now.
fn claim_first(bots: &Mutex<Bots>) {
    let mut bots = bots.lock().expect("bots");
    let claim = json!({
        "run": { "id": uuid::Uuid::new_v4().to_string(), "attempt": 1 },
        "token": "tok",
        "leaseUntilMs": 9_000_000_000_000i64,
        "bot": bots.bots[0],
        "trigger": bots.triggers[0],
        "prompt": "Triage",
    });
    bots.claims.push(claim);
}

fn wrote(bots: &Mutex<Bots>, ends: &str) -> Option<Value> {
    let bots = bots.lock().expect("bots");
    bots.writes
        .iter()
        .rev()
        .find(|(write, _)| write.ends_with(ends))
        .map(|(_, body)| body.clone())
}

/// The approval binds to what runs: the trigger's whole write and its bot's config. A run of the trigger as approved
/// starts; once the bot changes, a claimed run starts nothing, and the trigger is turned off.
#[tokio::test]
async fn a_run_starts_only_while_the_trigger_and_its_bot_are_as_approved() {
    let clock = Clock::fixed(1_797_331_320_000);
    let (lead, bots) = lead_with_bots("schedule-cron-runner", &clock).await;
    let (_, request) = asked(&lead, "0 9 * * *", "Europe/Lisbon").await;
    assert_eq!(
        answer(&lead, &request, true).await.expect("turned on")["status"],
        "enabled"
    );
    {
        let bots = bots.lock().expect("bots");
        let trigger = &bots.triggers[0];
        assert_eq!(trigger["enabled"], true);
        // The write sent back every field as Gateway had it: the catch-up and the filter too.
        assert_eq!(trigger["catchUp"], "latest");
        assert_eq!(trigger["filter"]["workbench"]["createdBy"], lead.id.as_str());
    }

    claim_first(&bots);
    lead.s.workbench.run_schedules(clock.now()).await;
    assert!(wrote(&bots, "/begin").is_some(), "the approved run began");
    assert_eq!(wrote(&bots, "/finish"), None);

    // The bot's model changes after the person approved it: the next run starts nothing, and the trigger goes off.
    bots.lock().expect("bots").bots[0]["model"] = json!("another-model");
    let begun = bots.lock().expect("bots").writes.len();
    claim_first(&bots);
    lead.s.workbench.run_schedules(clock.now()).await;
    let finish = wrote(&bots, "/finish").expect("the run finished, refused");
    assert_eq!(finish["done"], false);
    assert!(
        finish["outcome"].as_str().unwrap_or_default().contains("changed"),
        "{finish}"
    );
    let (began_again, enabled) = {
        let bots = bots.lock().expect("bots");
        let began = bots.writes[begun..].iter().any(|(write, _)| write.ends_with("/begin"));
        (began, bots.triggers[0]["enabled"].clone())
    };
    assert!(!began_again, "the refused run never began");
    assert_eq!(enabled, false);
    done(lead).await;
}

/// An agent's trigger the person never approved runs nothing, even when something else turned it on.
#[tokio::test]
async fn an_agents_trigger_turned_on_without_the_card_runs_nothing() {
    let clock = Clock::fixed(1_797_331_320_000);
    let (lead, bots) = lead_with_bots("schedule-cron-no-card", &clock).await;
    asked(&lead, "0 9 * * *", "UTC").await;
    bots.lock().expect("bots").triggers[0]["enabled"] = json!(true);
    claim_first(&bots);
    lead.s.workbench.run_schedules(clock.now()).await;
    let finish = wrote(&bots, "/finish").expect("refused");
    assert!(
        finish["outcome"].as_str().unwrap_or_default().contains("never turned"),
        "{finish}"
    );
    assert!(wrote(&bots, "/begin").is_none());
    assert_eq!(bots.lock().expect("bots").triggers[0]["enabled"], false);
    done(lead).await;
}

/// One bot whose triggers do not read hides nothing else: `list_schedules` lists the others and says which bot failed.
#[tokio::test]
async fn a_bot_that_fails_to_read_leaves_the_others_listed() {
    let clock = Clock::fixed(1_797_331_320_000);
    let (lead, bots) = lead_with_bots("schedule-cron-list", &clock).await;
    let (first, _) = asked(&lead, "0 9 * * *", "UTC").await;
    let (second, _) = asked(&lead, "0 10 * * *", "UTC").await;
    let failing = first.split('/').next().expect("bot id").to_string();
    bots.lock().expect("bots").failing.push(failing.clone());
    let (error, listed) = call(&lead, "list_schedules", json!({})).await;
    assert!(!error, "{listed}");
    let rows = listed.as_array().expect("rows");
    assert!(rows.iter().any(|row| row["id"] == second.as_str()), "{listed}");
    assert!(!rows.iter().any(|row| row["id"] == first.as_str()));
    let failed = rows
        .iter()
        .find(|row| row["botId"] == failing.as_str() && row.get("error").is_some())
        .unwrap_or_else(|| panic!("the failed bot in {listed}"));
    assert!(failed["error"].as_str().unwrap_or_default().contains("Gateway broke"));

    // The bots themselves do not read: the project's schedules still list, with a row that says why triggers are
    // missing.
    let (error, weekly) = call(
        &lead,
        "schedule_session",
        json!({"prompt": "Report", "weekly_days": [1], "time": "09:00"}),
    )
    .await;
    assert!(!error, "{weekly}");
    bots.lock().expect("bots").list_fails = true;
    let (error, listed) = call(&lead, "list_schedules", json!({})).await;
    assert!(!error, "{listed}");
    let rows = listed.as_array().expect("rows");
    assert!(rows.iter().any(|row| row["id"] == weekly["id"]), "{listed}");
    assert!(
        rows.iter()
            .any(|row| row["localBots"] == "unread"
                && row["error"].as_str().unwrap_or_default().contains("Gateway broke")),
        "{listed}"
    );
    done(lead).await;
}

/// A card shows the trigger as it was: one changed after the card appeared stays off.
#[tokio::test]
async fn a_trigger_changed_after_its_card_stays_off() {
    let clock = Clock::fixed(1_797_331_320_000);
    let (lead, bots) = lead_with_bots("schedule-cron-changed", &clock).await;
    // The zone changes after the person saw the card.
    let (_, request) = asked(&lead, "0 9 * * *", "Europe/Lisbon").await;
    bots.lock().expect("bots").triggers[0]["schedule"]["timezone"] = json!("Asia/Tokyo");
    let refused = answer(&lead, &request, true).await;
    assert!(refused.is_err_and(|error| error.contains("changed")));
    assert_eq!(bots.lock().expect("bots").triggers[0]["enabled"], false);
    // A field the card does not show changes: the snapshot holds the whole trigger, so it stays off too.
    let (_, request) = asked(&lead, "0 10 * * *", "UTC").await;
    bots.lock().expect("bots").triggers[1]["reportTo"] = json!("slack");
    let refused = answer(&lead, &request, true).await;
    assert!(refused.is_err_and(|error| error.contains("changed")));
    assert_eq!(bots.lock().expect("bots").triggers[1]["enabled"], false);
    done(lead).await;
}
