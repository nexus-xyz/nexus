//! Where a start works in the repository: the project's folder, a new worktree, or a pull request's checkout.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{Choice, StartFlag, StartIntent, StartSource, StartText};

use super::facts::StartFacts;
use super::{refused, text};
use crate::project_defaults::Workspace;
use crate::pull_link::{pull_number, repo_of_pull, repo_of_remote};

pub(super) struct Works {
    pub worktree: StartFlag,
    pub base: StartText,
    pub branch: StartText,
    pub review: StartText,
    pub worktree_choices: Vec<bool>,
    pub bases: Vec<Choice>,
}

/// Main, even when the repository's default or checked-out branch is another. A repository without main keeps its own
/// default, the first base.
fn usual_base(bases: &[String]) -> Option<&String> {
    let named = |name: &str| bases.iter().find(|base| *base == name);
    named("origin/main").or_else(|| named("main")).or(bases.first())
}

/// Why a start may not have a worktree here, for a person. None: it may.
fn no_worktree(facts: &StartFacts, elsewhere: bool, saved_provider: bool) -> Option<&'static str> {
    if elsewhere {
        Some("A cloud machine makes its own copy of the project.")
    } else if saved_provider {
        Some("A session on a saved provider works in the project's folder.")
    } else if !facts.project.git {
        Some("This project is not a git repository.")
    } else if facts.project.bases.is_empty() && !facts.on_cloud_machine {
        Some("This repository has no commit yet.")
    } else {
        None
    }
}

/// `elsewhere`: the start makes a cloud machine, so this folder is not its workspace.
pub(super) fn resolve(
    facts: &StartFacts,
    intent: &StartIntent,
    elsewhere: bool,
    saved_provider: bool,
) -> Result<Works, ErrorObject> {
    let closed = no_worktree(facts, elsewhere, saved_provider);
    let review = intent.review.as_deref();
    if let Some(review) = review {
        if let Some(why) = closed {
            return Err(refused("review", why));
        }
        check_review(facts, review)?;
        // The checkout is the pull request's own, so a base or a branch name would do nothing.
        for (param, asked) in [("base", &intent.base), ("branch", &intent.branch)] {
            if asked.is_some() {
                return Err(refused(param, "A review works on the pull request's own branch."));
            }
        }
    }
    let worktree_choices = match closed {
        Some(_) => vec![false],
        None if review.is_some() || facts.on_cloud_machine => vec![true],
        None => vec![false, true],
    };
    let worktree = match intent.worktree {
        Some(asked) if !worktree_choices.contains(&asked) => {
            return Err(refused("worktree", closed.unwrap_or("This session needs a worktree.")));
        }
        Some(value) => StartFlag {
            value,
            from: StartSource::Asked,
        },
        None if review.is_some() => StartFlag {
            value: true,
            from: StartSource::Asked,
        },
        None => match (worktree_choices.as_slice(), saved_workspace(facts)) {
            ([only], _) => StartFlag {
                value: *only,
                from: StartSource::Default,
            },
            (_, saved) => saved,
        },
    };

    let forks = worktree.value && review.is_none();
    if !forks {
        for (param, asked) in [("base", &intent.base), ("branch", &intent.branch)] {
            if asked.is_some() {
                return Err(refused(
                    param,
                    "Only a new worktree has a base and a branch of its own.",
                ));
            }
        }
    }
    let known = &facts.project.bases;
    if let Some(base) = &intent.base
        && !known.contains(base)
        && (!more_bases(facts) || crate::git::check_ref_arg("base", base).is_err())
    {
        return Err(refused("base", format!("This repository has no branch {base}.")));
    }
    if let Some(branch) = &intent.branch {
        crate::git::check_ref_arg("branch", branch).map_err(|why| refused("branch", why))?;
    }
    let usual = usual_base(known).filter(|_| forks);
    let mut bases: Vec<&String> = if closed.is_none() {
        known.iter().collect()
    } else {
        Vec::new()
    };
    if let Some(usual) = usual_base(known) {
        bases.sort_by_key(|base| *base != usual);
    }
    Ok(Works {
        worktree,
        base: match &intent.base {
            Some(base) => text(Some(base), StartSource::Asked),
            None => text(usual, StartSource::Default),
        },
        branch: asked(&intent.branch),
        review: asked(&intent.review),
        worktree_choices,
        bases: bases
            .into_iter()
            .map(|base| Choice {
                value: base.clone(),
                name: base.clone(),
            })
            .collect(),
    })
}

/// The list of bases is cut at a limit, so a repository at the limit may have others.
pub(super) fn more_bases(facts: &StartFacts) -> bool {
    facts.project.bases.len() >= crate::git::MAX_BASES
}

fn asked(value: &Option<String>) -> StartText {
    let from = if value.is_some() {
        StartSource::Asked
    } else {
        StartSource::Default
    };
    text(value.as_ref(), from)
}

fn saved_workspace(facts: &StartFacts) -> StartFlag {
    if let Some(workspace) = facts.project.defaults.workspace {
        return StartFlag {
            value: workspace == Workspace::Worktree,
            from: StartSource::Project,
        };
    }
    match facts.pick(&["workspace"]) {
        Some("folder") => StartFlag {
            value: false,
            from: StartSource::Person,
        },
        Some("worktree") => StartFlag {
            value: true,
            from: StartSource::Person,
        },
        _ => StartFlag {
            value: true,
            from: StartSource::Default,
        },
    }
}

/// The pull request is one of this project's own: the checkout reads its number from the project's repository.
fn check_review(facts: &StartFacts, review: &str) -> Result<(), ErrorObject> {
    let repo = repo_of_pull(review);
    let own = facts.project.remotes.iter().filter_map(|remote| repo_of_remote(remote));
    let mut own = own.filter(|remote| Some(remote) == repo.as_ref());
    if own.any(|repo| pull_number(review, Some(&repo)).is_some()) {
        return Ok(());
    }
    Err(refused(
        "review",
        "Name a pull request of this project's repository by its URL.",
    ))
}
