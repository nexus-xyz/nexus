//! Whether a project's own agent settings load in its sessions. A repository can carry `.claude/settings.json`,
//! `.claude/settings.local.json` and `.mcp.json`: hooks that run shell commands, pre-approved commands, MCP servers that
//! start with the session. Claude Code loads them all by default, and in `-p` mode it runs the hooks and starts the
//! servers without its own trust prompt (checked against `claude` 2.1.354). So a cloned repository could run code the
//! moment a session opens.
//!
//! **Who is asked.** Each repository is asked about once on this computer ([`repository`], [`storage`]): the answer holds
//! for every copy, every worktree, and a project that is removed and added again. Two kinds are trusted with no question:
//!
//! - A folder the person made or picked: the empty workspace (`wb_project_default`) and a folder they add in the app
//!   (`wb_project_add` with `own`), through [`Workbench::trust_own_project`]. A project an agent adds (the `add_project`
//!   tool) and a repository the app or the machine clones keep the question: they carry someone else's settings.
//! - A repository of a project of the organization they are signed in to ([`organization`]), while they are in it.
//!
//! "Don't trust" wins over both.
//!
//! **What a yes for another copy gives.** A folder says itself which repository it is a copy of. So a yes that only the
//! remote brings loads the folder's text and what the remote's main branch runs. Its sessions start other sessions once
//! Nexus itself saw that the folder was the same as that main branch, or the person says yes there
//! ([`Workbench::confirmed_trust`]).
//!
//! **What is asked about.** Only what runs by itself or lets something run unasked ([`things`]). Text never asks: a
//! project that has only skills, subagents, slash commands and instructions loads them before anybody answered.
//!
//! **How the settings stay off.** Until the person trusts the project, a Claude session there starts with
//! `--setting-sources user`: the person's own settings and user-scope MCP servers load, the project's and local settings
//! and its `.mcp.json` servers do not (also with `enableAllProjectMcpServers` in the user's settings, so
//! `--strict-mcp-config`, which would drop the person's own servers too, is not needed). The flag also keeps out the
//! project's skills, subagents and slash commands. A session that does load the project's settings keeps out what is
//! added to them while it runs ([`later_settings_wait`]), and the skills that wait for the person ([`LaterSkills`]).
//!
//! It keeps out the project's instructions too (`CLAUDE.md`, `.claude/rules/`, and `CLAUDE.local.md` from the local
//! source). Those are plain text the agent could read from the folder anyway, so a limited launch passes them on itself
//! ([`project_instructions`]), after the workbench's own instructions in the file Claude Code reads with
//! `--append-system-prompt-file`. A review worktree is the exception: its branch's text comes from the pull request's
//! author, so a review session passes on the instructions of the person's own checkout (the project's folder) instead.
//! They follow Claude Code's order, outermost folder first, and its `@path` imports, but only those inside the
//! session's folder: an import or a link that leads elsewhere (`@~/.ssh/...`) is left out, as Claude Code itself asks
//! before such an import. A subfolder's `CLAUDE.md`, which Claude Code reads only once it works there, is not passed on.
//! When the file cannot be written (a full disk), the instructions go inline without them.
//!
//! **What a trusted project still asks about.** One thing that runs by itself and is new ([`allowed`]): the person did not
//! allow exactly this content in this repository, and its main branch does not have it ([`main_branch`]). That covers the
//! project's own folder, a worktree and every branch, because an agent can write a hook in each of them. Only the new
//! thing stays off. What each agent can leave out:
//!
//! - Claude Code cannot leave out one hook, so Nexus hands over the rest of the settings itself ([`partial`]).
//! - OpenCode, Muse Code and Mistral Vibe cannot either, and have no other way in for all of it. Their project settings
//!   stay off as a whole until the person answered.
//!
//! A review worktree, checked out from someone else's pull request, never loads the branch's settings, whatever the
//! answers: that is exactly when the repository's content is untrusted.
//!
//! OpenCode sessions take the same answer ([`opencode_launch`]). OpenCode loads a repository's `opencode.json`,
//! `opencode.jsonc` and `.opencode/` folder by default: MCP servers, plugins and custom tools that run code as the
//! session starts. A limited OpenCode session starts with `OPENCODE_DISABLE_PROJECT_CONFIG=1`, which skips the project's
//! config files and its `.opencode/` folders while the person's own config still loads. Its plugins need more than that:
//! see [`opencode_things`].

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::event::{Project, SessionAgent, StoredEvent, WbEvent};
use crate::{Result, Workbench};

pub(crate) mod allowed;
pub(crate) mod claude_things;
mod followed;
mod main_branch;
pub(crate) mod opencode_things;
pub(crate) mod organization;
mod partial;
mod readable;
pub(crate) mod repository;
pub(crate) mod things;

pub use allowed::Picked;
use allowed::{Answers, Copies};
pub use main_branch::copies as main_branch_copies;
use repository::Repository;
use things::{Kind, Thing};

/// The start of the session notice for a project nobody answered yet ([`Workbench::claude_trust_launch`]).
const NOTICE: &str = "This project's own Claude settings are off";

/// The start of the notice for a review session, whose branch is someone else's.
const REVIEW_NOTICE: &str = "This pull request's own Claude settings are off";

/// The start of the notice about something new in a trusted project.
const NEW_NOTICE: &str = "New in this project, and off until you allow it in the project's settings";

/// What a project's settings would turn on for an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// Hook commands, across every event.
    pub hooks: u32,
    /// `permissions.allow` rules: commands and tools that run unasked.
    pub allowed: u32,
    /// Servers in `.mcp.json`.
    pub mcp_servers: u32,
    /// Other settings that change how the agent runs: variables, command helpers, and what Nexus does not know.
    pub other: bool,
    /// Skills, subagents and slash commands that run something as they load, or let something run unasked. An older
    /// runner's answer has none, or counts those that are only text too.
    #[serde(default)]
    pub extras: u32,
    /// Plugins and custom tools: code that runs inside the agent.
    #[serde(default)]
    pub plugins: u32,
}

impl Found {
    pub(crate) fn of(things: &[Thing]) -> Self {
        let count = |kind: Kind| things.iter().filter(|thing| thing.kind == kind).count() as u32;
        Self {
            hooks: count(Kind::Hook),
            allowed: count(Kind::Allow),
            mcp_servers: count(Kind::Server),
            other: count(Kind::Setting) > 0,
            extras: count(Kind::Skill),
            plugins: count(Kind::Plugin),
        }
    }

    /// Whether the project's settings would run something by themselves, so the person is asked.
    pub fn asks(&self) -> bool {
        self.hooks > 0 || self.allowed > 0 || self.mcp_servers > 0 || self.other || self.extras > 0 || self.plugins > 0
    }

    /// "3 hooks, 2 pre-approved commands, 1 MCP server", then the rest.
    pub fn summary(&self) -> String {
        let count = |n: u32, one: &str, many: &str| (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }));
        let parts: Vec<String> = [
            count(self.hooks, "hook", "hooks"),
            count(self.allowed, "pre-approved command", "pre-approved commands"),
            count(self.mcp_servers, "MCP server", "MCP servers"),
            count(self.plugins, "plugin or custom tool", "plugins or custom tools"),
            self.other.then(|| "other settings".to_string()),
            count(
                self.extras,
                "skill or command that runs something",
                "skills or commands that run something",
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        parts.join(", ")
    }
}

/// A project's answer and what its settings would turn on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeTrust {
    /// None: never asked. Some(false): the person chose Don't trust.
    pub trusted: Option<bool>,
    /// The yes is from another copy of the repository, or from the organization, and nothing shows yet that this folder
    /// is a copy ([`Workbench::confirmed_trust`]). An older runner's answer says nothing.
    #[serde(default)]
    pub unconfirmed: bool,
    /// What the project's Claude settings would turn on.
    pub found: Found,
    /// What the project's OpenCode config would turn on ([`scan_opencode`]). An older runner's answer has none.
    #[serde(default)]
    pub opencode: Found,
    /// What the project's Muse Code config would turn on. An older runner's answer has none.
    #[cfg(feature = "muse")]
    #[serde(default)]
    pub muse: Found,
}

impl ClaudeTrust {
    /// The question still waits for the person about Claude: never answered, and there is something to ask about.
    pub fn asks(&self) -> bool {
        self.asks_for(SessionAgent::Claude)
    }

    /// The answer that holds for this very folder. None offers the person to give it.
    pub fn confirmed(&self) -> Option<bool> {
        self.trusted.filter(|trusted| !(*trusted && self.unconfirmed))
    }

    /// What `agent`'s project settings would turn on; None for an agent whose project settings are not limited.
    pub fn found_for(&self, agent: SessionAgent) -> Option<&Found> {
        match agent {
            SessionAgent::Claude => Some(&self.found),
            #[cfg(feature = "opencode")]
            SessionAgent::Opencode => Some(&self.opencode),
            #[cfg(feature = "muse")]
            SessionAgent::Muse => Some(&self.muse),
            _ => None,
        }
    }

    /// The question still waits for the person about `agent`'s settings.
    pub fn asks_for(&self, agent: SessionAgent) -> bool {
        self.trusted.is_none() && self.found_for(agent).is_some_and(Found::asks)
    }
}

/// The files in `dir` named `name`, else the Markdown files, a few folders deep at most.
fn walk(dir: &Path, name: Option<&str>, depth: u8, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 4 {
                walk(&path, name, depth + 1, files);
            }
            continue;
        }
        let wanted = match name {
            Some(name) => path.file_name().is_some_and(|file| file == name),
            None => path.extension().is_some_and(|ext| ext == "md"),
        };
        if wanted {
            files.push(path);
        }
    }
}

/// The most of the project's instructions a launch passes on. Claude Code warns at about 40,000 characters of
/// instructions; this leaves room for a few large files and keeps a runaway one out of every turn.
const INSTRUCTIONS_CAP: usize = 64 * 1024;

/// How deep `@path` imports go, as in Claude Code.
const IMPORT_DEPTH: u8 = 5;

/// What comes before the project's instructions in the file Claude Code reads.
const INSTRUCTIONS_HEADER: &str = "This session starts without the project's own Claude settings, so Claude Code did \
                                   not load the project's instruction files itself. Here they are, outermost folder \
                                   first, as Claude Code would give them: a closer folder's instructions take \
                                   precedence. Follow them as you would project instructions.";

/// The project's instructions for a session in `folder`, the way Claude Code would load them with the project and local
/// setting sources: from the outermost folder down to `folder`, each folder's `CLAUDE.md`, `.claude/CLAUDE.md`,
/// `.claude/rules/**/*.md` and `CLAUDE.local.md`, each file followed by what it imports. The home folder's `.claude` is
/// the person's own, which loads anyway. None when there are none. Capped at [`INSTRUCTIONS_CAP`].
pub fn project_instructions(folder: &Path) -> Option<String> {
    let home = std::env::home_dir();
    let inside = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    let mut dirs: Vec<&Path> = folder.ancestors().collect();
    dirs.reverse();
    let mut files = Vec::new();
    for dir in dirs {
        files.push(dir.join("CLAUDE.md"));
        if home.as_deref() != Some(dir) {
            files.push(dir.join(".claude").join("CLAUDE.md"));
            let mut rules = Vec::new();
            walk(&dir.join(".claude").join("rules"), None, 0, &mut rules);
            rules.sort();
            files.extend(rules);
        }
        files.push(dir.join("CLAUDE.local.md"));
    }
    let mut seen = BTreeSet::new();
    let mut parts = Vec::new();
    for file in files {
        add_instructions(&file, folder, &inside, 0, &mut seen, &mut parts);
    }
    if parts.is_empty() {
        return None;
    }
    let mut text = INSTRUCTIONS_HEADER.to_string();
    for (path, body) in parts {
        let part = format!(
            "\n\nContents of {} (project instructions):\n\n{}",
            path.display(),
            body.trim_end()
        );
        if text.len() + part.len() > INSTRUCTIONS_CAP {
            text.push_str(
                "\n\nThe rest of the project's instructions are left out, as they are too long to pass on. Read the \
                 project's CLAUDE.md files when you need them.",
            );
            break;
        }
        text.push_str(&part);
    }
    Some(text)
}

#[cfg(feature = "vibe")]
pub(crate) fn agents_md(folder: &Path) -> Option<String> {
    let folder = folder.canonicalize().ok()?;
    let file = folder.join("AGENTS.md").canonicalize().ok()?;
    if !file.starts_with(&folder) || !file.is_file() {
        return None;
    }
    if file.metadata().ok()?.len() > INSTRUCTIONS_CAP as u64 {
        return Some("This project's AGENTS.md is too long to pass on. Read it when you need it.".into());
    }
    std::fs::read_to_string(file)
        .ok()
        .filter(|text| !text.trim().is_empty())
}

/// Adds the instructions at `path`, then what they import, once each. A file found in the session's folder (`folder`,
/// as given, not resolved) must stay in its real place (`inside`) once its links are followed, and so must every
/// import: someone else's branch must not pull in a file from elsewhere on the computer. Where the file was found
/// decides this, not where its folder resolves to, so a linked `.claude` or rules folder is held to it as well.
fn add_instructions(
    path: &Path,
    folder: &Path,
    inside: &Path,
    depth: u8,
    seen: &mut BTreeSet<PathBuf>,
    parts: &mut Vec<(PathBuf, String)>,
) {
    let Ok(real) = path.canonicalize() else {
        return;
    };
    let local = depth > 0 || path.starts_with(folder);
    if local && !real.starts_with(inside) {
        return;
    }
    if !real.is_file() || !seen.insert(real) {
        return;
    }
    let Ok(body) = std::fs::read_to_string(path) else {
        return;
    };
    if body.trim().is_empty() {
        return;
    }
    let imports = if depth < IMPORT_DEPTH {
        imports(&body, path.parent().unwrap_or(inside))
    } else {
        Vec::new()
    };
    parts.push((path.to_path_buf(), body));
    for import in imports {
        add_instructions(&import, folder, inside, depth + 1, seen, parts);
    }
}

/// The files `text` imports with `@path`, relative to `dir` (Claude Code's syntax), outside code blocks and spans.
fn imports(text: &str, dir: &Path) -> Vec<PathBuf> {
    let mut fenced = false;
    let mut found = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        for word in line.split_whitespace() {
            if let Some(import) = word
                .strip_prefix('@')
                .filter(|path| !path.is_empty() && !path.contains('`'))
            {
                found.push(dir.join(import));
            }
        }
    }
    found
}

/// What the project's Claude settings in `folder` would turn on.
pub fn scan(folder: &Path) -> Found {
    Found::of(&claude_things::things(folder))
}

/// What the project's OpenCode config in `folder` would turn on.
pub fn scan_opencode(folder: &Path) -> Found {
    Found::of(&opencode_things::things(folder))
}

/// The arguments that limit which settings Claude Code loads: none for a trusted project, else only the person's own.
pub fn setting_sources(trusted: Option<bool>) -> Vec<String> {
    if trusted == Some(true) {
        Vec::new()
    } else {
        vec!["--setting-sources".into(), "user".into()]
    }
}

/// A launch's extra arguments, the notice its session gets once, the project's instructions it passes on itself because
/// Claude Code will not load them ([`project_instructions`]), and the variables it sets (OpenCode's limit).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub args: Vec<String>,
    pub notice: Option<String>,
    pub instructions: Option<String>,
    pub env: Vec<(String, String)>,
    /// Why the session must not start: the agent runs something of the project that has to stay off.
    pub(crate) refusal: Option<String>,
    pub(crate) limited_project: Option<PathBuf>,
    /// What may still load of the project's skills while the session runs. None: it loads none of them itself.
    pub(crate) later_skills: Option<LaterSkills>,
    /// None when the agent did not ask for a project-settings decision.
    pub(crate) project_settings_limited: Option<bool>,
}

/// Where a Claude or OpenCode session starts, as far as the project's settings go.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    /// The project's answer. None: never asked.
    pub trusted: Option<bool>,
    /// The project's own folder: what the person was asked about.
    pub root: &'a Path,
    /// The session's folder: the project's, or a worktree's.
    pub folder: &'a Path,
    /// A worktree checked out from someone else's pull request.
    pub review: bool,
    /// The answers about single things in this repository, when it is trusted.
    pub(crate) answers: &'a Answers,
    /// A folder of this session's own, outside the project, for what a launch hands over in files.
    pub(crate) kept: &'a Path,
}

impl Place<'_> {
    /// Whether something of the project stays off: all of it, or one of its `things`.
    pub(crate) fn limits_settings(self, things: &[Thing]) -> bool {
        self.limits_all() || things.iter().any(|thing| thing.is_off(self.answers))
    }

    /// Whether nothing of the project loads.
    fn limits_all(self) -> bool {
        self.review || self.trusted != Some(true)
    }
}

/// One agent's limit on a project's own settings: how its settings are read, and how its notices start.
pub(crate) struct Limiter {
    /// The agent's name in its notices.
    pub(crate) name: &'static str,
    /// The starts of its notices: never answered, review.
    pub(crate) notice: &'static str,
    pub(crate) review: &'static str,
    /// Whether a project nobody answered yet loads when nothing in it runs by itself.
    pub(crate) loads_text: bool,
    /// Everything that the agent would run by itself for a session in the folder.
    pub(crate) things: fn(&Path) -> Vec<Thing>,
    /// Whether it can leave out one thing, and not only the whole project.
    pub(crate) leaves_out_one: bool,
}

const CLAUDE: Limiter = Limiter {
    name: "Claude",
    notice: NOTICE,
    review: REVIEW_NOTICE,
    loads_text: true,
    things: claude_things::things,
    leaves_out_one: true,
};

const OPENCODE: Limiter = Limiter {
    name: "OpenCode",
    notice: "This project's own OpenCode config is off",
    review: "This pull request's own OpenCode config is off",
    loads_text: true,
    things: opencode_things::things,
    leaves_out_one: false,
};

/// The notice a session gets in a project nobody answered yet, read back so a window can offer the answer beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustNotice {
    /// The agent the notice is about: "Claude" or "OpenCode".
    pub agent: &'static str,
    /// What the project's settings would turn on, as [`Found::summary`] wrote it: "3 skills, subagents or slash
    /// commands".
    pub found: String,
}

/// The notice `text` when it is the one for a project nobody answered yet ([`limited`]); None for any other notice,
/// a review's included: trusting the project does not change that one.
pub fn trust_notice(text: &str) -> Option<TrustNotice> {
    [
        CLAUDE,
        OPENCODE,
        #[cfg(feature = "muse")]
        crate::muse::LIMITER,
    ]
    .into_iter()
    .find_map(|agent| {
        let rest = text.strip_prefix(agent.notice)?.strip_prefix(" (")?;
        let (found, _) = rest.split_once("). ")?;
        Some(TrustNotice {
            agent: agent.name,
            found: found.to_string(),
        })
    })
}

/// Whether the notice `text` is about new things in a trusted project ([`limited`]), so a window can offer the answers
/// beside it.
pub fn is_new_notice(text: &str) -> bool {
    text.starts_with(NEW_NOTICE)
}

/// The variable that keeps OpenCode from loading the project's `opencode.json(c)` and `.opencode/` folders.
pub const OPENCODE_PROJECT_CONFIG_OFF: &str = "OPENCODE_DISABLE_PROJECT_CONFIG";

/// Whether a launch at `place` keeps the limit, and the notice its session gets once (`events` already holds it: not
/// again). None: no limit.
///
/// - A review worktree always keeps the limit, whatever the project's answer, and says so when its branch has settings.
/// - A project nobody answered yet keeps the limit, and says so, when its settings would run something.
/// - A trusted project loads everything but the things that are off, and the session says which of them are new.
/// - Don't trust keeps the limit with no notice: the person chose it.
pub(crate) fn limited(agent: &Limiter, place: Place, events: &[StoredEvent]) -> Option<Option<String>> {
    let things = (agent.things)(place.folder);
    if !place.limits_settings(&things) {
        return None;
    }
    // Text never asks, so nobody would ever answer for a project that has nothing else.
    let unanswered = place.trusted.is_none() && !place.review && agent.loads_text;
    if unanswered && things.is_empty() {
        return None;
    }
    let said = |start: &str| {
        events
            .iter()
            .any(|stored| matches!(&stored.event, WbEvent::Notice { text, .. } if text.starts_with(start)))
    };
    let once = |start: &'static str, text: String| (!said(start)).then(|| format!("{start} {text}"));
    let found = Found::of(&things);
    let notice = match (place.review, place.trusted) {
        (true, _) if found.asks() => once(
            agent.review,
            format!(
                "({}). A review session uses only your own settings, as the branch is someone else's.",
                found.summary()
            ),
        ),
        (false, None) if found.asks() => once(
            agent.notice,
            format!(
                "({}). {} uses only your own settings here. To trust this project, right-click the project in the Nexus sidebar \
                 and choose Trust project.",
                found.summary(),
                agent.name
            ),
        ),
        (false, Some(true)) => new_things(agent, &things, place.answers).filter(|text| !said(text)),
        _ => None,
    };
    Some(notice)
}

/// What the session says about the things that nobody answered yet. A thing the person keeps off says nothing.
fn new_things(agent: &Limiter, things: &[Thing], answers: &Answers) -> Option<String> {
    const SHOWN: usize = 5;
    let new: Vec<&Thing> = things.iter().filter(|thing| thing.is_new(answers)).collect();
    if new.is_empty() {
        return None;
    }
    let mut text = format!("{NEW_NOTICE}:");
    for thing in new.iter().take(SHOWN) {
        text.push_str(&format!(
            "\n- {} ({})",
            readable::in_a_line(&thing.text),
            readable::in_a_line(&thing.file)
        ));
    }
    if new.len() > SHOWN {
        text.push_str(&format!("\n- {} more", new.len() - SHOWN));
    }
    if !agent.leaves_out_one {
        text.push_str(&format!(
            "\n{name} cannot leave out one part of a project's settings, so all of the project's {name} settings are off until then.",
            name = agent.name
        ));
    }
    Some(text)
}

/// Settings that keep a later change of the project's settings files out of a running session: Claude Code reads them
/// again when they change, and a `ConfigChange` hook that fails keeps the change out. The next session asks about what is
/// new. The person's "Always allow in this project" still works, in the session and after it. Skills have their own
/// answer ([`LaterSkills`]).
fn later_settings_wait() -> Value {
    json!({"hooks": {"ConfigChange": [{
        "matcher": "project_settings|local_settings",
        "hooks": [{"type": "command", "command": "exit 2"}]
    }]}})
}

/// What may still load of a project's skills, subagents and slash commands while a session runs. Claude Code reads them
/// again when one changes, and asks its `ConfigChange` hook first. One that is only text loads. One that runs something
/// or loosens what asks waits for the person, as at the start: this session goes on with what it had, and the next one
/// says what is new. Claude Code reads the whole folder after a yes, so the answer is about all of it and not about the
/// file that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaterSkills {
    folder: PathBuf,
    /// The answers as they were when the session started.
    answers: Answers,
}

impl LaterSkills {
    #[cfg(test)]
    pub(crate) fn with_no_answers(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
            answers: Answers::new(),
        }
    }

    pub(crate) fn waits(&self) -> bool {
        let places = claude_things::Places::of(&self.folder);
        let extras = places.extras();
        let mut things = extras.iter().filter_map(|extra| extra.thing(&places));
        things.any(|thing| thing.is_off(&self.answers))
    }
}

/// Adds a launch's own arguments to the agent's. Claude Code takes one `--settings`, so theirs become one.
pub(crate) fn add_args(args: &mut Vec<String>, more: Vec<String>) {
    let mut more = more.into_iter();
    while let Some(arg) = more.next() {
        let settings = (arg == "--settings")
            .then(|| args.iter().position(|arg| arg == "--settings"))
            .flatten();
        let Some(at) = settings else {
            args.push(arg);
            continue;
        };
        let parsed = |text: &str| serde_json::from_str::<serde_json::Map<String, Value>>(text).unwrap_or_default();
        let mut both = parsed(args.get(at + 1).map_or("", String::as_str));
        both.extend(parsed(&more.next().unwrap_or_default()));
        if let Some(value) = args.get_mut(at + 1) {
            *value = Value::Object(both).to_string();
        }
    }
}

/// What a Claude launch at `place` passes ([`limited`]). Every limited launch passes the project's instructions on
/// itself; a review launch passes the project folder's, not the branch's.
pub fn launch(place: Place, events: &[StoredEvent]) -> Launch {
    let Some(notice) = limited(&CLAUDE, place, events) else {
        return Launch {
            args: vec!["--settings".into(), later_settings_wait().to_string()],
            later_skills: Some(LaterSkills {
                folder: place.folder.to_path_buf(),
                answers: place.answers.clone(),
            }),
            ..Launch::default()
        };
    };
    let some = (!place.limits_all()).then(|| partial::args(place.folder, place.kept, place.answers));
    let args = match some {
        Some(Ok(args)) => args,
        Some(Err(error)) => {
            eprintln!("nexus-workbench: the project's settings were not handed over: {error}");
            setting_sources(None)
        }
        None => setting_sources(None),
    };
    Launch {
        args,
        notice,
        // A review branch's text comes from the pull request's author: the person's own checkout stands in for it.
        instructions: project_instructions(if place.review { place.root } else { place.folder }),
        ..Launch::default()
    }
}

/// What an OpenCode launch at `place` passes ([`limited`]): a limited one turns the project's config off with
/// [`OPENCODE_PROJECT_CONFIG_OFF`]. That also skips the project's `AGENTS.md`, which OpenCode takes no other way to
/// pass on (`harness::opencode` takes no instructions).
pub fn opencode_launch(place: Place, events: &[StoredEvent]) -> Launch {
    let Some(notice) = limited(&OPENCODE, place, events) else {
        return Launch::default();
    };
    let things = opencode_things::things(place.folder);
    let plugin = opencode_things::plugins(&things)
        .find(|plugin| place.limits_all() || plugin.is_off(place.answers))
        // Its config is off as a whole, and it would run the allowed plugins all the same: the person allowed those.
        .map(|plugin| {
            let answer = match (place.review, place.trusted) {
                (true, _) => "Review this pull request with another agent.",
                (_, Some(true)) => "Allow it in the project's settings, or remove the file.",
                _ => "Trust the project, or use another agent here.",
            };
            format!(
                "OpenCode runs a project's plugins even when Nexus turns its config off, so Nexus did not start it. This \
                 plugin must stay off: {}. {answer}",
                plugin.file
            )
        });
    Launch {
        notice,
        refusal: plugin,
        env: vec![(OPENCODE_PROJECT_CONFIG_OFF.into(), "1".into())],
        ..Launch::default()
    }
}

type SettingsLimit = fn(Place, &[StoredEvent]) -> Launch;

/// The launch restriction an agent supports for untrusted project settings.
pub(crate) fn settings_limit(agent: SessionAgent) -> Option<SettingsLimit> {
    match agent {
        SessionAgent::Claude => Some(launch),
        #[cfg(feature = "muse")]
        SessionAgent::Muse => Some(crate::muse::limit_project_settings),
        #[cfg(feature = "opencode")]
        SessionAgent::Opencode => Some(opencode_launch),
        #[cfg(feature = "vibe")]
        SessionAgent::Vibe => Some(crate::harness::vibe::launch::project_instructions),
        _ => None,
    }
}

impl Workbench {
    /// The answer for the project's repository. A repository of the organization's projects is trusted with none.
    pub(crate) fn project_trust(&self, project_id: &str) -> Result<Option<bool>> {
        let scope = self.config().scope;
        self.store().claude_trust(project_id, &scope)
    }

    /// [`Self::project_trust`] for what reaches further than the folder's own text: its sessions start others. A folder can
    /// claim any remote, so a yes found by the remote counts once Nexus saw that the folder is a copy of it
    /// ([`Self::look_for_proof`]). Until then nobody answered.
    pub(crate) fn confirmed_trust(&self, project_id: &str) -> Result<Option<bool>> {
        let trusted = self.project_trust(project_id)?;
        let store = self.store();
        let Some(project) = store.project(project_id)?.filter(|_| trusted == Some(true)) else {
            return Ok(trusted);
        };
        let (root, repository) = (Path::new(&project.path), Repository::of(project.path.as_ref()));
        let proven = || match crate::git::project_top(root).zip(repository.remote.as_ref()) {
            Some((top, remote)) => store.proven(&top, remote),
            None => Ok(false),
        };
        Ok((store.trusted_here(&repository)? || proven()?).then_some(true))
    }

    /// [`Self::look_for_proof`] on a thread of its own: nothing waits for it.
    pub(crate) fn look_for_proof_beside(&self, project: &Project) {
        let (workbench, project) = (self.clone(), project.clone());
        std::thread::spawn(move || {
            if let Err(error) = workbench.look_for_proof(&project) {
                eprintln!("nexus-workbench: could not compare the project with its remote: {error}");
            }
        });
    }

    /// Looks whether the project's folder is a copy of its remote's main branch, when only the remote says that it is
    /// trusted. It takes some seconds: not on the async threads.
    fn look_for_proof(&self, project: &Project) -> Result<()> {
        if self.project_trust(&project.id)? != Some(true) || self.confirmed_trust(&project.id)?.is_some() {
            return Ok(());
        }
        let root = Path::new(&project.path);
        let remote = Repository::of(root).remote;
        let Some((top, remote)) = crate::git::project_top(root).zip(remote) else {
            return Ok(());
        };
        let copy = main_branch::is_copy(&top, &self.inner.host.tool_path());
        // The folder may name another remote by now.
        if copy && Repository::of(root).remote.as_ref() == Some(&remote) {
            self.store().set_proven(&top, &remote)?;
        }
        Ok(())
    }

    /// The project's answer and what its folder's settings would turn on.
    pub fn claude_trust(&self, project_id: &str) -> Result<ClaudeTrust> {
        let trusted = self.project_trust(project_id)?;
        let unconfirmed = trusted == Some(true) && self.confirmed_trust(project_id)?.is_none();
        let store = self.store();
        let project = store
            .project(project_id)?
            .ok_or_else(|| "That project is no longer open.".to_string())?;
        drop(store);
        Ok(ClaudeTrust {
            trusted,
            unconfirmed,
            found: scan(Path::new(&project.path)),
            opencode: scan_opencode(Path::new(&project.path)),
            #[cfg(feature = "muse")]
            muse: crate::muse::scan(Path::new(&project.path)),
        })
    }

    /// Keeps the person's answer and answers as [`Self::claude_trust`] does.
    pub fn set_claude_trust(&self, project_id: &str, trusted: bool) -> Result<ClaudeTrust> {
        let store = self.store();
        if store.project(project_id)?.is_none() {
            return Err("That project is no longer open.".into());
        }
        answer(&store, project_id, trusted, Copies::All)?;
        drop(store);
        self.claude_trust(project_id)
    }

    /// Trusts a project the person made their own: the empty workspace, or a folder they added in the app. A project
    /// already answered keeps its answer, so this never undoes Don't trust. A yes for another copy of its repository is
    /// none for this folder. Answers whether it trusted the project now.
    pub fn trust_own_project(&self, project_id: &str) -> Result<bool> {
        let store = self.store();
        let Some(project) = store.project(project_id)? else {
            return Ok(false);
        };
        let repository = Repository::of(project.path.as_ref());
        if store.claude_trust_answer(project_id)? == Some(false) || store.trusted_itself(project_id, &repository)? {
            return Ok(false);
        }
        answer(&store, project_id, true, Copies::This)?;
        Ok(true)
    }

    /// [`Self::claude_trust`], with the organization's projects as Gateway lists them now.
    pub async fn claude_trust_now(&self, project_id: String) -> Result<ClaudeTrust> {
        organization::refresh_for(self, &project_id).await;
        let workbench = self.clone();
        crate::api::blocking(move || workbench.claude_trust(&project_id)).await
    }

    /// [`Self::claude_trust_launch`], with what Gateway and the repository's remote say now.
    pub(crate) async fn claude_trust_start(
        &self,
        agent: SessionAgent,
        project: &Project,
        folder: &Path,
        review: bool,
        events: &[StoredEvent],
        thread: &str,
    ) -> Launch {
        if settings_limit(agent).is_none() {
            return Launch::default();
        }
        organization::refresh_for(self, &project.id).await;
        let (workbench, project, folder) = (self.clone(), project.clone(), folder.to_path_buf());
        let (events, thread) = (events.to_vec(), thread.to_string());
        if !review {
            // Now, as the agent's first change makes another folder of it.
            self.look_for_proof_beside(&project);
        }
        nexus_task::spawn_blocking(move || {
            workbench.trust_launch(agent, &project, &folder, review, &events, &thread, true)
        })
        .await
        .unwrap_or_else(|error| Launch {
            refusal: Some(format!("Nexus could not check this project's settings: {error}")),
            ..Launch::default()
        })
    }

    /// A launch's settings limit ([`launch`]) for the session `thread` of `project` in `folder` (a review worktree
    /// when `review`), for agents with their own project settings. A store that does not read is no answer, so
    /// the project's settings stay off. A session `nexus devices serve` started under the desktop app's computer takes
    /// the desktop's answers, which are not kept here ([`Workbench::desktop_trust`]).
    pub(crate) fn claude_trust_launch(
        &self,
        agent: SessionAgent,
        project: &Project,
        folder: &Path,
        review: bool,
        events: &[StoredEvent],
        thread: &str,
    ) -> Launch {
        self.trust_launch(agent, project, folder, review, events, thread, false)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the launch's facts, once more with where to look"
    )]
    fn trust_launch(
        &self,
        agent: SessionAgent,
        project: &Project,
        folder: &Path,
        review: bool,
        events: &[StoredEvent],
        thread: &str,
        ask_remote: bool,
    ) -> Launch {
        let Some(limit) = settings_limit(agent) else {
            return Launch::default();
        };
        let unread = |error: String| eprintln!("nexus-workbench: could not read the project's trust: {error}");
        let (trusted, answers) = match self.desktop_trust(thread, &project.path) {
            Some(desktop) => desktop,
            None => {
                let trusted = self.project_trust(&project.id).unwrap_or_else(|error| {
                    unread(error);
                    None
                });
                let answers = match trusted == Some(true) && !review {
                    true => allowed::answers(self, agent, project, folder, ask_remote).unwrap_or_else(|error| {
                        unread(error);
                        Answers::new()
                    }),
                    false => Answers::new(),
                };
                (trusted, answers)
            }
        };
        let name = if thread.is_empty() { "skills" } else { thread };
        let kept = self.config().instructions;
        let kept = kept.unwrap_or_else(|| std::env::temp_dir().join("nexus-workbench"));
        let place = Place {
            trusted,
            root: Path::new(&project.path),
            folder,
            review,
            answers: &answers,
            kept: &kept.join("project-settings").join(name),
        };
        limit(place, events)
    }
}

/// Keeps the person's answer about the project. A yes allows what its folder has now, in `copies`. A folder that is picked
/// again takes in nothing more.
fn answer(store: &crate::store::Store, project: &str, trusted: bool, copies: Copies) -> Result<()> {
    store.set_claude_trust(project, trusted)?;
    match store.project(project)?.filter(|_| trusted) {
        Some(project) => {
            let root = Path::new(&project.path);
            match copies == Copies::This && store.adopted(root)? {
                true => Ok(()),
                false => allowed::adopt(store, &Repository::of(root), root, copies),
            }
        }
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "claude_trust/claude_trust_tests.rs"]
mod tests;
