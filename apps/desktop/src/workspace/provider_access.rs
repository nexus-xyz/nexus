//! Account and team scoped provider reads for the picker and send checks.

use gpui_kit::{App, Context, Task, Window};
use nexus_workbench::event::{SessionAgent, Via};

use super::{View, Workspace};
use crate::catalog::{self, CatalogProvider, key_access::KeyRequirement, parse_providers};

#[derive(Default)]
pub(super) struct ProviderAccess {
    team: Option<String>,
    pub(super) providers: Vec<CatalogProvider>,
    stale: bool,
    read: Option<Task<()>>,
    check: Option<Task<()>>,
}

impl ProviderAccess {
    fn provider_access_team(workspace: &Workspace, cx: &App) -> Option<String> {
        if workspace.chat_picker() {
            workspace
                .pending_chat_choices(workspace.choices.session_web_search, cx)
                .0
                .team
        } else {
            None
        }
    }

    pub(super) fn refresh_provider_access(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
        let Some(account) = workspace.account_gateway() else {
            return;
        };
        let team = Self::provider_access_team(workspace, cx);
        let request = account.provider_access(team.clone());
        let read = cx.spawn(async move |this, cx| {
            let result = request.await;
            if let Err(error) = this.update(cx, |this, cx| {
                if account.current() {
                    this.composer.edit(cx, |composer, _| {
                        let access = &mut composer.picker.provider_access;
                        match result {
                            Ok(page) => {
                                access.providers = parse_providers(&page);
                                access.stale = false;
                            }
                            Err(_) => access.stale = true,
                        }
                    });
                    cx.notify();
                }
            }) {
                eprintln!("nexus-desktop-gpui: provider access: {error}");
            }
        });
        workspace.composer.edit(cx, |composer, _| {
            let access = &mut composer.picker.provider_access;
            if access.team != team {
                access.stale = true;
            }
            access.team = team;
            access.read = Some(read);
        });
    }

    fn serving_provider<'a>(workspace: &'a Workspace, model: &str) -> Option<&'a str> {
        workspace
            .models_page
            .models
            .as_ref()?
            .iter()
            .find(|entry| entry.id == model)?
            .provider
            .as_deref()
    }

    pub(super) fn model_key_requirement<'a>(
        workspace: &Workspace,
        model: &str,
        cx: &'a App,
    ) -> Option<(&'a CatalogProvider, KeyRequirement)> {
        let access = &workspace.composer.state(cx).picker.provider_access;
        if access.stale || access.team != Self::provider_access_team(workspace, cx) {
            return None;
        }
        let serving = Self::serving_provider(workspace, model)?;
        let provider = access.providers.iter().find(|provider| provider.id == serving)?;
        Some((provider, provider.key_access.requirement()?))
    }

    pub(super) fn row_key_requirement<'a>(
        workspace: &Workspace,
        row: &super::new_code::LaunchRow,
        source: super::code_picker::Source,
        cx: &'a App,
    ) -> Option<(&'a CatalogProvider, KeyRequirement)> {
        use super::code_picker::Source;
        let gateway = source == Source::Gateway
            || (workspace.opencode_sets() == super::opencode_rows::RowSets::Route
                && workspace.opencode_on_gateway(row.agent));
        if gateway {
            Self::model_key_requirement(workspace, row.model.as_deref()?, cx)
        } else {
            None
        }
    }

    pub(super) fn check_chat_model_key(workspace: &mut Workspace, cx: &mut Context<Workspace>) -> bool {
        let Some((provider, requirement)) = workspace
            .model
            .as_ref()
            .and_then(|model| Self::model_key_requirement(workspace, &model.id, cx))
        else {
            return true;
        };
        let note = key_note(provider, requirement);
        workspace.composer.set_note(Some(note.into()), cx);
        cx.notify();
        false
    }
}

fn key_note(provider: &CatalogProvider, requirement: KeyRequirement) -> String {
    requirement.send_note(&provider.name, &provider.id)
}

#[derive(PartialEq)]
struct SendTarget {
    model: String,
    team: Option<String>,
    destination: SendDestination,
}

#[derive(PartialEq)]
enum SendDestination {
    Chat(Option<String>),
    NewCode(Option<String>),
}

impl ProviderAccess {
    fn provider_send_target(workspace: &Workspace, cx: &App) -> Option<SendTarget> {
        let (model, destination) = match &workspace.view {
            View::Chat => (
                workspace.model.as_ref()?.id.clone(),
                SendDestination::Chat(workspace.open_chat.head(cx).id().map(str::to_owned)),
            ),
            View::NewCode
                if workspace.code_form.provider.is_none()
                    && !workspace.code_form.auto_any
                    && workspace.opencode_route(workspace.code_form.agent) == Via::Nexus
                    && workspace.code_form.agent == SessionAgent::Opencode =>
            {
                (
                    workspace.form_launch_model()?,
                    SendDestination::NewCode(workspace.code_form.project.clone()),
                )
            }
            _ => return None,
        };
        Some(SendTarget {
            model,
            team: Self::provider_access_team(workspace, cx),
            destination,
        })
    }

    /// Check a Gateway model before the composer takes its draft. Only this draft and destination can resume.
    pub(super) fn defer_for_provider_key(
        workspace: &mut Workspace,
        cx: &mut Context<Workspace>,
        proceed: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> bool {
        let Some(target) = Self::provider_send_target(workspace, cx) else {
            return false;
        };
        let access = &workspace.composer.state(cx).picker.provider_access;
        let serving = Self::serving_provider(workspace, &target.model).map(str::to_owned);
        let needs_catalog = workspace.models_page.models.is_none();
        if serving.is_none() && !needs_catalog {
            return false;
        }
        let known = serving
            .as_ref()
            .and_then(|id| access.providers.iter().find(|provider| &provider.id == id));
        if known.is_some_and(|provider| !provider.key_access.key_only()) {
            return false;
        }
        if access.check.is_some() {
            return true;
        }
        let Some(account) = workspace.account_gateway() else {
            return false;
        };
        let known_name = known.map(|provider| provider.name.clone());
        let text = workspace.composer.text.read(cx).value();
        let attachments: Vec<_> = workspace.draft.all().map(|attachment| attachment.id).collect();
        let request = account.provider_access(target.team.clone());
        let models = needs_catalog.then(|| account.query(nexus_client::models::ALL.into()));
        let handle = workspace.window_handle;
        let check = cx.spawn(async move |this, cx| {
            let (answer, catalog) = futures::join!(request, async {
                match models {
                    Some(models) => models.await.ok().map(|page| catalog::parse(&page)),
                    None => None,
                }
            });
            let answer = answer.map(|page| parse_providers(&page));
            let serving = serving.or_else(|| {
                catalog
                    .as_ref()?
                    .iter()
                    .find(|model| model.id == target.model)?
                    .provider
                    .clone()
            });
            let checked = handle.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    this.composer
                        .edit(cx, |composer, _| composer.picker.provider_access.check = None);
                    if !account.current()
                        || !this.navigation_allowed()
                        || Self::provider_send_target(this, cx).as_ref() != Some(&target)
                    {
                        return;
                    }
                    this.sync_draft(window, cx);
                    if this.composer.text.read(cx).value() != text
                        || !this.draft.all().map(|attachment| attachment.id).eq(attachments)
                    {
                        return;
                    }
                    let provider = answer.as_ref().ok().and_then(|providers| {
                        providers
                            .iter()
                            .find(|provider| Some(provider.id.as_str()) == serving.as_deref())
                    });
                    let has_provider = provider.is_some();
                    let note = match provider {
                        Some(provider) => provider
                            .key_access
                            .requirement()
                            .map(|requirement| key_note(provider, requirement)),
                        None => known_name.as_deref().map(KeyRequirement::lookup_failed),
                    };
                    this.composer.edit(cx, |composer, _| {
                        let access = &mut composer.picker.provider_access;
                        access.read = None;
                        access.team = target.team;
                        match answer {
                            Ok(providers) if has_provider || known_name.is_none() => {
                                access.providers = providers;
                                access.stale = false;
                            }
                            Ok(_) | Err(_) => access.stale = true,
                        }
                    });
                    if this.models_page.models.is_none() {
                        this.models_page.models = catalog;
                    }
                    if let Some(note) = note {
                        this.composer.set_note(Some(note.into()), cx);
                        cx.notify();
                    } else {
                        proceed(this, window, cx);
                    }
                })
            });
            if let Err(error) = checked.and_then(|value| value) {
                eprintln!("nexus-desktop-gpui: provider key check: {error}");
            }
        });
        workspace
            .composer
            .edit(cx, |composer, _| composer.picker.provider_access.check = Some(check));
        true
    }
}

impl ProviderAccess {
    pub(super) fn invalidate(&mut self) {
        self.stale = true;
        self.read = None;
        self.check = None;
    }
}
