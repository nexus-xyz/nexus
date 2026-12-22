//! The Servers tab (design `pag_CAq2QUD3PExg`, boards S0–S6): the person's servers as pills, each with its status dot,
//! and under the picked one the project's copy there. Before it is set up, the very same Folder choices as This
//! computer's first run, naming the server (`computer_choices.rs`); while it sets up, the minimized set-up's row;
//! once linked, its folder, its repositories, trust and Unlink. A server that can't take a set-up says why, with the
//! one step that helps, in place of the choices. The window reads and changes all of it
//! (`project_settings_servers.rs`); the page only draws it.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::super::glyph;
use super::super::project_settings_servers::{Copy, Linked, Reach, ServerPill, Servers};
use super::ProjectPage;
use super::computer_choices::{Choices, Place, choice_words};
use super::general::{card_row, section, section_head};
use super::view::{empty_box, failure, list, note, small_button};
use crate::palette::Palette;

impl ProjectPage {
    /// The tab, as the window has it now.
    pub(super) fn servers(&self, cx: &App) -> Option<Servers> {
        let workspace = self.host.upgrade()?;
        let id = self.gateway_id()?;
        Some(Servers::of(workspace.read(cx), id, self.server.as_deref(), cx))
    }

    /// Show server `server`'s copy, and read what the tab needs of it.
    pub(super) fn pick_server(&mut self, server: String, cx: &mut Context<Self>) {
        self.server_arrival.forget();
        self.server = Some(server);
        self.read_server(cx);
        cx.notify();
    }

    /// Server `server` (named `name`) picked, with a folder to pick there: New session's "Use a folder already on
    /// {server}" (board N2). The window calls this while it updates, so the read waits.
    pub(in crate::workspace) fn choose_folder_on(
        &mut self,
        server: String,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.server_arrival.forget();
        self.server = Some(server.clone());
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| this.read_server(cx));
        })
        .detach();
        self.open_browse(server, name, window, cx);
        cx.notify();
    }

    /// Read whether agents trust the picked server's folder.
    pub(super) fn read_server(&mut self, cx: &mut Context<Self>) {
        let (Some(servers), Some(id)) = (self.servers(cx), self.gateway_id().map(str::to_string)) else {
            return;
        };
        let Some((server, _)) = servers.picked else {
            return;
        };
        let _ = self
            .host
            .update(cx, |workspace, cx| Servers::read(workspace, &id, &server.id, cx));
    }

    pub(super) fn render_servers(&mut self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(servers) = self.servers(cx) else {
            return div().into_any_element();
        };
        let column = super::view::column();
        let Some((server, copy)) = servers.picked.clone() else {
            // No server yet (board S0): the way to add one.
            self.server_arrival.forget();
            return column.child(self.render_no_servers(palette, cx)).into_any_element();
        };
        let column = column.child(self.render_pills(&servers.pills, &server.id, palette, cx));
        let now = std::time::Instant::now();
        let linked = matches!(copy, Copy::Linked(_)) && server.reach == Reach::Ready;
        self.server_arrival.see(linked, now);
        // Can't connect lands at once: a failure doesn't animate (board M1).
        let body = match (&server.reach, copy) {
            (Reach::Ready, Copy::None { clone_to }) => self
                .render_server_choices(&server, servers.repos, clone_to, palette, cx)
                .into_any_element(),
            (Reach::Ready, Copy::SettingUp(setting_up)) => {
                let head = choice_words(Place::Server(&server.name), 0).setting_up;
                self.render_setting_up(&setting_up, head, palette, cx)
                    .into_any_element()
            }
            (Reach::Ready, Copy::Linked(linked)) => self.render_linked(&server, &linked, palette, cx),
            (reach, _) => {
                return column
                    .child(render_unreachable(&server, reach, palette, cx))
                    .into_any_element();
            }
        };
        // Another server's section cross-fades in (board M1).
        let body = div().child(body);
        let swap = ElementId::Name(format!("project-server-swap-{}", server.id).into());
        column.child(crate::motion::fade_in(body, swap)).into_any_element()
    }

    /// Board S0: nobody has added a server yet.
    fn render_no_servers(&self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let add = small_button(
            "project-servers-add",
            Some(Lucide::Plus),
            "Add a server…",
            false,
            true,
            palette,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.here_do(window, cx, |workspace, _, _, window, cx| {
                Servers::add_server(workspace, window, cx)
            });
        }));
        section(
            section_head("Servers", Some("None yet".into()), None, palette),
            None,
            v_flex()
                .child(empty_box(
                    "project-servers-none",
                    "Add a server",
                    "A Linux machine you reach over SSH. Nexus installs its host there and runs sessions on it.",
                    Some(add.into_any_element()),
                    palette,
                ))
                .child(div().mt(px(8.)).child(note(
                    Lucide::Info,
                    "A Host from ~/.ssh/config works too. Servers are yours: other members don't see them.",
                    palette,
                ))),
            palette,
        )
    }

    /// The row of servers: a pill each, with its status dot, then Add a server….
    fn render_pills(&self, pills: &[ServerPill], picked: &str, palette: Palette, cx: &mut Context<Self>) -> Div {
        let mut row = h_flex().flex_wrap().gap(px(6.)).mb(px(20.));
        for pill in pills {
            let on = pill.id == picked;
            let id = pill.id.clone();
            let key = SharedString::from(format!("project-server-pill-{}", pill.id));
            let selector = if on { format!("{key}-on") } else { key.to_string() };
            row = row.child(
                h_flex()
                    .id(key)
                    .debug_selector(move || selector.clone())
                    .h(px(30.))
                    .px(px(12.))
                    .gap(px(7.))
                    .rounded_full()
                    .border_1()
                    .text_size(px(12.5))
                    .when(on, |pill| {
                        pill.bg(palette.raised)
                            .border_color(palette.border)
                            .text_color(palette.strong)
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .when(!on, |pill| {
                        pill.border_color(transparent_black())
                            .text_color(palette.muted)
                            .cursor_pointer()
                            .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
                            .on_click(cx.listener(move |this, _, _, cx| this.pick_server(id.clone(), cx)))
                    })
                    .child(dot(&pill.reach, palette))
                    .child(pill.name.clone()),
            );
        }
        let add = small_button(
            "project-servers-add",
            Some(Lucide::Plus),
            "Add a server…",
            true,
            true,
            palette,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.here_do(window, cx, |workspace, _, _, window, cx| {
                Servers::add_server(workspace, window, cx)
            });
        }));
        row.child(add)
    }

    /// Board S1: the Folder choices, naming the server.
    fn render_server_choices(
        &self,
        server: &ServerPill,
        repos: usize,
        clone_to: String,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (set_up_id, browse_id, name) = (server.id.clone(), server.id.clone(), server.name.clone());
        let choices = Choices {
            key: "project-server",
            words: choice_words(Place::Server(&server.name), repos),
            repos,
            clone_to: Some(clone_to),
            set_up: Box::new(move |this, window, cx| {
                let server = set_up_id.clone();
                this.here_do(window, cx, move |workspace, _, gateway, window, cx| {
                    if let Some(id) = gateway {
                        Servers::set_up(workspace, id, &server, window, cx);
                    }
                });
            }),
            choose: Box::new(move |this, window, cx| this.open_browse(browse_id.clone(), name.clone(), window, cx)),
        };
        self.render_choices(choices, palette, cx)
    }

    /// Board S5: the folder linked on the server, its repositories, trust and Unlink.
    fn render_linked(
        &self,
        server: &ServerPill,
        linked: &Linked,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = std::time::Instant::now();
        let (rising, seq) = (self.server_arrival.rising(now), self.server_arrival.seq);
        // A folder linked just now: it and the parts that need it rise into place (board M1).
        let arrive = |element: Div, part: &'static str| -> AnyElement {
            if rising {
                crate::motion::arrive(element, ElementId::NamedInteger(part.into(), seq), 4.).into_any_element()
            } else {
                element.into_any_element()
            }
        };
        let (change_id, change_name) = (server.id.clone(), server.name.clone());
        let change =
            small_button("project-server-change", None, "Change…", false, true, palette).on_click(cx.listener(
                move |this, _, window, cx| this.open_browse(change_id.clone(), change_name.clone(), window, cx),
            ));
        let shown = linked
            .folder
            .clone()
            .unwrap_or_else(|| format!("A folder on {}", server.name));
        let field = h_flex()
            .debug_selector(|| "project-server-folder".into())
            .h(px(36.))
            .pl(px(10.))
            .pr(px(4.))
            .gap(px(8.))
            .rounded(px(crate::tokens::radius::CONTROL))
            .border_1()
            .border_color(palette.border)
            .child(glyph(Lucide::Folder, palette.icon).size(px(14.)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .font_family(crate::pages::ui::MONO)
                    .text_size(px(12.5))
                    .child(shown),
            )
            .child(change);
        let mut folder = v_flex().child(field);
        if !linked.repos.is_empty() {
            let rows = linked
                .repos
                .iter()
                .enumerate()
                .map(|(ix, repo)| {
                    card_row(
                        format!("project-server-repo-{ix}"),
                        Lucide::GitBranch,
                        repo.full_name.clone(),
                        None,
                        palette,
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(crate::pages::ui::MONO)
                            .text_size(px(12.))
                            .text_color(palette.faint)
                            .child(format!("{}/", repo.dir)),
                    )
                    .into_any_element()
                })
                .collect();
            folder = folder.child(div().mt(px(8.)).child(list(rows, palette)));
        }
        let folder = section(
            section_head(
                "Folder",
                Some(format!("This project's own copy on {}", server.name)),
                None,
                palette,
            ),
            None,
            folder,
            palette,
        );
        v_flex()
            .child(arrive(folder, "server-arrive-folder"))
            .child(arrive(
                self.render_runs(linked.runs.clone(), "project-server-runs", palette, cx),
                "server-arrive-runs",
            ))
            .child(arrive(
                self.render_server_agents(server, linked, palette, cx),
                "server-arrive-agents",
            ))
            .into_any_element()
    }

    /// Trust the folder on the server, and Unlink this folder.
    fn render_server_agents(
        &self,
        server: &ServerPill,
        linked: &Linked,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let locked = linked.trusted.is_none() || linked.trust_saving;
        let trusted = linked.trusted.unwrap_or(false);
        let switch = crate::pages::ui::switch("project-server-trust", trusted, locked, palette)
            .debug_selector(|| "project-server-trust".into());
        let trust_server = server.id.clone();
        let switch = if locked {
            switch
        } else {
            switch.on_click(cx.listener(move |this, _, window, cx| {
                let server = trust_server.clone();
                this.here_do(window, cx, move |workspace, _, gateway, _, cx| {
                    if let Some(id) = gateway {
                        Servers::set_trust(workspace, id, &server, !trusted, cx);
                    }
                });
            }))
        };
        let detail = if linked.trusted.is_none() && !linked.trust_reading {
            "Could not check this folder's trust.".to_string()
        } else {
            "Agents skip the trust question when they open it there.".to_string()
        };
        let trust = card_row(
            "project-server-trust-row",
            Lucide::Shield,
            format!("Trust this folder on {}", server.name),
            Some(detail.into()),
            palette,
        )
        .child(switch);
        let unlink_server = server.id.clone();
        let unlink = card_row(
            "project-server-unlink-row",
            Lucide::FolderOpen,
            "Unlink this folder",
            Some(format!("Sessions stop running here. Nothing on {} is deleted.", server.name).into()),
            palette,
        )
        .child(
            small_button("project-server-unlink", None, "Unlink", false, true, palette).on_click(cx.listener(
                move |this, _, window, cx| {
                    let server = unlink_server.clone();
                    this.here_do(window, cx, move |workspace, _, gateway, _, cx| {
                        if let Some(id) = gateway {
                            Servers::unlink(workspace, id, &server, cx);
                        }
                    });
                },
            )),
        );
        section(
            section_head("Agents in this folder", None, None, palette),
            None,
            list(vec![trust.into_any_element(), unlink.into_any_element()], palette),
            palette,
        )
    }
}

/// Board S6: why the server can't take a set-up now, with the one step that helps. Nothing that would fail is offered.
fn render_unreachable(server: &ServerPill, reach: &Reach, palette: Palette, cx: &mut Context<ProjectPage>) -> Div {
    let id = server.id.clone();
    let body: AnyElement = match reach {
        Reach::Connecting => note(Lucide::Info, format!("Connecting to {}…", server.name), palette)
            .debug_selector(|| "project-server-connecting".into())
            .into_any_element(),
        Reach::SignIn => {
            let sign_in = small_button("project-server-sign-in", None, "Sign in", false, true, palette).on_click(
                cx.listener(move |this, _, window, cx| {
                    let id = id.clone();
                    this.here_do(window, cx, move |workspace, _, _, window, cx| {
                        Servers::sign_in(workspace, &id, window, cx)
                    });
                }),
            );
            failure(
                "project-server-sign-in-line",
                format!("{} isn't signed in to Nexus.", server.name),
                "Sessions can't start there until it is.",
                Some(super::view::actions(vec![sign_in.into_any_element()])),
                palette,
            )
            .into_any_element()
        }
        Reach::CantConnect(why) => {
            let retry = small_button(
                "project-server-retry",
                Some(Lucide::RefreshCw),
                "Try again",
                false,
                true,
                palette,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                let id = id.clone();
                this.here_do(window, cx, move |_, _, _, _, cx| Servers::retry(&id, cx));
            }));
            failure(
                "project-server-cant-connect",
                format!("Can't connect to {}.", server.name),
                format!("{why} Set-up needs it online."),
                Some(super::view::actions(vec![retry.into_any_element()])),
                palette,
            )
            .into_any_element()
        }
        Reach::Ready => div().into_any_element(),
    };
    section(
        section_head("Folder", Some(server.name.clone()), None, palette),
        None,
        body,
        palette,
    )
}

/// A server's status dot: the hue carries its status only.
fn dot(reach: &Reach, palette: Palette) -> Div {
    let color = match reach {
        Reach::Ready => palette.status_running,
        Reach::Connecting => palette.faint,
        Reach::SignIn => palette.status_waiting,
        Reach::CantConnect(_) => palette.status_failed,
    };
    div().flex_none().size(px(7.)).rounded_full().bg(color)
}
