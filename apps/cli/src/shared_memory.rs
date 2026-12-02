use std::path::{Path, PathBuf};

use nexus_agent_memory::{Destination, Repository, Scope, Sharing, Source, Store, markdown, scope_label};
use nexus_client::agent_entries::Agent;
use nexus_client::local_agents::native_memory;
use nexus_workbench::{accounts, event::SessionAgent};
use serde_json::json;
use uuid::Uuid;

use crate::Context;
use crate::args::Args;
use crate::error::{CliError, Result};
use crate::json::pretty;

pub const COMMANDS: &[(&str, &str)] = &[
    ("status [--json]", "Show whether shared memory is on"),
    ("enable [--json]", "Turn on shared memory on this computer"),
    (
        "disable [--export <path>] [--skip-export] [--repo <path>]",
        "Turn off shared memory with a Markdown export or an explicit choice to skip it",
    ),
    (
        "list [--repo <path>] [--all] [--json]",
        "List the notes agents see in this repository, or every note with --all",
    ),
    (
        "add <text> [--repo <path>]",
        "Save a note for all your projects, or for one repository with --repo",
    ),
    ("edit <id> <text>", "Replace the text of a note"),
    ("forget <id>", "Delete a note"),
    (
        "move <id> --to <all|path>",
        "Move a note to all projects or to a repository. Notes never move on their own",
    ),
    (
        "copy <id> --to <all|path>",
        "Copy a note to all projects or to a repository",
    ),
    (
        "sharing [shared|repository|off] [--repo <path>]",
        "Show or set shared memory for sessions in this repository. Shared is the default",
    ),
    (
        "import <claude|codex> [--repo <path>]",
        "Import memory from the selected agent's local profiles",
    ),
    (
        "export <claude|codex|markdown> [--output <path>] [--repo <path>]",
        "Export to an agent profile or Markdown. Codex reads the notes for all projects and this repository's in every session",
    ),
];

pub fn command(words: &[String], ctx: &Context, args: &Args, as_json: bool) -> Result<i32> {
    if words.first().is_some_and(|word| word == "help") {
        ctx.io.out("Usage: nexus memory <command>");
        for (usage, detail) in COMMANDS {
            ctx.io.out(&format!("  {usage}\n    {detail}"));
        }
        return Ok(0);
    }
    let store = memory(Store::from_env(&ctx.env_fn()))?;
    run(&store, words, ctx, args, as_json)
}

fn run(store: &Store, words: &[String], ctx: &Context, args: &Args, as_json: bool) -> Result<i32> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let path = |value: &str| ctx.cwd.join(value);
    let cwd = match args.flag_set("repo") {
        Some(value) => checkout(&path(value), "--repo")?,
        None => ctx.cwd.clone(),
    };
    let repository = || Repository::discover(&cwd);
    let id = |value: &str| Uuid::parse_str(value).map_err(|_| CliError::usage("Enter a shared memory entry ID.", None));
    let out = |data: serde_json::Value, text: &str| {
        if as_json {
            ctx.io.out(&pretty(&data));
        } else {
            ctx.io.out(text);
        }
    };
    let status = |enabled| {
        out(
            json!({ "enabled": enabled }),
            if enabled {
                "Shared memory is on."
            } else {
                "Shared memory is off."
            },
        );
    };
    match words.as_slice() {
        [] | ["status"] => status(memory(store.enabled())?),
        ["enable"] => {
            memory(store.set_enabled(true))?;
            status(true);
        }
        ["disable"] => {
            let skip = args.has("skip-export");
            let destination = args.flag_set("export");
            if skip && destination.is_some() {
                return Err(CliError::usage("Choose either --export or --skip-export.", None).into());
            }
            if memory(store.enabled())? {
                match destination {
                    Some(destination) => {
                        let count = memory(store.export_markdown(repository().as_ref(), &path(destination)))?;
                        if !as_json {
                            ctx.io.out(&format!("Exported {count} entries to {destination}."));
                        }
                    }
                    None if !skip => {
                        return Err(CliError::usage(
                            "Shared memory is on. You can export your entries before turning it off.",
                            Some("Run `nexus memory disable --export <path>` or `nexus memory disable --skip-export`."),
                        )
                        .into());
                    }
                    None => {}
                }
                memory(store.set_enabled(false))?;
            }
            status(false);
        }
        ["list"] if args.has("all") => {
            let snapshot = memory(store.all_entries())?;
            skipped(ctx, snapshot.skipped);
            let entries = snapshot.entries;
            let rows: Vec<_> = entries
                .iter()
                .map(|entry| json!({"place": scope_label(&entry.scope).title, "entry": entry}))
                .collect();
            let mut text = String::new();
            for entry in &entries {
                let place = scope_label(&entry.scope).title;
                text.push_str(&format!("## {place} ({})\n\n{}\n\n", entry.id, entry.text));
            }
            out(
                json!(rows),
                if entries.is_empty() {
                    "No shared memory entries."
                } else {
                    &text
                },
            );
        }
        ["list"] => {
            let repository = repository();
            let sharing = match memory(store.sharing(repository.as_ref()))? {
                Sharing::Off => Sharing::Repository,
                sharing => sharing,
            };
            let snapshot = memory(store.entries_for(repository.as_ref(), sharing))?;
            skipped(ctx, snapshot.skipped);
            let entries = snapshot.entries;
            out(
                json!(entries),
                &if entries.is_empty() {
                    "No shared memory entries.".into()
                } else {
                    markdown(&entries)
                },
            );
        }
        ["add", text] => {
            let scope = match args.flag_set("repo") {
                Some(_) => repository()
                    .map(|repository| repository.scope())
                    .ok_or_else(|| CliError::usage("Choose a folder in a Git repository for --repo.", None))?,
                None => Scope::Personal,
            };
            let entry = memory(store.remember(scope, Source::Person, text))?;
            out(json!({"id": entry.id}), &saved(&entry.scope));
        }
        // The person's own commands reach a note wherever it is kept.
        ["edit", entry, text] => {
            require_entry(memory(store.edit_by_id(id(entry)?, text))?)?;
            out(json!({"id": entry, "edited": true}), "Saved the entry.");
        }
        ["forget", entry] => {
            require_entry(memory(store.forget_by_id(id(entry)?))?)?;
            out(json!({"id": entry, "deleted": true}), "Forgot the entry.");
        }
        [verb @ ("move" | "copy"), entry] => {
            let to = args
                .flag_set("to")
                .ok_or_else(|| CliError::usage("Choose where with --to all or --to <path>.", None))?;
            let destination = match to {
                "all" => Destination::AllProjects,
                folder => Destination::Repository(
                    Repository::discover(&checkout(&path(folder), "--to")?)
                        .ok_or_else(|| CliError::usage("Choose a folder in a Git repository for --to.", None))?
                        .key()
                        .to_string(),
                ),
            };
            let id = id(entry)?;
            let result = if *verb == "move" {
                store.move_to(id, &destination)
            } else {
                store.copy_to(id, &destination)
            };
            let Some(note) = memory(result)? else {
                return Err(CliError::new("That shared memory entry was not found.").into());
            };
            let place = scope_label(&note.scope).title;
            let done = if *verb == "move" { "Moved" } else { "Copied" };
            out(
                json!({"id": note.id, "place": place, "scope": note.scope}),
                &format!("{done} the note to {}.", place_words(&note.scope, &place)),
            );
        }
        ["sharing", rest @ ..] => {
            let repository = repository()
                .ok_or_else(|| CliError::usage("Open a Git repository, or choose one with --repo.", None))?;
            let sharing = match rest {
                [] => memory(store.sharing(Some(&repository)))?,
                [value] => {
                    let sharing = Sharing::parse(value)
                        .ok_or_else(|| CliError::usage("Choose shared, repository or off.", None))?;
                    memory(store.set_sharing(&repository, sharing))?;
                    sharing
                }
                _ => return Err(CliError::usage("Choose shared, repository or off.", None).into()),
            };
            let place = scope_label(&repository.scope()).title;
            let text = match sharing {
                Sharing::Shared => format!("Agents in {place} share notes with your other projects."),
                Sharing::Repository => format!("Agents in {place} keep notes to this repository."),
                Sharing::Off => format!("Shared memory is off for agents in {place}."),
            };
            let text = if rest.is_empty() {
                text
            } else {
                format!("{text} Existing notes stay where they are. Move them with `nexus memory move`.")
            };
            out(json!({"repository": place, "sharing": sharing}), &text);
        }
        ["import", from] => {
            let (agent, profiles) = profiles(from, ctx)?;
            let count = memory(native_memory::import(store, agent, &profiles, &cwd))?;
            out(json!({"imported": count}), &format!("Imported {count} entries."));
        }
        ["export", "markdown"] => {
            let repository = repository();
            if let Some(destination) = args.flag_set("output") {
                let count = memory(store.export_markdown(repository.as_ref(), &path(destination)))?;
                out(
                    json!({"exported": count, "path": destination}),
                    &format!("Exported {count} entries to {destination}."),
                );
            } else {
                let entries = memory(store.entries(repository.as_ref()))?;
                let document = format!("# Nexus shared memory\n\n{}", markdown(&entries));
                out(json!({"markdown": document, "exported": entries.len()}), &document);
            }
        }
        ["export", to] => {
            if args.flag_set("output").is_some() {
                return Err(CliError::usage("Use --output with Markdown export.", None).into());
            }
            let (agent, profiles) = profiles(to, ctx)?;
            let count = memory(native_memory::export(store, agent, &profiles[0], &cwd))?;
            out(
                json!({"exported": count}),
                &format!("Exported {count} entries to {}.", agent.entry().identity.name),
            );
        }
        _ => {
            return Err(CliError::usage(
                "Unknown shared memory command or arguments.",
                Some("Run `nexus memory --help`."),
            )
            .into());
        }
    }
    Ok(0)
}

fn checkout(folder: &Path, flag: &str) -> Result<PathBuf> {
    Repository::checkout(folder)
        .ok_or_else(|| CliError::usage(format!("Choose a folder in a Git repository for {flag}."), None).into())
}

fn skipped(ctx: &Context, count: usize) {
    if count > 0 {
        ctx.io
            .err(&format!("Skipped {count} unreadable shared memory file(s)."));
    }
}

/// "all your projects", or the repository's name.
fn place_words(scope: &Scope, place: &str) -> String {
    match scope {
        Scope::Personal | Scope::Shared => "all your projects".into(),
        Scope::Repository(_) => place.into(),
    }
}

fn saved(scope: &Scope) -> String {
    format!("Saved for {}.", place_words(scope, &scope_label(scope).title))
}

fn profiles(name: &str, ctx: &Context) -> Result<(Agent, Vec<PathBuf>)> {
    let (agent, session) = match name {
        "claude" => (Agent::Claude, SessionAgent::Claude),
        "codex" => (Agent::Codex, SessionAgent::Codex),
        _ => return Err(CliError::usage("Choose claude or codex for native memory.", None).into()),
    };
    let env = ctx.env_fn();
    let home = nexus_client::config::home_dir(&env);
    let root = accounts::desktop_data_dir(Some(&home), &|name| ctx.var(name).map(PathBuf::from))
        .map(|data| data.join("accounts"));
    let profiles = accounts::memory_profiles(root.as_deref(), session, &home, &env);
    Ok((agent, profiles))
}

fn memory<T>(result: std::io::Result<T>) -> Result<T> {
    result.map_err(|error| CliError::new(error.to_string()).into())
}

fn require_entry(found: bool) -> Result<()> {
    if found {
        Ok(())
    } else {
        Err(CliError::new("That shared memory entry was not found.").into())
    }
}
