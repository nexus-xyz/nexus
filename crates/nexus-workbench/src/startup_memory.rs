use std::path::Path;

use nexus_agent_memory::{Sharing, Store};

use crate::driver;
use crate::event::SessionAgent;
use crate::harness::{Instructions, ToolNames, harness};
use crate::mcp_servers::{BUILTIN, SessionMcp};
use crate::project_links::CloudInstructions;
use crate::store::ThreadRecord;

#[derive(Clone, Copy, PartialEq)]
enum Channel {
    Inline,
    Metadata,
    File,
}

pub(crate) struct LaunchMemory<'a> {
    store: &'a Store,
    folder: &'a Path,
    sharing: Sharing,
    tools: Option<ToolNames>,
    claude: bool,
    channel: Channel,
}

impl<'a> LaunchMemory<'a> {
    pub(crate) fn new(
        instructions: Instructions,
        agent: SessionAgent,
        store: Option<&'a Store>,
        folder: &'a Path,
        sharing: Sharing,
    ) -> Option<Self> {
        let store = store?;
        let (channel, tools) = match instructions {
            Instructions::All { .. } => (
                Channel::Inline,
                harness(agent).app_tools().offered().then_some(ToolNames::Bare),
            ),
            Instructions::SessionTools(names) => (Channel::Metadata, Some(names)),
            Instructions::SessionFile(names) => (Channel::File, Some(names)),
            Instructions::OwnPrompt => return None,
        };
        Some(Self {
            store,
            folder,
            sharing,
            tools,
            claude: agent == SessionAgent::Claude,
            channel,
        })
    }

    fn render(&self) -> Option<String> {
        let text = match self.tools {
            Some(names) => self
                .store
                .launch_instructions(self.folder, self.sharing, BUILTIN, names, self.claude),
            None => self.store.instructions_for(self.folder, None, self.sharing),
        };
        match text {
            Ok(text) if !text.is_empty() => Some(text),
            Ok(_) => None,
            Err(error) => {
                eprintln!("nexus-workbench: could not load shared memory: {error}");
                None
            }
        }
    }

    pub(crate) fn before_launch(&self) -> Option<String> {
        (self.channel == Channel::Inline).then(|| self.render()).flatten()
    }

    pub(crate) fn after_launch(&self, mcp: &SessionMcp) -> Option<SessionPrompt> {
        if self.channel == Channel::Inline || !mcp.has_builtin_nexus() {
            return None;
        }
        Some(SessionPrompt {
            channel: self.channel,
            text: self.render()?,
        })
    }
}

pub(crate) struct SessionPrompt {
    channel: Channel,
    text: String,
}

impl SessionPrompt {
    pub(crate) fn into_metadata(self) -> Option<String> {
        (self.channel == Channel::Metadata).then_some(self.text)
    }

    pub(crate) fn file(&self) -> Option<&str> {
        (self.channel == Channel::File).then_some(&self.text)
    }
}

/// What Nexus keeps for the organization's project that the session's folder is the person's own copy of, where the
/// agent takes it: in the launch's inline prompt ([`Cloud::after`]), or in the session's own
/// ([`Cloud::session_prompt`]). A review keeps to its repository.
pub(crate) struct Cloud {
    instructions: Instructions,
    inline: Option<String>,
    session: Option<String>,
}

impl Cloud {
    /// No project notes from the cloud: an incognito session reads no memory.
    pub(crate) fn none(instructions: Instructions) -> Cloud {
        Cloud {
            instructions,
            inline: None,
            session: None,
        }
    }

    /// What the inline prompt says after the shared memory: `before`, the project's instructions, then `footer`.
    pub(crate) fn after(&self, before: [Option<&str>; 2], footer: Option<&str>) -> Option<String> {
        let parts = before.into_iter().chain([self.inline.as_deref(), footer]);
        let parts: Vec<&str> = parts.flatten().collect();
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    /// The session's own prompt: the shared memory, then the project's instructions. Each can be there alone.
    pub(crate) fn session_prompt(self, memory: Option<&LaunchMemory<'_>>, mcp: &SessionMcp) -> Option<SessionPrompt> {
        let memory = memory.and_then(|memory| memory.after_launch(mcp));
        let Some(cloud) = self.session else {
            return memory;
        };
        let channel = match self.instructions {
            Instructions::SessionFile(_) => Channel::File,
            _ => Channel::Metadata,
        };
        let mut prompt = memory.unwrap_or(SessionPrompt {
            channel,
            text: String::new(),
        });
        if prompt.text.is_empty() {
            prompt.text = cloud;
        } else {
            append(&mut prompt.text, Some(&cloud));
        }
        Some(prompt)
    }
}

pub(crate) async fn cloud(
    workbench: &crate::Workbench,
    record: &ThreadRecord,
    instructions: Instructions,
    review: bool,
) -> Cloud {
    // An incognito session reads no memory.
    if crate::incognito::is(&record.summary.id) {
        return Cloud::none(instructions);
    }
    let session = &record.summary;
    let picked = workbench.store().cloud_projects(&record.scope);
    let project = match picked {
        Ok(mut picked) => picked.remove(&session.project_id).filter(|_| !review),
        Err(error) => {
            eprintln!("nexus-workbench: {}: {error}", session.id);
            None
        }
    };
    let Some(project) = project else {
        return Cloud {
            instructions,
            inline: None,
            session: None,
        };
    };
    let kept = workbench.inner.host.cloud_instructions(&record.scope, &project);
    let CloudInstructions { text, mut notice } = kept.await;
    let text = text.filter(|text| !text.trim().is_empty());
    let text = text.map(|text| format!("{CLOUD_INTRO}\n\n{}", text.trim_end()));
    let (inline, session_text) = match instructions {
        Instructions::All { .. } => (text, None),
        Instructions::SessionTools(_) | Instructions::SessionFile(_) => (None, text),
        Instructions::OwnPrompt => {
            if text.is_some() {
                notice = Some("This agent does not take the project's instructions from Nexus.".into());
            }
            (None, None)
        }
    };
    if let Some(notice) = notice
        && let Err(error) = workbench.append(&session.id, crate::event::WbEvent::notice(notice))
    {
        eprintln!("nexus-workbench: {}: {error}", session.id);
    }
    Cloud {
        instructions,
        inline,
        session: session_text,
    }
}

const CLOUD_INTRO: &str = "This folder is a copy of a project of the person's organization on Nexus. These are the \
                           project's instructions for every agent in it.";

pub(crate) fn inline_prompt(
    instructions: Instructions,
    memory: Option<&str>,
    after: Option<&str>,
    terminal: bool,
) -> Option<String> {
    if !matches!(instructions, Instructions::All { .. }) {
        if after.is_some() {
            eprintln!("nexus-workbench: agent instruction channel does not take inline launch instructions");
        }
        return None;
    }
    if terminal && memory.is_none() && after.is_none() {
        return None;
    }
    let mut prompt = driver::instructions_with_terminal(terminal);
    append(&mut prompt, memory);
    append(&mut prompt, after);
    Some(prompt)
}

pub(crate) fn append(prompt: &mut String, text: Option<&str>) {
    if let Some(text) = text {
        prompt.push_str("\n\n");
        prompt.push_str(text);
    }
}

#[cfg(feature = "opencode")]
pub(crate) fn opencode_files(
    env: &mut std::collections::HashMap<String, String>,
    mcp: &SessionMcp,
    config: &crate::Config,
    memory: Option<&SessionPrompt>,
) {
    use crate::harness::opencode;

    let dir = config
        .instructions
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("nexus-workbench"));
    let text = opencode::instructions_text(mcp);
    match driver::instructions_file_with_text(&dir, &text) {
        Ok(file) => opencode::with_instructions(env, &file),
        Err(error) => eprintln!(
            "nexus-workbench: could not write the agent instructions in {}: {error}",
            dir.display()
        ),
    }
    if let Some(text) = memory.and_then(SessionPrompt::file) {
        let file = match &config.memory {
            Some(store) => store.prompt_file(text),
            None => driver::instructions_file_with_text(&dir, text),
        };
        match file {
            Ok(file) => opencode::with_instructions(env, &file),
            Err(error) => eprintln!("nexus-workbench: could not write shared memory instructions: {error}"),
        }
    }
}

mod grok;
pub(crate) use grok::record_open as record_grok_open;

impl crate::Workbench {
    pub(crate) fn attach_startup_memory(
        &self,
        live: &crate::Live,
        record: &crate::store::ThreadRecord,
        resume: bool,
        memory: Option<SessionPrompt>,
    ) {
        use crate::acp::StartupInstructions;

        let metadata = memory.and_then(SessionPrompt::into_metadata);
        let startup = if grok::keeps_startup_rules(record.summary.agent) {
            grok::prepare(self, live, record, resume, metadata)
        } else {
            metadata.map_or(StartupInstructions::None, StartupInstructions::Memory)
        };
        live.protocol().startup_instructions(startup);
    }
}
