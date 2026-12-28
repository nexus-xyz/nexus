//! The referral program's words and figures, copied from the kit (`packages/kit/src/referral-program.ts`). Every amount
//! comes from the Gateway (`program` of `GET /v1/referrals`, `referral` of `GET /v1/missions`), never from the app. A
//! Gateway that sends no program gets no offer: no amount, and no old terms.

use serde_json::Value;

/// What a referrer's mission credit is: the glossary's `promotionalCredit`, in lower case.
pub(crate) const CREDIT_NAME: &str = "promotional credit";

/// The program for the signed-in person, as the Gateway sends it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Program {
    pub tier: u64,
    pub founding_user: bool,
    /// How many missions a new person finishes to unlock their discount.
    pub missions: u64,
    /// The Gateway's `planName` ("Plus", "Pro"); never the plan id. None when the Gateway does not send one.
    pub invitee_plan_name: Option<String>,
    /// "month" when the Gateway does not say.
    pub invitee_interval: String,
    pub discount_percent: u64,
    pub credit_usd_per_invitee: f64,
    pub credit_expires_days: u64,
    pub referrer_plan_name: Option<String>,
    pub free_month_every: u64,
    pub credit_earned_usd: f64,
    pub toward_next_free_month: u64,
}

fn name(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(String::from)
}

fn amount(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|usd| usd.is_finite() && *usd >= 0.)
}

/// The program from `GET /v1/referrals`, or None when the Gateway sends none (an older Gateway), sends one this build
/// cannot read, or the program is paused. None means the page shows no offer.
pub(crate) fn read_program(list: &Value) -> Option<Program> {
    if list.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let program = list.get("program")?;
    let invitee = program.get("invitee")?;
    let referrer = program.get("referrer")?;
    let count = |value: &Value, key: &str| value.get(key).and_then(Value::as_u64);
    Some(Program {
        tier: count(program, "tier")?,
        founding_user: program.get("foundingUser").and_then(Value::as_bool) == Some(true),
        missions: count(program, "missions").filter(|&n| n > 0)?,
        invitee_plan_name: name(invitee.get("planName")),
        invitee_interval: name(invitee.get("interval")).unwrap_or_else(|| "month".into()),
        discount_percent: count(invitee, "discountPercent").filter(|&n| (1..=100).contains(&n))?,
        credit_usd_per_invitee: amount(referrer.get("creditUsdPerInvitee"))?,
        credit_expires_days: count(referrer, "creditExpiresDays")?,
        referrer_plan_name: name(referrer.get("planName")),
        free_month_every: count(referrer, "freeMonthEvery").filter(|&n| n > 0)?,
        credit_earned_usd: amount(program.get("creditEarnedUsd")).unwrap_or(0.),
        toward_next_free_month: count(program, "towardNextFreeMonth").unwrap_or(0),
    })
}

/// "first month of Plus" with the Gateway's `planName`, else "first paid month" (`firstPeriodText` in the kit). The plan
/// id never names the plan: its display name depends on the prices in force.
pub(crate) fn first_period(plan_name: Option<&str>, interval: &str) -> String {
    match plan_name {
        Some(plan) => format!("first {interval} of {plan}"),
        None => format!("first paid {interval}"),
    }
}

/// "a free month of Plus" with the Gateway's `planName`, else "a free month of a paid plan".
fn free_month(plan_name: Option<&str>) -> String {
    match plan_name {
        Some(plan) => format!("a free month of {plan}"),
        None => "a free month of a paid plan".into(),
    }
}

/// Dollars as the kit's `budgetText` says them: "$1", "$1.50".
pub(crate) fn usd_text(usd: f64) -> String {
    let cents = (usd * 100.).round() as i64;
    if cents % 100 == 0 {
        format!("${}", cents / 100)
    } else {
        format!("${}.{:02}", cents / 100, cents % 100)
    }
}

/// The offer, one fact per line (`programTerms` in the kit). Nothing comes at sign-up.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProgramTerms {
    pub title: String,
    /// "Founding User · tier 1", or "Tier 3".
    pub tier: String,
    pub invitee: String,
    pub credit: String,
    pub free_month: String,
}

pub(crate) fn program_terms(program: &Program) -> ProgramTerms {
    let plan = program.referrer_plan_name.as_deref();
    ProgramTerms {
        title: match plan {
            Some(plan) => format!("Invite people, earn credit and free months of {plan}"),
            None => "Invite people, earn credit and free months".into(),
        },
        tier: if program.founding_user {
            format!("Founding User · tier {}", program.tier)
        } else {
            format!("Tier {}", program.tier)
        },
        invitee: format!(
            "They get {}% off their {} after they finish {} missions.",
            program.discount_percent,
            first_period(program.invitee_plan_name.as_deref(), &program.invitee_interval),
            program.missions
        ),
        credit: format!(
            "You get {} of {CREDIT_NAME} for each person who finishes the missions. It expires after {} days.",
            usd_text(program.credit_usd_per_invitee),
            program.credit_expires_days
        ),
        free_month: format!(
            "You get {} for every {} people who become paying customers.",
            free_month(plan),
            program.free_month_every
        ),
    }
}

/// The next free month: the confirmed paying people toward it, and how many it takes ("2 of 3").
pub(crate) fn next_free_month(program: &Program) -> (u64, u64) {
    (
        program.toward_next_free_month.min(program.free_month_every),
        program.free_month_every,
    )
}

/// One person's missions (`referredMissionsText` in the kit): "3 of 5 missions", "Missions done", or None when the
/// Gateway does not say.
pub(crate) fn person_missions(person: &Value, program: Option<&Program>) -> Option<String> {
    let program = program?;
    if person.get("missionsComplete").and_then(Value::as_bool) == Some(true) {
        return Some("Missions done".into());
    }
    let done = person.get("missionsDone").and_then(Value::as_u64)?;
    Some(format!(
        "{} of {} missions",
        done.min(program.missions),
        program.missions
    ))
}

/// Each mission's words (`MISSION_LABELS` in the kit). A key this build does not know (a newer Gateway's) has none.
pub(crate) fn mission_label(key: &str) -> Option<&'static str> {
    Some(match key {
        "real_task" => "Finish a real task with an agent",
        "five_sessions" => "Run five agent sessions on three different days",
        "cloud_session" => "Start a Cloud session",
        "assistant" => "Use the assistant",
        "outside_model" => "Use a model outside your own subscriptions",
        _ => return None,
    })
}

/// `GET /v1/missions`: the person's own missions.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Missions {
    /// The missions this build can name, in the Gateway's order: the label, and whether it is done.
    pub rows: Vec<(&'static str, bool)>,
    pub done: u64,
    pub total: u64,
    /// What the missions unlock, for a person who joined through a person's link.
    pub discount: Option<String>,
}

/// The missions, or None when the answer has no list this build can name.
pub(crate) fn read_missions(value: &Value) -> Option<Missions> {
    let rows: Vec<(&'static str, bool)> = value
        .get("missions")?
        .as_array()?
        .iter()
        .filter_map(|mission| {
            let label = mission_label(mission.get("key")?.as_str()?)?;
            Some((label, mission.get("done").and_then(Value::as_bool) == Some(true)))
        })
        .collect();
    if rows.is_empty() {
        return None;
    }
    let total = value
        .get("total")
        .and_then(Value::as_u64)
        .filter(|&n| n > 0)
        .unwrap_or(rows.len() as u64);
    let done = value
        .get("done")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| rows.iter().filter(|(_, done)| *done).count() as u64)
        .min(total);
    Some(Missions {
        rows,
        done,
        total,
        discount: value
            .get("referral")
            .and_then(|referral| discount_text(referral, total)),
    })
}

/// What the missions unlock (`missionsDiscountText` in the kit). The discount applies to the first period of the
/// Gateway's plan only.
fn discount_text(referral: &Value, total: u64) -> Option<String> {
    let percent = referral
        .get("discountPercent")
        .and_then(Value::as_u64)
        .filter(|&n| n > 0)?;
    let interval = name(referral.get("interval")).unwrap_or_else(|| "month".into());
    let off = format!(
        "{percent}% off your {}",
        first_period(name(referral.get("planName")).as_deref(), &interval)
    );
    let flag = |key: &str| referral.get(key).and_then(Value::as_bool) == Some(true);
    Some(if flag("used") {
        format!("You used your {off}.")
    } else if flag("unlocked") {
        format!("You unlocked {off}.")
    } else {
        format!("Finish all {total} missions to unlock {off}.")
    })
}

#[cfg(test)]
#[path = "referral_program_tests.rs"]
mod tests;
