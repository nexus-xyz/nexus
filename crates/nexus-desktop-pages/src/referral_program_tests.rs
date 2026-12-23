use super::{CREDIT_NAME, next_free_month, person_missions, program_terms, read_missions, read_program};
use serde_json::{Value, json};

fn tier1() -> Value {
    json!({
        "code": "x",
        "program": {
            "tier": 1,
            "foundingUser": true,
            "missions": 5,
            "invitee": { "plan": "v4_plus", "planName": "Plus", "interval": "month", "discountPercent": 50 },
            "referrer": {
                "creditUsdPerInvitee": 1.5, "creditExpiresDays": 60, "plan": "v4_plus", "planName": "Plus",
                "freeMonthEvery": 3
            },
            "creditEarnedUsd": 4.5,
            "pendingPayers": 1,
            "confirmedPayers": 2,
            "towardNextFreeMonth": 2,
            "freeMonthsEarned": 0
        }
    })
}

#[test]
fn states_the_offer_with_the_gateways_amounts() {
    let program = read_program(&tier1()).expect("a program");
    let terms = program_terms(&program);
    assert_eq!(terms.tier, "Founding User · tier 1");
    assert_eq!(
        terms.invitee,
        "They get 50% off their first month of Plus after they finish 5 missions."
    );
    assert_eq!(
        terms.credit,
        "You get $1.50 of promotional credit for each person who finishes the missions. It expires after 60 days."
    );
    assert_eq!(
        terms.free_month,
        "You get a free month of Plus for every 3 people who become paying customers."
    );
    assert_eq!(next_free_month(&program), (2, 3), "2 of 3");
    assert_eq!(program.credit_earned_usd, 4.5);

    let mut tier3 = tier1();
    tier3["program"]["tier"] = json!(3);
    tier3["program"]["foundingUser"] = json!(false);
    tier3["program"]["invitee"]["discountPercent"] = json!(15);
    tier3["program"]["referrer"]["creditUsdPerInvitee"] = json!(0.5);
    tier3["program"]["referrer"]["freeMonthEvery"] = json!(5);
    let terms = program_terms(&read_program(&tier3).expect("a program"));
    assert_eq!(terms.tier, "Tier 3");
    assert!(terms.invitee.contains("15% off"), "{}", terms.invitee);
    assert!(terms.credit.starts_with("You get $0.50 "), "{}", terms.credit);
    assert!(terms.free_month.contains("every 5 people"), "{}", terms.free_month);
}

#[test]
fn names_the_gateways_plan_never_its_id_and_stays_true_without_a_name() {
    let mut pro = tier1();
    for side in ["invitee", "referrer"] {
        pro["program"][side]["plan"] = json!("pro");
        pro["program"][side]["planName"] = json!("Pro");
    }
    let terms = program_terms(&read_program(&pro).expect("a program"));
    assert_eq!(
        terms.invitee,
        "They get 50% off their first month of Pro after they finish 5 missions."
    );
    assert_eq!(
        terms.free_month,
        "You get a free month of Pro for every 3 people who become paying customers."
    );
    assert_eq!(terms.title, "Invite people, earn credit and free months of Pro");

    let mut unnamed = tier1();
    for side in ["invitee", "referrer"] {
        unnamed["program"][side]
            .as_object_mut()
            .expect("object")
            .remove("planName");
    }
    let terms = program_terms(&read_program(&unnamed).expect("a program without plan names"));
    assert_eq!(
        terms.invitee,
        "They get 50% off their first paid month after they finish 5 missions."
    );
    assert_eq!(
        terms.free_month,
        "You get a free month of a paid plan for every 3 people who become paying customers."
    );
    assert_eq!(terms.title, "Invite people, earn credit and free months");
    let all = format!("{} {} {}", terms.title, terms.invitee, terms.free_month);
    assert!(!all.contains("Plus") && !all.contains("plus"), "{all}");
}

#[test]
fn shows_no_offer_without_a_program_it_can_read() {
    assert_eq!(
        read_program(&json!({"code": "x", "rewardsActive": true, "rewardUsdDecimal": "1.000000"})),
        None,
        "an older Gateway sends no program"
    );
    let mut paused = tier1();
    paused["enabled"] = json!(false);
    assert_eq!(read_program(&paused), None);
    let mut no_discount = tier1();
    no_discount["program"]["invitee"]["discountPercent"] = json!(0);
    assert_eq!(read_program(&no_discount), None);
    let mut no_group = tier1();
    no_group["program"]["referrer"]["freeMonthEvery"] = json!(0);
    assert_eq!(read_program(&no_group), None);
    let mut no_progress = tier1();
    for key in ["creditEarnedUsd", "towardNextFreeMonth"] {
        no_progress["program"].as_object_mut().expect("object").remove(key);
    }
    let program = read_program(&no_progress).expect("the offer without progress");
    assert_eq!((program.credit_earned_usd, next_free_month(&program)), (0., (0, 3)));
}

#[test]
fn counts_each_persons_missions() {
    let program = read_program(&tier1());
    let missions = |person: Value| person_missions(&person, program.as_ref());
    assert_eq!(
        missions(json!({"missionsDone": 3, "missionsComplete": false})).as_deref(),
        Some("3 of 5 missions")
    );
    assert_eq!(
        missions(json!({"missionsDone": 5, "missionsComplete": true})).as_deref(),
        Some("Missions done")
    );
    assert_eq!(missions(json!({})), None, "an older Gateway");
    assert_eq!(person_missions(&json!({"missionsDone": 3}), None), None);
}

#[test]
fn reads_the_persons_own_missions() {
    let answer = json!({
        "missions": [
            {"key": "real_task", "done": true, "achievedAt": "2026-12-20T10:00:00.000Z"},
            {"key": "five_sessions", "done": false},
            {"key": "a_newer_mission", "done": false}
        ],
        "done": 1,
        "total": 5,
        "referral": {
            "discountPercent": 50, "plan": "v4_plus", "planName": "Plus", "interval": "month",
            "unlocked": false, "used": false
        }
    });
    let missions = read_missions(&answer).expect("missions");
    assert_eq!(
        missions.rows,
        [
            ("Finish a real task with an agent", true),
            ("Run five agent sessions on three different days", false)
        ],
        "a newer Gateway's mission is left out"
    );
    assert_eq!((missions.done, missions.total), (1, 5));
    assert_eq!(
        missions.discount.as_deref(),
        Some("Finish all 5 missions to unlock 50% off your first month of Plus.")
    );
    let mut unlocked = answer.clone();
    unlocked["referral"]["unlocked"] = json!(true);
    assert_eq!(
        read_missions(&unlocked).expect("missions").discount.as_deref(),
        Some("You unlocked 50% off your first month of Plus.")
    );
    let mut used = unlocked.clone();
    used["referral"]["used"] = json!(true);
    assert_eq!(
        read_missions(&used).expect("missions").discount.as_deref(),
        Some("You used your 50% off your first month of Plus.")
    );
    let mut pro = answer.clone();
    pro["referral"]["planName"] = json!("Pro");
    assert_eq!(
        read_missions(&pro).expect("missions").discount.as_deref(),
        Some("Finish all 5 missions to unlock 50% off your first month of Pro.")
    );
    let mut unnamed = answer.clone();
    unnamed["referral"].as_object_mut().expect("object").remove("planName");
    assert_eq!(
        read_missions(&unnamed).expect("missions").discount.as_deref(),
        Some("Finish all 5 missions to unlock 50% off your first paid month.")
    );
    let mut not_referred = answer.clone();
    not_referred.as_object_mut().expect("object").remove("referral");
    assert_eq!(read_missions(&not_referred).expect("missions").discount, None);
    assert_eq!(read_missions(&json!({"error": "no such endpoint"})), None);
}

/// The credit's name is the glossary's, as `kit/src/fixtures/billing-words.json` holds it.
#[test]
fn the_credit_has_the_glossary_name() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../packages/kit/src/fixtures/billing-words.json")).expect("fixture");
    let name = fixture["terms"]["promotionalCredit"]
        .as_str()
        .expect("promotionalCredit");
    assert_eq!(CREDIT_NAME, name.to_lowercase());
}
