//! The calendar side: once a minute while meetings are on, the person's events around now (`google-calendar`). At an
//! event's start, a series set to start by itself counts down in the pill; any other event gets a notification, "Take
//! notes for Daily?", with Record and Not now. Each event is offered once. Take Notes by hand takes the event under way.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui_kit::*;
use nexus_desktop_meetings::Plan;
use nexus_desktop_meetings::calendar::{self, Item};
use nexus_desktop_meetings::start::{Asked, OFFER_NOT_NOW, OFFER_RECORD};

use super::{Access, Meetings, Row};

/// How often the calendar is read while a window has the focus; `wakeups::pace` slows it otherwise.
const POLL: Duration = Duration::from_secs(60);
/// The tags and buttons of an offer's notification.
const TAG: &str = "meeting-offer:";
const RECORD: &str = "meeting-record";
const NOT_NOW: &str = "meeting-not-now";

/// The offers shown, and the captures they would start.
#[derive(Default)]
struct Offers {
    offered: HashSet<String>,
    asked: HashMap<String, (Plan, bool)>,
    next: u64,
}

impl Global for Offers {}

fn offers(cx: &mut App) -> &mut Offers {
    if !cx.has_global::<Offers>() {
        cx.set_global(Offers::default());
    }
    cx.global_mut::<Offers>()
}

fn max_seconds(cx: &App) -> u64 {
    cx.global::<Meetings>()
        .status
        .as_ref()
        .map_or(14_400, |status| status.max_seconds)
}

fn outsiders(event: Option<&Item>, cx: &App) -> bool {
    let email = cx.global::<Meetings>().email.as_deref();
    match (event, email) {
        (Some(event), Some(email)) => calendar::has_outsiders(event.emails(), email),
        _ => false,
    }
}

async fn read_calendar(access: &Access) -> Vec<Item> {
    let asked = access
        .runtime
        .spawn(access.api.calendar_events(calendar::request(chrono::Utc::now())));
    match asked.await {
        Ok(Ok(answer)) => calendar::read(&answer),
        Ok(Err(error)) => {
            log::info!("meetings: no calendar ({error:?})");
            Vec::new()
        }
        Err(error) => {
            log::warn!("meetings: the calendar read stopped ({error})");
            Vec::new()
        }
    }
}

/// Read the calendar once a minute while meetings are on.
pub(super) fn watch(cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        loop {
            let Some(access) = cx.update(|cx| super::access(cx)) else {
                break;
            };
            let events = read_calendar(&access).await;
            cx.update(|cx| consider(events, access, cx));
            let wait = crate::wakeups::pace(POLL, cx);
            cx.background_executor().timer(wait).await;
        }
    });
    cx.global_mut::<Meetings>()._calendar = Some(task);
}

/// Offer the event that starts now, once.
fn consider(events: Vec<Item>, access: Access, cx: &mut App) {
    if super::row(cx) != Row::Ready {
        return;
    }
    let now = chrono::Utc::now();
    let email = cx.global::<Meetings>().email.clone();
    let Some(event) = calendar::starting_now(&events, now, email.as_deref(), &offers(cx).offered).cloned() else {
        return;
    };
    offers(cx).offered.insert(event.id.clone());
    let plan = Plan::new(Some(&event), "", max_seconds(cx), now);
    let outsiders = outsiders(Some(&event), cx);
    let Some(series) = event.series_key() else {
        return ask_with(plan, outsiders, cx);
    };
    let settings = access.runtime.spawn(access.api.series(&series));
    cx.spawn(async move |cx| {
        let auto_start = matches!(settings.await, Ok(Ok(settings)) if settings.auto_start);
        cx.update(|cx| match auto_start {
            true => super::begin(Asked::AutoStart, plan, outsiders, cx),
            false => ask_with(plan, outsiders, cx),
        });
    })
    .detach();
}

/// Ask with a notification, for a capture that would not start by itself.
pub(super) fn ask(plan: Plan, cx: &mut App) {
    let email = cx.global::<Meetings>().email.clone().unwrap_or_default();
    let outsiders = calendar::has_outsiders(
        plan.create.attendees.iter().map(|invitee| invitee.email.as_str()),
        &email,
    );
    ask_with(plan, outsiders, cx)
}

fn ask_with(plan: Plan, outsiders: bool, cx: &mut App) {
    let offers = offers(cx);
    offers.next += 1;
    let tag = format!("{TAG}{}", offers.next);
    let title = calendar::offer_text(plan.title());
    offers.asked.insert(tag.clone(), (plan, outsiders));
    cx.show_system_notification(SystemNotification {
        tag: tag.into(),
        title: title.into(),
        body: "Nexus Desktop transcribes the call as text. No audio is kept.".into(),
        actions: vec![
            SystemNotificationAction {
                id: RECORD.into(),
                label: OFFER_RECORD.into(),
            },
            SystemNotificationAction {
                id: NOT_NOW.into(),
                label: OFFER_NOT_NOW.into(),
            },
        ],
    });
}

/// An offer's button: Record starts it, as Take Notes would. True for a meeting offer's notification.
pub(super) fn answer(tag: &str, action: Option<&str>, cx: &mut App) -> bool {
    if !tag.starts_with(TAG) {
        return false;
    }
    let asked = offers(cx).asked.remove(tag);
    if let (Some((plan, outsiders)), Some(RECORD)) = (asked, action)
        && super::row(cx) == Row::Ready
    {
        super::begin(Asked::Person, plan, outsiders, cx);
    }
    true
}

/// Take Notes by hand: the event under way, or a meeting titled "Meeting".
pub(super) fn under_way(cx: &mut App) {
    let Some(access) = super::access(cx) else { return };
    cx.spawn(async move |cx| {
        let events = read_calendar(&access).await;
        cx.update(|cx| {
            let now = chrono::Utc::now();
            let event = calendar::under_way(&events, now);
            if let Some(event) = event {
                offers(cx).offered.insert(event.id.clone());
            }
            let plan = Plan::new(event, calendar::UNTITLED, max_seconds(cx), now);
            let outsiders = outsiders(event, cx);
            super::begin(Asked::Person, plan, outsiders, cx);
        });
    })
    .detach();
}
