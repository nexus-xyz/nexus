//! The compare card's checks (verified fan-out, #2010): reading each attempt's check from the host while a card shows,
//! queueing "Check all", and asking before "Keep this one" when an attempt has no fresh pass. The words and the
//! question are `rules.rs`'s. The state is `CompareChecks` (`nexus_desktop_code_view::compare_checks`), held by the
//! session's cards, not by `Workspace`. Every function is a no-op while the setting is off
//! (`services::config::verify_fan_out_enabled`).

use std::time::Instant;

use gpui_kit::*;
use nexus_workbench::verify::Reason;
use nexus_workbench::verify_view::{AttemptCheck, CheckFailure};
use serde_json::json;

use super::rules::fan_out_members;
use super::{View, Workspace, own_subsessions};

fn enabled() -> bool {
    crate::services::config::verify_fan_out_enabled()
}

/// Read the open session's attempts' checks when a read is due: soon while one is in flight, else now and then, to
/// notice a branch that moved. Runs on every frame (`follow_side`); returns at once when nothing is due.
pub(in crate::workspace) fn poll(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    if !enabled() {
        return;
    }
    let View::Code(view) = &ws.view else {
        return;
    };
    if !view.subsessions.checks.due(Instant::now()) {
        return;
    }
    let parent = view.id.clone();
    let ids = fan_out_members(&parent, &own_subsessions(ws, &parent));
    let Some(runs) = ids.first().and_then(|first| ws.runs(first)) else {
        // No fan-out here yet: look again at the idle pace.
        if let View::Code(view) = &mut ws.view {
            let checks = &mut view.subsessions.checks;
            checks.next = Some(Instant::now() + checks.interval());
        }
        return;
    };
    let read = runs.call("wb_verify_state", json!({ "threadIds": ids }));
    if let View::Code(view) = &mut ws.view {
        view.subsessions.checks.reading = true;
    }
    cx.spawn(async move |this, cx| {
        let answer = read.await;
        let fast = crate::wakeups::pace(nexus_desktop_code_view::compare_checks::IN_FLIGHT_READ, cx);
        let slow = crate::wakeups::pace(nexus_desktop_code_view::compare_checks::IDLE_READ, cx);
        let wait = this.update(cx, |this, cx| {
            let View::Code(view) = &mut this.view else {
                return None;
            };
            if view.id != parent {
                return None;
            }
            let checks = &mut view.subsessions.checks;
            checks.reading = false;
            let changed = match answer {
                Ok(Ok(value)) => match serde_json::from_value::<Vec<AttemptCheck>>(value) {
                    Ok(list) => {
                        let read = list.into_iter().map(|check| (check.thread_id.clone(), check)).collect();
                        std::mem::replace(&mut checks.states, read) != checks.states
                    }
                    Err(error) => {
                        log::warn!("compare card: could not read the checks: {error}");
                        false
                    }
                },
                Ok(Err(error)) => {
                    log::warn!("compare card: could not read the checks: {error}");
                    false
                }
                Err(_) => false,
            };
            let wait = if checks.in_flight() { fast } else { slow };
            checks.next = Some(Instant::now() + wait);
            if changed {
                cx.notify();
            }
            Some(wait)
        });
        // The poll runs on a frame, and an idle window draws none: wake it when the next read is due, or a card
        // would stay on "Checking" until the mouse moved (`subsession_card::poll` does the same).
        match wait {
            Ok(Some(wait)) => {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }
            Ok(None) => {}
            Err(error) => log::warn!("compare card: {error}"),
        }
    })
    .detach();
}

/// Check all: queue the project's check command on `ids`, the attempts of one fan-out. A check that cannot start is
/// told in a note over the composer, as a refused merge is.
pub(in crate::workspace) fn check_attempts(
    ws: &mut Workspace,
    ids: Vec<String>,
    script: String,
    cx: &mut Context<Workspace>,
) {
    let Some(runs) = ids.first().and_then(|first| ws.runs(first)) else {
        ws.refuse_read_only(cx);
        return;
    };
    let answer = runs.call("wb_verify_check", json!({ "threadIds": ids, "scriptId": script }));
    let scope = ws.code_scope.clone();
    cx.spawn(async move |this, cx| {
        let answer = answer
            .await
            .unwrap_or_else(|_| Err("The command's answer was lost. Read the checks before retrying.".into()));
        if let Err(error) = this.update(cx, |this, cx| {
            if this.code_scope != scope {
                return;
            }
            let failures = answer.and_then(|value| {
                serde_json::from_value::<Vec<CheckFailure>>(value).map_err(|error| error.to_string())
            });
            match failures {
                Ok(failures) => {
                    if let Some(first) = failures.first() {
                        this.composer
                            .pass_note(format!("Couldn\u{2019}t start a check: {}", first.error), cx);
                    }
                }
                Err(error) => this
                    .composer
                    .pass_note(format!("Couldn\u{2019}t start the checks: {error}"), cx),
            }
            if let View::Code(view) = &mut this.view {
                view.subsessions.checks.read_now();
            }
            cx.notify();
        }) {
            log::warn!("compare card: check all: {error}");
        }
    })
    .detach();
}

/// Stop checks: end the checks of `ids`, whether they wait or run.
pub(in crate::workspace) fn stop_checks(ws: &mut Workspace, ids: Vec<String>, cx: &mut Context<Workspace>) {
    let Some(runs) = ids.first().and_then(|first| ws.runs(first)) else {
        ws.refuse_read_only(cx);
        return;
    };
    let answer = runs.call("wb_verify_stop", json!({ "threadIds": ids }));
    let scope = ws.code_scope.clone();
    cx.spawn(async move |this, cx| {
        let answer = answer
            .await
            .unwrap_or_else(|_| Err("The command's answer was lost. Read the checks before retrying.".into()));
        if let Err(error) = this.update(cx, |this, cx| {
            if this.code_scope != scope {
                return;
            }
            if let Err(error) = answer {
                this.composer
                    .pass_note(format!("Couldn\u{2019}t stop the checks: {error}"), cx);
            }
            if let View::Code(view) = &mut this.view {
                view.subsessions.checks.read_now();
            }
            cx.notify();
        }) {
            log::warn!("compare card: stop checks: {error}");
        }
    })
    .detach();
}

/// "Keep this one" on attempt `child`. With verified fan-out off it keeps at once. On, it reads the attempt's check
/// first: a fresh pass keeps; anything else makes the row ask, with the machine's reason. A check that cannot be read
/// asks too, as "not checked": nothing proves the attempt passed.
pub(in crate::workspace) fn keep_attempt(ws: &mut Workspace, child: String, cx: &mut Context<Workspace>) {
    if !enabled() {
        ws.keep_subsession(child, cx);
        return;
    }
    let Some(runs) = ws.runs(&child) else {
        ws.refuse_read_only(cx);
        return;
    };
    let answer = runs.call("wb_verify_state", json!({ "threadIds": [child] }));
    let scope = ws.code_scope.clone();
    cx.spawn(async move |this, cx| {
        let answer = answer.await;
        if let Err(error) = this.update(cx, |this, cx| {
            if this.code_scope != scope {
                return;
            }
            let read = match answer {
                Ok(Ok(value)) => serde_json::from_value::<Vec<AttemptCheck>>(value).map_err(|error| error.to_string()),
                Ok(Err(error)) => Err(error),
                Err(_) => Err("The answer was lost.".to_string()),
            };
            let reason = match read {
                Ok(list) => list
                    .into_iter()
                    .find(|check| check.thread_id == child)
                    .map_or(Some(Reason::NeverChecked), |check| check.reason),
                Err(error) => {
                    log::warn!("compare card: could not read {child}'s check: {error}");
                    Some(Reason::NeverChecked)
                }
            };
            match reason {
                None => this.keep_subsession(child, cx),
                Some(reason) => {
                    if let View::Code(view) = &mut this.view {
                        view.subsessions.checks.asking = Some((child, reason));
                    }
                    cx.notify();
                }
            }
        }) {
            log::warn!("compare card: keep: {error}");
        }
    })
    .detach();
}

/// The row's answer to the question: Keep anyway goes ahead, Cancel drops it.
pub(in crate::workspace) fn answer_keep(ws: &mut Workspace, child: String, keep: bool, cx: &mut Context<Workspace>) {
    if let View::Code(view) = &mut ws.view {
        view.subsessions.checks.asking = None;
    }
    if keep {
        ws.keep_subsession(child, cx);
    }
    cx.notify();
}
