//! Nexus's gate for the agent's browser. Every browser that answers `nexus_browser` (the app's, and a machine's own
//! headless one) goes through it, on the host that runs the session, so the same rules hold everywhere and each ask is
//! an ordinary approval that any app answers (`tool_policy::ask`).
//!
//! - A site needs a yes, as the session's mode says ([`site_gate`]): Auto and Full access need none. Plan, Manual and
//!   Accept edits ask once per site, with Allow (this call), Allow for this session and Always allow in this project.
//!   Plan refuses a click and typing.
//! - A purchase (`purchase: true` on a click or typing) asks every time, in every mode. The yes is never kept.
//!
//! Each call carries the gate's word to the browser in [`GATE_FIELD`]: whether every site is allowed, else the exact
//! hosts that are, and what to do about a purchase. The browser checks the tab's host against it before it reads or
//! drives the page, and again when the page moved. It answers [`REPLY_FIELD`] instead of acting when a host has no
//! yes, or to have a purchase confirmed. Then Nexus asks the person and sends the call again. So a page that moved to
//! another site is never read or driven before the person allowed that site.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Mutex, MutexGuard};

use serde_json::{Value, json};

use super::site::{self, Site, THIS_COMPUTER};
use crate::event::{PermissionMode, PermissionSuggestion};
use crate::store::ThreadRecord;
use crate::store::browser_sites::ProjectKey;
use crate::tool_policy::ask::{Answered, Asking, Card, ask_person, for_session};
use crate::tool_policy::{Gate, Server};
use crate::{Result, Workbench};

/// The field of a call's arguments that carries the gate's word to the browser. Nexus always sets it.
pub const GATE_FIELD: &str = "_nexus";
/// The field of a browser's answer that asks the gate for a yes instead of a result.
pub const REPLY_FIELD: &str = "nexusGate";
/// The tools that drive a page: Plan refuses them, and they may be purchases.
const DRIVES: [&str; 2] = ["browser_click", "browser_type"];
/// How many times one call goes to the browser at most: each time, the page may have moved to another site.
const ROUNDS: usize = 6;
/// The rule's tool name in "Always allow in this project".
const RULE_TOOL: &str = "Browser";
/// What "Allow for this session" and "Always allow in this project" save for a project.
const FOR_PROJECT: &str = "localSettings";

/// What a browser reads in [`GATE_FIELD`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// Every site is allowed.
    pub all: bool,
    /// Else these hosts ([`site::host_of`]) are.
    pub hosts: Vec<String>,
    pub purchase: Purchase,
}

/// What a browser does about a purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purchase {
    /// The tool makes none.
    None,
    /// The agent did not say: a click whose control looks like a purchase is refused ([`super::purchase::UNSAID`]).
    Unsaid,
    /// The agent said it is none.
    No,
    /// The agent said it is one: answer [`REPLY_FIELD`] `purchase` with the control's words, and do not act.
    Check,
    /// The person said yes to a purchase on the control with these words. Act only if they are the same.
    Confirmed(String),
}

impl Word {
    /// The gate's word in a call's arguments. None: no gate checked the call.
    pub fn of(args: &Value) -> Option<Word> {
        let word = args.get(GATE_FIELD)?;
        let purchase = match &word["purchase"] {
            Value::Null => Purchase::None,
            Value::String(said) if said == "unsaid" => Purchase::Unsaid,
            Value::String(said) if said == "no" => Purchase::No,
            Value::String(said) if said == "check" => Purchase::Check,
            Value::Object(said) => Purchase::Confirmed(said.get("confirmed")?.as_str()?.to_owned()),
            _ => return None,
        };
        let hosts = word["hosts"]
            .as_array()?
            .iter()
            .filter_map(|host| host.as_str().map(str::to_owned))
            .collect();
        Some(Word {
            all: word["all"].as_bool()?,
            hosts,
            purchase,
        })
    }

    /// Whether the browser may read and drive the page at `url`. A page that is no website, as `about:blank`, needs
    /// no yes.
    pub fn allows(&self, url: &str) -> bool {
        match site::host_of(url) {
            Some(host) => self.all || self.hosts.contains(&host),
            None => true,
        }
    }
}

/// What a browser answers instead of acting on the page at `url`, whose host has no yes. `done`: the action ran, and
/// moved the page there; `result` is what it says, with nothing of the new page.
pub fn needs_site(url: &str, done: Option<Value>) -> Value {
    match done {
        Some(result) => json!({REPLY_FIELD: "site", "url": url, "done": true, "result": result}),
        None => json!({REPLY_FIELD: "site", "url": url, "done": false}),
    }
}

/// What a browser answers to have a purchase on the page at `url` confirmed: the control's words.
pub fn needs_purchase(url: &str, control: &str) -> Value {
    json!({REPLY_FIELD: "purchase", "url": url, "control": control})
}

/// What a browser answers when the control changed after the person said yes to a purchase.
pub const CHANGED: &str = "The page changed after the person said yes, so nothing was bought. Read it again.";

/// What a browser answers to a call that no gate checked: the engine where the session runs is older.
pub const UNCHECKED: &str = "Nexus did not check this browser call. Update Nexus where this session runs.";

/// What the gate does about a call of `tool` on a site with no yes, in `mode`.
pub(crate) fn site_gate(mode: PermissionMode, tool: &str) -> Gate {
    match mode {
        PermissionMode::Auto | PermissionMode::BypassPermissions => Gate::Run,
        PermissionMode::Plan if DRIVES.contains(&tool) => Gate::Refuse(
            "A session in Plan only can't click or type in the browser. Read the page, or ask the person to change the \
             mode."
                .into(),
        ),
        PermissionMode::Plan | PermissionMode::Default | PermissionMode::AcceptEdits => Gate::Ask,
    }
}

/// Whether the suggestion the person picked is "Always allow in this project".
pub(crate) fn for_project(remember: Option<&Value>) -> bool {
    remember.and_then(|raw| raw.get("destination")).and_then(Value::as_str) == Some(FOR_PROJECT)
}

/// "Always allow in this project" for `site`, as an ask's suggestion.
fn always(site: &Site) -> PermissionSuggestion {
    PermissionSuggestion {
        kind: "addRules".into(),
        label: "Always allow in this project".into(),
        raw: json!({"type": "addRules", "behavior": "allow", "destination": FOR_PROJECT,
                    "rules": [{"toolName": RULE_TOOL, "ruleContent": site.as_str()}]}),
    }
}

/// How the person reads a site.
fn named(site: &Site) -> String {
    if site.as_str() == THIS_COMPUTER {
        "the websites on this computer".into()
    } else {
        site.to_string()
    }
}

/// The scheme and host of `url`, with no path or query: what a card shows.
fn origin(url: &str) -> String {
    url::Url::parse(url)
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_default()
}

/// A short text field of the agent's arguments.
fn said(args: &Value, key: &str) -> Option<String> {
    let text = args.get(key)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(200).collect())
}

/// What the person reads for a purchase: "Buy on example.com: a mug, $12?", without the parts the agent did not give.
pub(crate) fn purchase_question(site: &Site, what: Option<&str>, amount: Option<&str>) -> String {
    let parts: Vec<&str> = [what, amount].into_iter().flatten().collect();
    if parts.is_empty() {
        format!("Buy on {}?", named(site))
    } else {
        format!("Buy on {}: {}?", named(site), parts.join(", "))
    }
}

/// A result whose page moved to `site`, which the person did not allow: the page stays unread.
fn moved_away(mut result: Value, site: &Site) -> Value {
    let note = format!(
        "The tab moved to {}, which the person did not allow. Do not read or drive that tab. Open another site, or \
         ask the person.",
        named(site)
    );
    match result.as_object_mut() {
        Some(object) => {
            object.insert("note".into(), json!(note));
            result
        }
        None => json!({"note": note}),
    }
}

/// A result whose page moved to `site`, which the person allowed: the agent reads it again.
fn moved_to(mut result: Value, site: &Site) -> Value {
    let note = format!("The tab moved to {}. Read it again.", named(site));
    match result.as_object_mut() {
        Some(object) => {
            object.insert("note".into(), json!(note));
            result
        }
        None => json!({"note": note}),
    }
}

fn unanswered(answered: Answered) -> String {
    match answered {
        Answered::Ended => "The run ended before the person answered.".into(),
        _ => "The person did not answer in time. Ask them in a message first.".into(),
    }
}

/// The hosts each session's browser was seen on, by session id: the gate tells the browser which of them it may use.
/// Held in [`crate::tool_policy::ask::Grants`], with the rest of what Nexus's asks keep for a session.
#[derive(Default)]
pub(crate) struct Hosts(Mutex<HashMap<String, HashSet<String>>>);

impl Hosts {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, HashSet<String>>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn seen(&self, session: &str) -> Vec<String> {
        self.lock().get(session).into_iter().flatten().cloned().collect()
    }

    fn saw(&self, session: &str, host: String) {
        self.lock().entry(session.to_owned()).or_default().insert(host);
    }

    fn end(&self, session: &str) {
        self.lock().remove(session);
    }

    fn clear(&self) {
        self.lock().clear();
    }
}

fn hosts(workbench: &Workbench) -> &Hosts {
    &workbench.inner.tool_grants.browser_hosts
}

/// Runs the browser's call of `tool` for session `session` through the gate: `perform` sends `args`, with the gate's
/// word added, to the browser. It may send them more than once, after the person said yes.
pub(crate) async fn browse<F, Fut>(
    workbench: &Workbench,
    session: &str,
    tool: &str,
    mut args: Value,
    perform: F,
) -> Result<Value>
where
    F: Fn(Value) -> Fut,
    Fut: Future<Output = Result<Value>>,
{
    if !args.is_object() {
        args = json!({});
    }
    let record = workbench.record(session)?;
    let mode = workbench.effective_mode(&record).map_err(|error| error.message)?;
    let all = match site_gate(mode, tool) {
        Gate::Run => true,
        Gate::Ask => false,
        Gate::Refuse(why) => return Err(format!("plan_mode: {tool}: {why}")),
    };
    // None: no purchase can come of the tool. Some(None): the agent did not say.
    let purchase = DRIVES
        .contains(&tool)
        .then(|| args.get("purchase").and_then(Value::as_bool));
    let mut confirmed: Option<String> = None;
    // The sites the person allowed for this call alone.
    let mut once: HashSet<Site> = HashSet::new();
    for _ in 0..ROUNDS {
        let purchase_word = match (purchase, &confirmed) {
            (None, _) => Value::Null,
            (Some(None), _) => json!("unsaid"),
            (Some(Some(false)), _) => json!("no"),
            (Some(Some(true)), None) => json!("check"),
            (Some(Some(true)), Some(control)) => json!({"confirmed": control}),
        };
        let hosts = allowed_hosts(workbench, session, &record, &once);
        args[GATE_FIELD] = json!({"all": all, "hosts": hosts, "purchase": purchase_word});
        let answer = perform(args.clone()).await?;
        let Some(kind) = answer.get(REPLY_FIELD).and_then(Value::as_str) else {
            return Ok(answer);
        };
        let url = answer["url"].as_str().unwrap_or_default();
        let (Some(host), Some(site)) = (site::host_of(url), site::site_of(url)) else {
            return Err("The browser asked about a page that is no website.".into());
        };
        match kind {
            "site" => {
                self::hosts(workbench).saw(session, host);
                let done = answer["done"] == true;
                let allowed = all || once.contains(&site) || site_allowed(workbench, session, &record, &site);
                if !allowed {
                    match ask_site(workbench, session, tool, &record, &site, url, mode).await? {
                        Answered::Allowed => {
                            once.insert(site.clone());
                        }
                        Answered::Denied if done => return Ok(moved_away(answer["result"].clone(), &site)),
                        Answered::Denied => {
                            return Err(format!(
                                "The person did not allow the agent to use {} in the browser. Do not try it again \
                                 unless they ask.",
                                named(&site)
                            ));
                        }
                        other => return Err(unanswered(other)),
                    }
                }
                if done {
                    return Ok(moved_to(answer["result"].clone(), &site));
                }
            }
            "purchase" if purchase == Some(Some(true)) && confirmed.is_none() => {
                // The person's yes holds only for the control whose words the browser gave: none, and it holds for
                // nothing.
                let Some(control) = answer["control"].as_str().map(str::to_owned) else {
                    return Err("The browser did not say which control buys. Nothing was bought.".into());
                };
                match ask_purchase(workbench, session, tool, &args, &site).await? {
                    Answered::Allowed => confirmed = Some(control),
                    Answered::Denied => {
                        return Err(
                            "The person did not allow this purchase. Nothing was bought. Do not try it again unless \
                             they ask."
                                .into(),
                        );
                    }
                    other => return Err(unanswered(other)),
                }
            }
            _ => return Err("The browser asked Nexus something it does not know. Update Nexus.".into()),
        }
    }
    Err("The page kept moving to other sites. Read it, then try again.".into())
}

async fn ask_site(
    workbench: &Workbench,
    session: &str,
    tool: &str,
    record: &ThreadRecord,
    site: &Site,
    url: &str,
    mode: PermissionMode,
) -> Result<Answered> {
    let description = if mode == PermissionMode::Plan {
        format!(
            "Let the agent look at {} in the browser? It sees the pages as you are signed in there.",
            named(site)
        )
    } else {
        format!(
            "Let the agent use {} in the browser? It sees the pages as you are signed in there, and it can click and \
             type. It never types passwords, card numbers or IDs.",
            named(site)
        )
    };
    let mut suggestions = vec![for_session()];
    if !record.summary.project_id.is_empty() {
        suggestions.push(always(site));
    }
    let input = json!({"site": site.as_str(), "address": origin(url)});
    let card = Card {
        server: Server::Browser,
        tool,
        input: &input,
        description,
        suggestions,
        asking: Asking::Site(site.clone()),
    };
    ask_person(workbench, session, card)
        .await
        .map_err(|error| error.message)
}

async fn ask_purchase(workbench: &Workbench, session: &str, tool: &str, args: &Value, site: &Site) -> Result<Answered> {
    let (what, amount) = (said(args, "what"), said(args, "amount"));
    let input = json!({"site": site.as_str(), "what": what, "amount": amount});
    let card = Card {
        server: Server::Browser,
        tool,
        input: &input,
        description: purchase_question(site, what.as_deref(), amount.as_deref()),
        suggestions: Vec::new(),
        asking: Asking::Purchase,
    };
    ask_person(workbench, session, card)
        .await
        .map_err(|error| error.message)
}

/// Who the session's project keeps its sites for: its own organization and sign-in, also after the person switched to
/// another organization ([`crate::sign_ins`]).
fn project_key(workbench: &Workbench, record: &ThreadRecord) -> (String, String, String) {
    let scope = record.scope.scope();
    let identity = crate::sign_ins::identity_for_scope(workbench, scope).unwrap_or_default();
    let scope = if workbench.in_org(scope) {
        workbench.config().scope
    } else {
        scope.to_owned()
    };
    (scope, identity, record.summary.project_id.clone())
}

fn site_allowed(workbench: &Workbench, session: &str, record: &ThreadRecord, site: &Site) -> bool {
    let (scope, identity, project) = project_key(workbench, record);
    let key = ProjectKey {
        scope: &scope,
        identity: &identity,
        project: &project,
    };
    workbench
        .store()
        .browser_site_allowed(session, &key, site.as_str())
        .unwrap_or_else(|error| {
            eprintln!("nexus-workbench: read the browser's sites: {error}");
            false
        })
}

/// The hosts the session's browser showed whose site has a yes, for the session or in `once`.
fn allowed_hosts(workbench: &Workbench, session: &str, record: &ThreadRecord, once: &HashSet<Site>) -> Vec<String> {
    let mut allowed: Vec<String> = hosts(workbench)
        .seen(session)
        .into_iter()
        .filter(|host| {
            site::site_of_host(host)
                .is_some_and(|site| once.contains(&site) || site_allowed(workbench, session, record, &site))
        })
        .collect();
    allowed.sort();
    allowed
}

/// "Allow for this session" for `site` in session `session`, until its Stop.
pub(crate) fn allow_for_session(workbench: &Workbench, session: &str, site: &Site) -> Result<()> {
    workbench.store().allow_browser_site_for_session(session, site.as_str())
}

/// "Always allow in this project" for `site`, in the project of session `session`. A session with no project keeps it
/// for the session, and so does an incognito session: the project's list outlives it.
pub(crate) fn allow_for_project(workbench: &Workbench, session: &str, site: &Site) -> Result<()> {
    let record = workbench.record(session)?;
    if record.summary.project_id.is_empty() || crate::incognito::is(session) {
        return allow_for_session(workbench, session, site);
    }
    let (scope, identity, project) = project_key(workbench, &record);
    let key = ProjectKey {
        scope: &scope,
        identity: &identity,
        project: &project,
    };
    workbench.store().allow_browser_site_for_project(&key, site.as_str())
}

/// Session `session` stopped: its sites end. The project's stay.
pub(crate) fn end_sites(workbench: &Workbench, session: &str) {
    hosts(workbench).end(session);
    if let Err(error) = workbench.store().forget_browser_session_sites(session) {
        eprintln!("nexus-workbench: forget the browser's sites: {error}");
    }
}

/// Every site the person allowed ends, for every session and project on this host: "Clear website data". How many
/// there were.
pub fn forget_sites(workbench: &Workbench) -> Result<usize> {
    hosts(workbench).clear();
    workbench.store().forget_browser_sites()
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
