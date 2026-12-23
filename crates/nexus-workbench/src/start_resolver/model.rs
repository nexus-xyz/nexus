//! The model of a start and its effort, from the models that its agent runs on the route that pays.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::start::{Choice, StartIntent, StartSource, StartText};

use super::facts::StartFacts;
use super::payer::Payer;
use super::rules::{SavedModel, drops_model, saved_model};
use super::{refused, text};
use crate::agent_models::{Model, levels};
#[cfg(feature = "opencode")]
use crate::event::Via;
use crate::event::{Effort, SessionAgent};
use crate::harness::harness;

const AUTO: &str = "auto";
/// Asks for the agent's own model, or the model's own effort, over what the project or the person saved.
pub(super) const DEFAULT: &str = "default";

/// The models of a start's agent, on the route that pays for it.
pub(super) struct Catalog {
    pub models: Vec<Model>,
    /// The agent runs no other model.
    complete: bool,
    /// Gateway's router may pick the model.
    pub auto: bool,
    /// A saved server runs its own models, and none of the agent's.
    server: bool,
}

impl Catalog {
    pub fn of(facts: &StartFacts, agent: SessionAgent, payer: &Payer) -> Catalog {
        let auto = !facts.signed_out
            && agent
                .coding()
                .is_some_and(|coding| coding.entry().billing.gateway.is_some());
        let listed = |models, complete, auto| Catalog {
            models,
            complete,
            auto,
            server: false,
        };
        if let Some(served) = payer.saved.and_then(|saved| saved.models.as_ref()) {
            let models = served.iter().map(|id| Model {
                id: id.clone(),
                name: id.clone(),
                efforts: Vec::new(),
                synthetic_default: false,
                resolved_id: None,
                fast: false,
            });
            return Catalog {
                server: true,
                ..listed(models.collect(), true, false)
            };
        }
        if agent == SessionAgent::Nexus {
            return listed(facts.gateway_models.clone(), true, auto);
        }
        let known = facts.agent(agent);
        let own = known.map(|known| known.models.clone()).unwrap_or_default();
        #[cfg(feature = "opencode")]
        if agent == SessionAgent::Opencode {
            // Each route has its own models, and one of the other route runs nowhere.
            if payer.via != Via::Nexus || facts.gateway_models.is_empty() {
                return listed(own, true, auto);
            }
            let mut models = facts.gateway_models.clone();
            // OpenCode reports no levels for a model it reaches through Gateway.
            models.iter_mut().for_each(|model| model.efforts.clear());
            return listed(models, true, auto);
        }
        listed(own, known.is_some_and(|known| known.complete), auto)
    }

    pub fn choices(&self) -> Vec<Choice> {
        let choice = |id: &str, name: &str| Choice {
            value: id.into(),
            name: name.into(),
        };
        let auto = self.auto.then(|| choice(AUTO, "Auto"));
        // The Default entry is no model: a start without a model runs it.
        let listed = self.models.iter().filter(|model| model.id != "default");
        auto.into_iter()
            .chain(listed.map(|model| choice(&model.id, &model.name)))
            .collect()
    }

    /// The efforts of `model`.
    pub fn efforts(&self, agent: SessionAgent, model: Option<&str>) -> Vec<Choice> {
        let levels = levels::levels(agent, &self.models, model).into_iter();
        levels
            .map(|level| Choice {
                value: level.as_str().into(),
                name: effort_name(level).into(),
            })
            .collect()
    }

    fn may(&self, id: &str) -> bool {
        if levels::is_auto(id) {
            return self.auto;
        }
        let named = |model: &Model| model.id == id || model.resolved_id.as_deref() == Some(id);
        !id.trim().is_empty() && (!self.complete || self.models.is_empty() || self.models.iter().any(named))
    }
}

/// The model and its effort: they are saved as a pair, so a new model keeps the effort only when it has that level.
pub(super) fn resolve(
    intent: &StartIntent,
    facts: &StartFacts,
    agent: SessionAgent,
    any_agent: bool,
    catalog: &Catalog,
) -> Result<(StartText, StartText), ErrorObject> {
    use StartSource::{Asked, Default, Person};
    let SavedModel {
        model: saved,
        mut effort,
        from: saved_from,
    } = saved_model(&facts.picks, &facts.project.defaults, agent);
    let model = if intent.model.as_deref() == Some(DEFAULT) {
        effort = None;
        text(None::<String>, Asked)
    } else if let Some(asked) = &intent.model {
        if !catalog.may(asked) {
            return Err(refused(
                "model",
                format!("{} has no model {asked} here.", crate::driver::label(agent)),
            ));
        }
        effort = effort.filter(|level| levels::levels(agent, &catalog.models, Some(asked)).contains(level));
        text(Some(asked), Asked)
    } else if catalog.server {
        effort = None;
        match catalog.models.as_slice() {
            [only] => text(Some(&only.id), Default),
            _ => text(None::<String>, Default),
        }
    } else if any_agent {
        text(Some(AUTO), Person)
    } else {
        // OpenCode's saved model may be of its other route: it runs OpenCode's default then.
        let drops = saved
            .as_deref()
            .is_some_and(|id| drops_model(agent, id, &catalog.models));
        if drops {
            effort = None;
        }
        let from = match saved_from {
            Person if drops => Default,
            from => from,
        };
        text(saved.filter(|_| !drops), from)
    };
    if model.value.as_deref().is_some_and(levels::is_auto) {
        effort = None;
    }
    let effort = match &intent.effort {
        Some(asked) if asked == DEFAULT => text(None::<String>, Asked),
        Some(asked) => {
            let model = model.value.as_deref();
            let levels = levels::levels(agent, &catalog.models, model);
            // The agent did not say its models yet, so nothing says that this one has no such level.
            let unknown = catalog.models.is_empty() && !model.is_some_and(levels::is_auto);
            let features = harness(agent).session_features();
            let may = |level| {
                levels.contains(&level)
                    || (unknown && features.effort_selection && features.accepts_advertised_effort(level))
            };
            if !Effort::parse(asked).is_some_and(may) {
                return Err(refused("effort", format!("This model has no effort {asked}.")));
            }
            text(Some(asked), Asked)
        }
        None => text(
            effort.map(Effort::as_str),
            if effort.is_some() { Person } else { Default },
        ),
    };
    Ok((model, effort))
}

fn effort_name(effort: Effort) -> &'static str {
    match effort {
        Effort::Disabled => "None",
        Effort::Minimal => "Minimal",
        Effort::Low => "Low",
        Effort::Medium => "Medium",
        Effort::High => "High",
        Effort::Xhigh => "XHigh",
        Effort::Max => "Max",
        Effort::Ultra => "Ultra",
        Effort::Persistent => "Persistent",
    }
}
