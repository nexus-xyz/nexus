use std::path::Path;

use nexus_agent_memory::{Sharing, Store, tools::Names};

use crate::driver;
use crate::event::SessionAgent;
use crate::harness::{Instructions, ToolNames, harness};
use crate::mcp_servers::BUILTIN;

enum Channel {
    Full,
    Session,
    File,
}

pub(crate) struct Prompt {
    channel: Channel,
    text: String,
}

impl Prompt {
    pub(crate) fn full(&self) -> bool {
        matches!(self.channel, Channel::Full)
    }
}

pub(crate) fn render(
    instructions: Instructions,
    agent: SessionAgent,
    store: Option<&Store>,
    folder: &Path,
    sharing: Sharing,
) -> Option<Prompt> {
    let store = store?;
    let (channel, names) = match instructions {
        Instructions::All { .. } => (
            Channel::Full,
            if agent == SessionAgent::Claude {
                Names::Claude
            } else {
                Names::Bare
            },
        ),
        Instructions::SessionTools(names) => (
            Channel::Session,
            match names {
                ToolNames::Bare => Names::Bare,
                ToolNames::ServerQualified => Names::ServerQualified,
            },
        ),
        Instructions::SessionFile(names) => (Channel::File, names),
        Instructions::OwnPrompt => return None,
    };
    let text = if harness(agent).app_tools().offered() {
        store.launch_instructions(folder, sharing, BUILTIN, names)
    } else {
        store.instructions_for(folder, None, sharing)
    };
    match text {
        Ok(text) if !text.is_empty() => Some(Prompt { channel, text }),
        Ok(_) => None,
        Err(error) => {
            eprintln!("nexus-workbench: could not load shared memory: {error}");
            None
        }
    }
}

pub(crate) fn prompt(memory: Option<&Prompt>, after: Option<&str>) -> Option<String> {
    let full = match memory {
        Some(Prompt {
            channel: Channel::Full,
            text,
        }) => Some(text.as_str()),
        Some(Prompt {
            channel: Channel::Session,
            text,
        }) => return Some(text.clone()),
        Some(Prompt {
            channel: Channel::File, ..
        })
        | None => None,
    };
    if full.is_none() && after.is_none() {
        return None;
    }
    let mut prompt = driver::instructions();
    append(&mut prompt, full);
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
    mcp: &crate::mcp_servers::SessionMcp,
    config: &crate::Config,
    memory: Option<&Prompt>,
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
    if let (
        Some(Prompt {
            channel: Channel::File,
            text,
        }),
        Some(store),
    ) = (memory, &config.memory)
    {
        match store.prompt_file(text) {
            Ok(file) => opencode::with_instructions(env, &file),
            Err(error) => eprintln!("nexus-workbench: could not write shared memory instructions: {error}"),
        }
    }
}
