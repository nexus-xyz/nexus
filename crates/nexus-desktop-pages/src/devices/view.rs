//! The Devices page's view: its cards and rows. `devices.rs` holds the state, the requests and the keys; this file only
//! draws them.

use super::*;

/// This device's group in Settings search.
const THIS_DEVICE: &str = "this-device";

pub(crate) fn build_locked(cx: &mut App) -> AnyView {
    ui::locked_page(cx, |palette| {
        v_flex()
            .child(ui::group_head("This device", palette))
            .child(ui::skeleton(1, palette))
            .into_any_element()
    })
}

impl DevicesPage {
    fn render_this_device(&self, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let row = |name: String, detail: String| {
            ui::card_row()
                .child(device_tile(&name, p))
                .child(ui::setting_lines(name, detail, p).flex_1())
        };
        let Some(me) = self.me() else {
            let name = crate::computer_name::desktop_label();
            if !self.gateway_trusts {
                return ui::card_frame(p).child(row(name, "This computer".into()));
            }
            return self.render_connecting(name, cx);
        };
        let row = |detail: String| row(me.name.clone(), detail);
        let added = format!("Added {}", ui::day(&me.created_at));
        let card = match status(me) {
            Status::Trusted => {
                row(format!("Signed in to your account · {added}")).child(ui::status("Trusted", Palette::success(), p))
            }
            Status::Pending if self.gateway_trusts => return self.render_connecting(me.name.clone(), cx),
            Status::Pending => row(added),
            Status::Revoked => row(format!(
                "Revoked {}. To use it again, make a new key.",
                ui::day(me.revoked_at.as_deref().unwrap_or(&me.created_at))
            ))
            .child(if self.busy {
                ui::disabled_button("devices-new-key", "Making a new key…", p).into_any_element()
            } else {
                ui::button("devices-new-key", "Make a new key", p)
                    .debug_selector(|| "devices-new-key".into())
                    .on_click(cx.listener(|this, _, _, cx| this.new_key(cx)))
                    .into_any_element()
            }),
        };
        ui::card_frame(p).child(card)
    }

    /// This computer before Gateway lists it as trusted: it is connecting, or its registration failed.
    fn render_connecting(&self, name: String, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let failed = !self.busy && matches!(self.outcome, Some((Part::ThisDevice, _, true)));
        let detail = if failed {
            "This computer is not connected to your account yet."
        } else {
            "Connecting this computer to your account…"
        };
        let control = if failed {
            ui::button("devices-connect-retry", "Try again", p)
                .on_click(cx.listener(|this, _, _, cx| this.register(crate::computer_name::desktop_label(), cx)))
                .into_any_element()
        } else {
            ui::status("Connecting", p.waiting(), p).into_any_element()
        };
        ui::card_frame(p).child(
            ui::card_row()
                .child(device_tile(&name, p))
                .child(ui::setting_lines(name, detail, p).flex_1())
                .child(control),
        )
    }

    /// The last action's outcome line, when it answers `part`: it shows under that part of the page.
    fn outcome_under(&self, part: Part, p: Palette) -> Option<Div> {
        let (at, text, error) = self.outcome.as_ref()?;
        (*at == part).then(|| outcome_line(text, *error, p))
    }

    fn render_table(&self, devices: &[Device], can_revoke: bool, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let [trusted, pending, revoked] = table_groups(devices);
        let mut card = ui::card_frame(p);
        for (ix, device) in trusted.iter().enumerate() {
            if ix > 0 {
                card = card.child(deep_rule(p));
            }
            card = card.child(self.device_row(device, can_revoke, cx));
        }
        let mut above = !trusted.is_empty();
        for (label, rows) in [("Not set up", &pending), ("Revoked", &revoked)] {
            if rows.is_empty() {
                continue;
            }
            card = card.child(
                div()
                    .px(px(16.))
                    .pt(px(8.))
                    .pb(px(6.))
                    .when(above, |head| head.border_t_1().border_color(p.border))
                    .text_size(px(11.))
                    .text_color(p.faint)
                    .child(format!("{label} · {}", rows.len())),
            );
            for (ix, device) in rows.iter().enumerate() {
                if ix > 0 {
                    card = card.child(deep_rule(p));
                }
                card = card.child(self.device_row(device, can_revoke, cx));
            }
            above = true;
        }
        v_flex()
            .child(
                ui::group_head("All devices", p).child(
                    div()
                        .text_size(px(12.))
                        .text_color(p.faint)
                        .child(format!("{} active", trusted.len())),
                ),
            )
            .child(card)
    }

    /// A device's row after the first press of Revoke: it asks to confirm, with Revoke where Cancel was not.
    fn revoke_confirm_row(&self, device: &Device, mine: bool, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let id = device.id.clone();
        let (title, detail) = if mine {
            (
                "Revoke this device?".to_string(),
                "You cannot revoke other devices from it until you make a new key.",
            )
        } else {
            (
                format!("Revoke {}?", device.name),
                "To use it again, set it up again on that device.",
            )
        };
        ui::card_row()
            .relative()
            .child(motion::fade_in(
                div().absolute().inset_0().bg(danger_tint(p)),
                SharedString::from(format!("devices-revoke-tint-{}", device.id)),
            ))
            .child(device_tile(&device.name, p))
            .child(ui::setting_lines(title, detail, p).flex_1())
            .child(
                ui::primary_button(SharedString::from(format!("devices-revoke-{}", device.id)), "Revoke", p)
                    .bg(p.destructive)
                    .text_color(white())
                    .on_click(cx.listener(move |this, _, _, cx| this.revoke(id.clone(), cx))),
            )
            .child(
                ui::ghost_button("devices-revoke-cancel", "Cancel", p)
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_revoke(cx))),
            )
    }

    /// One device in All devices: its name, a line of detail, its state and Revoke. After the first press of Revoke,
    /// the row asks to confirm, with Revoke where Cancel was not, so a double press lands on Cancel.
    fn device_row(&self, device: &Device, can_revoke: bool, cx: &mut Context<Self>) -> Div {
        let p = palette(cx);
        let mine = self.me().is_some_and(|me| me.id == device.id);
        if self.confirm_revoke.as_deref() == Some(device.id.as_str()) {
            return self.revoke_confirm_row(device, mine, cx);
        }
        let state = status(device);
        let detail = match state {
            Status::Revoked => format!(
                "Revoked {}",
                ui::day(device.revoked_at.as_deref().unwrap_or(&device.created_at))
            ),
            _ => format!("Added {}", ui::day(&device.created_at)),
        };
        let mark = match state {
            Status::Trusted => Some(("Trusted", Palette::success())),
            Status::Revoked => Some(("Revoked", p.steel())),
            Status::Pending => None,
        };
        let id = device.id.clone();
        ui::card_row()
            .when(state == Status::Revoked, |row| row.opacity(0.6))
            .child(device_tile(&device.name, p))
            .child(device_lines(&device.name, mine.then_some("This device"), detail, p))
            .children(mark.map(|(text, dot)| ui::status(text, dot, p)))
            .when(state != Status::Revoked && can_revoke, |row| {
                row.child(
                    ui::ghost_button(SharedString::from(format!("devices-revoke-{}", device.id)), "Revoke", p)
                        .on_click(cx.listener(move |this, _, _, cx| this.revoke(id.clone(), cx))),
                )
            })
    }
}

/// A row's text starts here in a card: the row's 16px padding, the 28px icon tile and the 16px gap.
const ROW_TEXT_INSET: f32 = 60.;

/// The hairline between two rows that start with an icon tile: it starts at their text, as on This computer.
fn deep_rule(palette: Palette) -> Div {
    div().h(px(1.)).ml(px(ROW_TEXT_INSET)).bg(palette.border)
}

/// The red fill behind a row that asks to confirm a revoke.
fn danger_tint(palette: Palette) -> Hsla {
    palette.destructive.opacity(if palette.dark { 0.10 } else { 0.07 })
}

/// A phone's icon for a device whose name says it is one; a laptop's for every other. Gateway lists no device kind.
fn device_icon(name: &str) -> Lucide {
    let name = name.to_lowercase();
    if ["phone", "ipad", "android", "pixel"]
        .iter()
        .any(|word| name.contains(word))
    {
        Lucide::Smartphone
    } else {
        Lucide::Laptop
    }
}

fn device_tile(name: &str, palette: Palette) -> Div {
    ui::icon_tile(device_icon(name), palette)
}

/// A device's name, with a pill after it ("This device"), over one line of detail.
fn device_lines(name: &str, pill: Option<&'static str>, detail: impl IntoElement, palette: Palette) -> Div {
    v_flex()
        .flex_1()
        .min_w(px(0.))
        .gap(px(2.))
        .child(
            h_flex()
                .min_w(px(0.))
                .gap(px(8.))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(13.))
                        .text_color(palette.strong)
                        .child(name.to_string()),
                )
                .when_some(pill, |row, text| row.child(ui::pill(text, palette))),
        )
        .child(
            div()
                .min_w(px(0.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(detail),
        )
}

/// What an action did, under its card: red with an error, the body color otherwise.
fn outcome_line(text: &str, error: bool, palette: Palette) -> Div {
    if error {
        ui::error_line(text.to_string(), palette).mt(px(8.))
    } else {
        ui::footnote(text.to_string(), palette).text_color(palette.foreground)
    }
}

impl Render for DevicesPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let column = v_flex().child(ui::lead("The computers and phones signed in to your account.", p));
        let failure = match (&self.key, &self.devices) {
            (Load::Failed(error), _) | (_, Load::Failed(error)) => Some(error.clone()),
            _ => None,
        };
        if let Some(error) = failure {
            return column
                .child(ui::failed(error, p))
                .child(
                    h_flex()
                        .justify_center()
                        .child(
                            ui::button("devices-retry", "Try again", p).on_click(cx.listener(|this, _, _, cx| {
                                if matches!(this.key, Load::Failed(_)) {
                                    this.retry_key(cx);
                                }
                                this.devices = Load::Loading;
                                this.load(cx);
                                cx.notify();
                            })),
                        ),
                );
        }
        let devices = match (&self.key, &self.devices) {
            (Load::Ready(_), Load::Ready(devices)) => devices.clone(),
            _ => {
                return column.child(ui::group_head("This device", p)).child(ui::skeleton(2, p));
            }
        };
        let trusted_here = self.me().is_some_and(|me| status(me) == Status::Trusted);
        let this_device = v_flex()
            .child(ui::group_head("This device", p))
            .child(self.render_this_device(cx))
            .children(self.outcome_under(Part::ThisDevice, p));
        column
            .child(self.ctx.settings_fields.card_block_field(
                THIS_DEVICE,
                this_device,
                None,
                crate::tokens::GROUP_RADIUS,
                cx,
            ))
            .when(!devices.is_empty(), |column| {
                column
                    .child(self.render_table(&devices, trusted_here, cx))
                    .children(self.outcome_under(Part::AllDevices, p))
            })
    }
}

/// All devices in three groups, each newest first: trusted, registered and never trusted, and revoked.
fn table_groups(devices: &[Device]) -> [Vec<&Device>; 3] {
    let mut rows: Vec<&Device> = devices.iter().collect();
    rows.sort_by_key(|device| std::cmp::Reverse(iso_ms(&device.created_at).unwrap_or(0)));
    let mut groups: [Vec<&Device>; 3] = Default::default();
    for device in rows {
        let group = match status(device) {
            Status::Trusted => 0,
            Status::Pending => 1,
            Status::Revoked => 2,
        };
        groups[group].push(device);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::{Lucide, device_icon, table_groups};

    #[test]
    fn a_phone_by_its_name_gets_a_phone_icon() {
        assert!(matches!(device_icon("iPhone 17"), Lucide::Smartphone));
        assert!(matches!(device_icon("Ana's Pixel 9"), Lucide::Smartphone));
        assert!(matches!(device_icon("Studio iMac"), Lucide::Laptop));
    }

    #[test]
    fn devices_list_trusted_first_then_not_set_up_then_revoked() {
        let row = |id: &str, state: &str, at: &str| {
            serde_json::json!({ "id": id, "name": id, "encryptionKey": "e", "signingKey": "s", "state": state,
                "createdAt": at })
        };
        let devices = super::read_devices(&serde_json::json!({ "devices": [
            row("phone", "trusted", "2026-11-09T10:00:00Z"),
            row("old-mac", "pending", "2026-11-21T10:00:00Z"),
            row("this-mac", "trusted", "2026-11-25T11:50:00Z"),
            row("newer-mac", "pending", "2026-11-23T10:00:00Z"),
            row("lost", "revoked", "2026-11-01T10:00:00Z"),
        ] }));
        let ids = |group: &Vec<&super::Device>| group.iter().map(|device| device.id.clone()).collect::<Vec<_>>();
        let [trusted, pending, revoked] = table_groups(&devices);
        assert_eq!(ids(&trusted), ["this-mac", "phone"], "newest first");
        assert_eq!(ids(&pending), ["newer-mac", "old-mac"]);
        assert_eq!(ids(&revoked), ["lost"]);
    }
}
