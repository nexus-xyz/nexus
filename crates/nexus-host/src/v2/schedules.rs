//! The `schedules` operations: the workbench does the work, and the watch tells an app what changed.

use std::time::Duration;

use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::schedules::{
    GetScheduleArgs, ListSchedulesAnswer, Schedule, ScheduleAnswer, ScheduleCommandArgs, SchedulesChanged,
    SetScheduleWebhookAnswer, SetScheduleWebhookArgs,
};
use nexus_workbench::schedules::{schedule_news, seen_schedules};
use nexus_workbench::session_feed::Moved;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::Instant;

use super::calls::{Answer, Client, args, ok, read};
use super::commands::not_started;
use super::watch::{Over, Pushes};

/// The calls that take no key. The webhook's answer has a token, and the store keeps each answer that has a key.
pub(super) const CALLS: &[&str] = &[
    ops::ListSchedules::INFO.name,
    ops::GetSchedule::INFO.name,
    ops::SetScheduleWebhook::INFO.name,
];

pub(super) const COMMANDS: &[&str] = &[
    ops::AddSchedule::INFO.name,
    ops::UpdateSchedule::INFO.name,
    ops::DeleteSchedule::INFO.name,
    ops::RunSchedule::INFO.name,
];

/// Changes go at most this often.
const EVERY: Duration = Duration::from_secs(1);

impl Client {
    pub(super) async fn schedules(&self, call: Call) -> Answer {
        let api = &self.server.api;
        if call.call == ops::ListSchedules::INFO.name {
            let Empty {} = args::<ops::ListSchedules>(call.args)?;
            let Seen {
                schedules,
                person_unknown,
            } = now(self).await?;
            return ok::<ops::ListSchedules>(&ListSchedulesAnswer {
                schedules,
                person_unknown,
            });
        }
        if call.call == ops::GetSchedule::INFO.name {
            let GetScheduleArgs { schedule } = args::<ops::GetSchedule>(call.args)?;
            return ok::<ops::GetSchedule>(&api.get_schedule(schedule).await?);
        }
        let SetScheduleWebhookArgs { schedule, on } = args::<ops::SetScheduleWebhook>(call.args)?;
        let webhook = api.change_schedule_webhook(schedule, on).await?;
        ok::<ops::SetScheduleWebhook>(&SetScheduleWebhookAnswer { webhook })
    }

    pub(super) async fn change_schedules(&self, call: Call) -> Answer {
        let api = &self.server.api;
        if call.call == ops::AddSchedule::INFO.name {
            let added = api.add_schedule(args::<ops::AddSchedule>(call.args)?).await;
            let schedule = added.map_err(not_started)?;
            return ok::<ops::AddSchedule>(&ScheduleAnswer { schedule });
        }
        if call.call == ops::UpdateSchedule::INFO.name {
            let updated = api.update_schedule(args::<ops::UpdateSchedule>(call.args)?).await;
            let schedule = updated.map_err(not_started)?;
            return ok::<ops::UpdateSchedule>(&ScheduleAnswer { schedule });
        }
        if call.call == ops::DeleteSchedule::INFO.name {
            let ScheduleCommandArgs { schedule, .. } = args::<ops::DeleteSchedule>(call.args)?;
            api.remove_schedule(schedule).await?;
            return ok::<ops::DeleteSchedule>(&Empty {});
        }
        let ScheduleCommandArgs {
            schedule,
            idempotency_key,
        } = args::<ops::RunSchedule>(call.args)?;
        let session = api.start_schedule(schedule, &idempotency_key).await?;
        ok::<ops::RunSchedule>(&self.row(session).await?)
    }
}

/// What an app sees now.
struct Seen {
    schedules: Vec<Schedule>,
    /// This computer does not know yet whose its sign-in is, so that person's schedules are missing.
    person_unknown: bool,
}

async fn now(client: &Client) -> Answer<Seen> {
    client.reachable()?;
    read(client.workbench(), |workbench| {
        // Before the schedules: a name that arrives between the two gives a list that is whole, and one more read.
        let person_unknown = workbench.person_unknown();
        let schedules = seen_schedules(workbench)?;
        Ok(Seen {
            schedules,
            person_unknown,
        })
    })
    .await
}

/// What an app that knows `told` misses, now that `now` is the case. None: nothing.
fn misses(told: &Seen, now: &Seen) -> Option<SchedulesChanged> {
    let (was, is) = (&told.schedules, &now.schedules);
    let gone = was.iter().filter(|old| !is.iter().any(|new| new.id == old.id));
    let change = SchedulesChanged {
        reset: false,
        schedules: is.iter().filter(|new| !was.contains(new)).cloned().collect(),
        removed: gone.map(|old| old.id.clone()).collect(),
        person_unknown: now.person_unknown,
    };
    let says = !change.schedules.is_empty() || !change.removed.is_empty() || told.person_unknown != now.person_unknown;
    says.then_some(change)
}

pub(super) async fn watch(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, .. } = call;
    // Before the first read, so nothing that changes after it is missed.
    let mut news = schedule_news(client.workbench());
    let opened = async {
        let Empty {} = args::<ops::WatchSchedules>(given)?;
        now(client).await
    };
    let mut told = match opened.await {
        Ok(told) => told,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let answer = ok::<ops::WatchSchedules>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    let all = SchedulesChanged {
        reset: true,
        schedules: told.schedules.clone(),
        removed: Vec::new(),
        person_unknown: told.person_unknown,
    };
    pushes.send("schedulesChanged", &all).await?;
    let mut read_at = Instant::now();
    loop {
        tokio::select! {
            changed = news.changed() => changed.map_err(|_| Over)?,
            other = everything_moved(&mut moves) => other?,
        }
        tokio::time::sleep_until(read_at + EVERY).await;
        news.mark_unchanged();
        let now = match now(client).await {
            Ok(now) => now,
            Err(error) => return Err(pushes.end(error).await),
        };
        read_at = Instant::now();
        let change = misses(&told, &now);
        told = now;
        if let Some(change) = change {
            pushes.send("schedulesChanged", &change).await?;
        }
    }
}

/// Waits until this computer can show other schedules: its organization or its person changed.
async fn everything_moved(moves: &mut broadcast::Receiver<Moved>) -> Result<(), Over> {
    loop {
        match moves.recv().await {
            Ok(Moved::Every) | Err(RecvError::Lagged(_)) => return Ok(()),
            Ok(_) => {}
            Err(RecvError::Closed) => return Err(Over),
        }
    }
}
