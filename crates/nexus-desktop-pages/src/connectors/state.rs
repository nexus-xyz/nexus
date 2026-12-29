use super::*;
use nexus_client::connectors as wire;

// ------------------------------------------------------------------ The page

/// Keep the last successful snapshot after a refresh failure. An initial failure remains an error.
pub(super) fn refreshed<T>(
    current: &mut Load<T>,
    answer: Result<T, String>,
    errors: &mut HashMap<&'static str, String>,
    part: &'static str,
) {
    match answer {
        Ok(value) => {
            *current = Load::Ready(value);
            errors.remove(part);
        }
        Err(error) => {
            errors.insert(part, error.clone());
            if !matches!(current, Load::Ready(_)) {
                *current = Load::Failed(error.into());
            }
        }
    }
}

pub(super) struct ConnectorsPage {
    pub(super) refresh_errors: HashMap<&'static str, String>,
    pub(super) revision: u64,
    pub(super) accounts_revision: u64,
    pub(super) ctx: Ctx,
    /// Whose settings this page holds.
    pub(super) side: Side,
    pub(super) gallery: gallery::Gallery,
    pub(super) columns: u16,
    pub(super) drawer: drawer::Drawer,
    /// What each opened connector lets agents do, read when its row first opens.
    pub(super) abilities: HashMap<String, Load<Vec<Ability>>>,
    /// The connector whose abilities list is unfolded.
    pub(super) abilities_open: Option<String>,
    pub(super) me: Load<Rights>,
    pub(super) catalog: Load<Vec<Connector>>,
    pub(super) connections: Load<Vec<Connection>>,
    /// Owners and admins only: `None` for anyone else.
    pub(super) availability: Option<Load<Vec<Availability>>>,
    pub(super) access_review: Option<access_review::AccessReview>,
    pub(super) chat: Option<Load<bool>>,
    pub(super) chat_editor: chat_review::Editor,
    /// The connector whose details are open.
    pub(super) open: Option<String>,
    /// A key form's inputs (`<connector>|<scope>|<field>`) and the teams inputs (`<connector>|teams`).
    pub(super) inputs: HashMap<String, Entity<InputState>>,
    /// The action in flight, by its key.
    pub(super) busy: Option<String>,
    /// The account a first Disconnect click picked: (connector, account, scope).
    pub(super) confirm: Option<(String, String, String)>,
    /// The last action's result, by connector (`""` for chat writes).
    pub(super) notice: Option<(String, Result<String, String>)>,
    /// The filter over the cards: a connector's name or line.
    pub(super) filter: Entity<InputState>,
    pub(super) _filter_changes: Subscription,
    /// The folded groups a person opened, by heading.
    pub(super) unfolded: Vec<&'static str>,
    /// The connector whose key form a person opened under its OAuth button (`Use an API key instead`).
    pub(super) key_form: Option<String>,
    /// After an OAuth start: re-reads the connections until the new account shows, so no Refresh is needed.
    pub(super) _oauth_poll: Task<()>,
}

impl ConnectorsPage {
    /// A saved answer cannot authorize actions. Keep the account guard in `read` and reject late refreshes.
    fn read_current(
        &self,
        path: &str,
        cx: &mut Context<Self>,
        mut apply: impl FnMut(&mut Self, Result<Value, String>, &mut Context<Self>) + 'static,
    ) {
        let revision = self.revision;
        let mut request = self.ctx.gateway.query(path.into());
        request.take_cached();
        super::read(cx, request, move |page, answer, cx| {
            if revision == page.revision {
                apply(page, answer, cx);
            }
        });
    }

    pub(super) fn load(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        self.accounts_revision += 1;
        self.chat = None;
        self.chat_editor = Default::default();
        self.access_review = None;
        self.inputs.retain(|key, _| !key.ends_with("|teams"));
        self.availability = None;
        self.abilities.clear();
        self.abilities_open = None;
        self.me = Load::Loading;
        self.gallery.shelves = Default::default();
        self.refresh_errors.clear();
        self.read_current(nexus_client::account::TENANT, cx, |this, answer, cx| match answer {
            Ok(me) => {
                let rights = parse_rights(&me);
                refreshed(&mut this.me, Ok(rights), &mut this.refresh_errors, "access");
                this.load_rest(rights, cx);
            }
            Err(error) => refreshed(&mut this.me, Err(plain(&error)), &mut this.refresh_errors, "access"),
        });
    }

    pub(super) fn load_rest(&mut self, rights: Rights, cx: &mut Context<Self>) {
        self.catalog = Load::Loading;
        self.connections = Load::Loading;
        self.read_current(wire::CATALOG, cx, |this, answer, cx| {
            refreshed(
                &mut this.catalog,
                answer
                    .map(|answer| {
                        // Chat cards and connector marks read this cache, and `parse_connectors` reads it back.
                        nexus_desktop_core::agent_cards::remember_catalog(&answer);
                        parse_connectors(&answer)
                    })
                    .map_err(|error| plain(&error)),
                &mut this.refresh_errors,
                "catalog",
            );
            this.update_gallery();
            if let Some(name) = this.open.clone()
                && matches!(&this.catalog, Load::Ready(items) if items.iter().any(|item| item.name == name && (this.side == Side::Org || !item.operations.is_empty())))
                && (this.side == Side::Mine || matches!(this.me, Load::Ready(rights) if rights.manage))
            {
                this.load_abilities(name, cx);
            }
        });
        if rights.own {
            self.load_connections(cx);
        } else {
            self.connections = Load::Ready(Vec::new());
            self.update_gallery();
        }
        // Only the organization's page shows who can use each connector and chat's switch.
        if rights.manage && self.side == Side::Org {
            self.availability.get_or_insert(Load::Loading);
            self.chat.get_or_insert(Load::Loading);
            self.read_current(wire::AVAILABILITY, cx, |this, answer, _| {
                refreshed(
                    this.availability.get_or_insert(Load::Loading),
                    answer
                        .and_then(|answer| access_review::access_snapshot(&answer))
                        .map_err(|error| plain(&error)),
                    &mut this.refresh_errors,
                    "availability",
                );
            });
            self.read_chat(cx);
        } else {
            self.availability = None;
            self.chat = None;
        }
    }

    pub(super) fn load_connections(&mut self, cx: &mut Context<Self>) {
        self.accounts_revision += 1;
        let accounts_revision = self.accounts_revision;
        self.read_current(wire::CONNECTIONS, cx, move |this, answer, _| {
            if this.accounts_revision != accounts_revision {
                return;
            }
            refreshed(
                &mut this.connections,
                answer
                    .map(|answer| parse_connections(&answer))
                    .map_err(|error| plain(&error)),
                &mut this.refresh_errors,
                "connections",
            );
            this.update_gallery();
        });
    }

    /// Open or close a connector's details. Opening makes the inputs its forms need.
    pub(super) fn toggle(&mut self, card: &Card, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.as_deref() == Some(card.connector.name.as_str()) {
            self.dismiss(window, cx);
            return;
        }
        self.drop_reviews();
        self.open = Some(card.connector.name.clone());
        self.drawer.open(window, cx);
        self.confirm = None;
        let name = &card.connector.name;
        let needs_detail = match self.side {
            Side::Org => !matches!(self.abilities.get(name), Some(Load::Loading)),
            Side::Mine => !card.connector.operations.is_empty() && !self.abilities.contains_key(name),
        };
        if needs_detail {
            self.load_abilities(name.clone(), cx);
        }
        for scope in ["user", "org"] {
            for field in &card.connector.fields {
                let key = format!("{name}|{scope}|{}", field.name);
                if self.inputs.contains_key(&key) {
                    continue;
                }
                let placeholder = field.placeholder.clone().unwrap_or_default();
                let secret = field.secret;
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).masked(secret));
                self.inputs.insert(key, input);
            }
        }
        cx.notify();
    }

    /// Read what a connector lets agents do: the list's operations carry no effect, so Read and Change need its detail.
    fn load_abilities(&mut self, name: String, cx: &mut Context<Self>) {
        self.chat_editor.details.remove(&name);
        self.abilities.insert(name.clone(), Load::Loading);
        let path = wire::connector(&name);
        self.read_current(&path, cx, move |this, answer, _| {
            match answer {
                Ok(answer) => {
                    if let Some(info) = nexus_desktop_core::agent_cards::remember_connector(&answer)
                        && let Load::Ready(catalog) = &mut this.catalog
                        && let Some(row) = catalog.iter_mut().find(|c| c.name == name)
                    {
                        row.presentation = info;
                    }
                    this.abilities
                        .insert(name.clone(), Load::Ready(parse_abilities(&answer)));
                    if this.side == Side::Org && answer["name"].as_str() == Some(name.as_str()) {
                        this.chat_editor.details.insert(name.clone(), answer);
                    }
                }
                // A saved read stays when its refresh fails.
                Err(error) => {
                    if !matches!(this.abilities.get(&name), Some(Load::Ready(_))) {
                        this.abilities.insert(name.clone(), Load::Failed(plain(&error).into()));
                    }
                }
            }
            if !this.chat_editor.current_additions(&name) {
                this.chat_editor.draft = None;
                this.chat_editor.review = None;
                this.notice = Some((
                    name.clone(),
                    Err("Could not verify the selected writes. Select them again.".into()),
                ));
            }
        });
    }

    /// Fold or unfold a connector's list of abilities.
    pub(super) fn toggle_abilities(&mut self, name: &str, cx: &mut Context<Self>) {
        self.abilities_open = match self.abilities_open.as_deref() == Some(name) {
            true => None,
            false => Some(name.to_string()),
        };
        cx.notify();
    }

    pub(super) fn input_text(&self, key: &str, cx: &App) -> String {
        self.inputs
            .get(key)
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default()
    }

    pub(super) fn done(&mut self, connector: &str, result: Result<String, String>) {
        self.busy = None;
        self.notice = Some((connector.to_string(), result.map_err(|error| plain(&error))));
    }

    /// Owners and admins: who may use a connector, and for which teams.
    pub(super) fn set_availability(&mut self, reviewed: Availability, cx: &mut Context<Self>) {
        let connector = reviewed.name.clone();
        let teams = &reviewed.teams;
        let mut body = json!({ "availability": reviewed.level });
        if !teams.is_empty() {
            body["teams"] = json!(teams);
        }
        self.busy = Some(format!("{connector}|availability"));
        let path = wire::availability(&connector);
        let revision = self.revision;
        // With a version, the Gateway refuses the save when another admin saved first.
        let request: crate::backend::Request = match &reviewed.version {
            Some(version) => {
                let key = uuid::Uuid::new_v4().to_string();
                let write = self
                    .ctx
                    .gateway
                    .write_matched(Verb::Put, path, Some(body), key, format!("\"{version}\""));
                Box::pin(async move {
                    write.await.map_err(|error| match error {
                        nexus_client::Error::Core(error) if error.status == 412 => {
                            "Someone else changed this. Review the current access before saving again.".to_string()
                        }
                        error => error.to_string(),
                    })
                })
            }
            None => Box::pin(self.ctx.gateway.request(Verb::Put, path, Some(body))),
        };
        fetch(cx, request, move |this, answer, cx| {
            if revision != this.revision || !this.ctx.gateway.current() {
                this.busy = None;
                return;
            }
            let saved = answer.and_then(|answer| {
                parse_one_availability(&answer)
                    .filter(|saved| access_review::valid_rule(&answer, saved))
                    .map(|mut saved| {
                        saved.teams.sort();
                        saved.teams.dedup();
                        saved
                    })
                    .filter(|saved| {
                        saved.name == connector && saved.level == reviewed.level && saved.teams == reviewed.teams
                    })
                    .ok_or_else(|| "Could not verify the saved access. Refresh to check it.".to_string())
            });
            match saved {
                Ok(saved) => {
                    let line = format!("{}: {}.", connector_name(&connector), availability_status(&saved).label);
                    if let Some(Load::Ready(list)) = &mut this.availability {
                        match list.iter_mut().find(|item| item.name == saved.name) {
                            Some(item) => *item = saved,
                            None => list.push(saved),
                        }
                    }
                    this.done(&connector, Ok(line));
                    // Policy changes also change the catalog's per-person `usable` result.
                    this.load(cx);
                }
                Err(error) => {
                    this.inputs.remove(&format!("{connector}|teams"));
                    this.done(&connector, Err(error));
                    // Show the rule as it is now. The write is never replayed.
                    this.load(cx);
                }
            }
        });
        cx.notify();
    }

    pub(super) fn account_action_busy(&self) -> bool {
        self.busy.is_some()
            || !self.refresh_errors.is_empty()
            || self.access_review.is_some()
            || self.chat_editor.draft.is_some()
            || self.chat_editor.review.is_some()
    }

    fn may_manage_account(&self, scope: &str) -> bool {
        let Load::Ready(rights) = &self.me else { return false };
        !self.account_action_busy()
            && self.ctx.gateway.current()
            && match (self.side, scope) {
                (Side::Mine, "user") => rights.own,
                (Side::Org, "org") => rights.manage,
                _ => false,
            }
    }

    /// Connect an account with a key form.
    pub(super) fn connect(
        &mut self,
        connector: &Connector,
        scope: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.may_manage_account(scope) {
            return;
        }
        let mut body = Map::new();
        for field in &connector.fields {
            let key = format!("{}|{scope}|{}", connector.name, field.name);
            let value = self.input_text(&key, cx);
            let value = if field.secret { value } else { value.trim().to_string() };
            if value.is_empty() {
                if field.required {
                    self.notice = Some((connector.name.clone(), Err(format!("Fill in {}.", field.label))));
                    cx.notify();
                    return;
                }
                continue;
            }
            body.insert(field.name.clone(), Value::String(value));
        }
        body.insert("scope".into(), json!(scope));
        // The typed secrets leave the page as soon as they are sent.
        for field in connector.fields.iter().filter(|field| field.secret) {
            if let Some(input) = self.inputs.get(&format!("{}|{scope}|{}", connector.name, field.name)) {
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        self._oauth_poll = Task::ready(());
        let revision = self.revision;
        let name = connector.name.clone();
        self.busy = Some(format!("{name}|{scope}|connect"));
        let path = wire::connect(&name);
        let request = self.ctx.gateway.request(Verb::Post, path, Some(Value::Object(body)));
        fetch(cx, request, move |this, answer, cx| match answer {
            _ if this.revision != revision || !this.ctx.gateway.current() => this.busy = None,
            Ok(answer) => {
                let accounts: Vec<String> = parse_connections(&answer)
                    .iter()
                    .map(|item| match &item.identity {
                        Some(identity) => format!("{} as {identity}", item.name),
                        None => item.name.clone(),
                    })
                    .collect();
                this.done(
                    &name,
                    Ok(format!("Connected {}: {}.", connector_name(&name), accounts.join(", "))),
                );
                this.load_connections(cx);
            }
            Err(error) => this.done(&name, Err(error)),
        });
        cx.notify();
    }

    /// Connect with OAuth: the vendor's consent page opens in the browser, and Nexus UI finishes it.
    pub(super) fn start_oauth(&mut self, connector: String, scope: &'static str, cx: &mut Context<Self>) {
        self.begin_oauth(connector, scope, None, cx);
    }

    pub(super) fn begin_oauth(
        &mut self,
        connector: String,
        scope: &'static str,
        reconnect: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.may_manage_account(scope) {
            return;
        }
        self._oauth_poll = Task::ready(());
        let revision = self.revision;
        self.busy = Some(format!("{connector}|{scope}|connect"));
        let request = super::oauth_request(&self.ctx.gateway, &connector, scope);
        fetch(cx, request, move |this, answer, cx| {
            if this.revision != revision || !this.ctx.gateway.current() {
                this.busy = None;
                return;
            }
            match super::authorize_url(answer) {
                Ok(url) => this.open_consent(url, connector, scope, reconnect, cx),
                Err(error) => this.done(&connector, Err(error)),
            }
        });
        cx.notify();
    }

    /// Disconnect an account: the first click asks, the second does it.
    pub(super) fn disconnect(&mut self, item: &Connection, cx: &mut Context<Self>) {
        if !self.may_manage_account(&item.scope) {
            return;
        }
        let picked = (item.connector.clone(), item.account.clone(), item.scope.clone());
        if self.confirm.as_ref() != Some(&picked) {
            self.confirm = Some(picked);
            cx.notify();
            return;
        }
        self.confirm = None;
        self._oauth_poll = Task::ready(());
        let revision = self.revision;
        let connector = item.connector.clone();
        let account_name = item.name.clone();
        self.busy = Some(format!("{connector}|{}|disconnect", item.account));
        let path = wire::disconnect(&connector, &item.account, item.scope == "org");
        let request = self.ctx.gateway.request(Verb::Delete, path, None);
        fetch(cx, request, move |this, answer, cx| match answer {
            _ if this.revision != revision || !this.ctx.gateway.current() => this.busy = None,
            Ok(answer) => {
                let gone = parse_disconnected(&answer).unwrap_or(account_name);
                this.done(
                    &connector,
                    Ok(format!("Disconnected {} {gone}.", connector_name(&connector))),
                );
                this.load_connections(cx);
            }
            Err(error) => this.done(&connector, Err(error)),
        });
        cx.notify();
    }
}
