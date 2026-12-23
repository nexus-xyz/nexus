//! Opening a bot's chat, reading it again and each change to it only read: none of them starts a run.

use gpui_kit::TestAppContext;
use nexus_desktop_models::bots::BotsEvent;
use nexus_desktop_services::gateway_call::Verb;
use serde_json::json;

use super::fixture::{self, bot, card, draw};

#[gpui_kit::test]
fn opening_a_plan_bots_chat_starts_no_run(cx: &mut TestAppContext) {
    let mut plan = bot(None);
    plan["pays"] = json!("plan");
    // A run that waits for the person's plan, which the app's own poll starts.
    let cards = vec![card("brun_1", "queued", Some("check CI"))];
    let (page, gateway, cx) = fixture::open(cx, plan, cards);
    let bots = page.read_with(cx, |page, _| page.bots.clone());
    for _ in 0..3 {
        bots.update(cx, |bots, cx| {
            bots.open_chat("bot_a", cx);
            cx.emit(BotsEvent::Chat("bot_a".into()));
        });
        draw(cx);
    }
    let writes: Vec<String> = gateway
        .sent
        .borrow()
        .iter()
        .filter(|(verb, ..)| *verb != Verb::Get)
        .map(|(_, path, _)| path.clone())
        .collect();
    assert_eq!(writes, ["/v1/bots/bot_a/sessions"], "only the chat's own session opens");
}
