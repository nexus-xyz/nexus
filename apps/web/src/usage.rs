//! The organization's Usage in the browser: this month's totals, in Desktop's summary card. It only reads.

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, Task, div, px};
use nexus_client_core::usage::Month;
use nexus_desktop_settings::frame;
use nexus_desktop_ui::format::{count, usd_decimal};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::usage_summary::{Metric, summary};

use crate::app::{NexusWeb, button};
use crate::gateway::{ReadUsage, Unread};

/// The page's address below the organization.
const PAGE: &str = "usage";
/// As wide as Desktop's Usage page.
const COLUMN: f32 = 920.;
const MISSING: &str = "–";
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Usage {
    Loading,
    Ready(Totals),
    Denied,
    Failed,
}

impl Usage {
    /// Why there are no totals.
    pub fn trouble(&self) -> Option<&'static str> {
        match self {
            Usage::Loading | Usage::Ready(_) => None,
            Usage::Denied => Some("You don't have permission to see this organization's usage."),
            Usage::Failed => Some("Could not load usage."),
        }
    }
}

/// A month's totals as the page writes them. An amount the server does not give shows as missing, never as zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    pub month: String,
    pub spent: String,
    pub metrics: Vec<Metric>,
}

impl From<Month> for Totals {
    fn from(month: Month) -> Totals {
        let stopped = month.overspend_prevented.unwrap_or_default();
        Totals {
            month: month_name(&month.from),
            spent: money(month.totals.spent_usd_decimal),
            metrics: vec![
                Metric {
                    label: "Calls".into(),
                    value: month.totals.calls.map_or_else(|| MISSING.into(), count),
                    note: String::new(),
                },
                Metric {
                    label: "Stopped by limits".into(),
                    value: money(stopped.amount_usd_decimal),
                    note: match stopped.calls {
                        None => String::new(),
                        Some(1) => "1 call".into(),
                        Some(calls) => format!("{} calls", count(calls)),
                    },
                },
            ],
        }
    }
}

fn money(decimal: Option<String>) -> String {
    decimal.map_or_else(|| MISSING.into(), |decimal| usd_decimal(&decimal))
}

/// `2030-01-01` as `January 2030 UTC`.
fn month_name(from: &str) -> String {
    let mut parts = from.split('-');
    let year = parts.next().unwrap_or_default();
    let month = parts.next().and_then(|month| month.parse::<usize>().ok());
    month
        .and_then(|month| MONTHS.get(month.checked_sub(1)?))
        .map_or_else(|| from.to_string(), |name| format!("{name} {year} UTC"))
}

/// What the window holds for Usage.
#[derive(Default)]
pub struct UsageOpen {
    pub(crate) shown: Option<Usage>,
    /// None where there is no Gateway to ask: the preview.
    pub(crate) read: Option<ReadUsage>,
    /// Dropped when the page closes, so a late answer has nowhere to go.
    _reading: Option<Task<()>>,
}

impl UsageOpen {
    pub(crate) fn close(&mut self) {
        self.shown = None;
        self._reading = None;
    }
}

impl NexusWeb {
    /// Reads the month when `page` is Usage. The caller has closed the page before.
    pub(crate) fn want_usage(&mut self, page: &str, cx: &mut Context<Self>) {
        if self.preview || page.trim_end_matches('/') != PAGE {
            return;
        }
        let (Some(read), Some(org)) = (self.usage.read.clone(), self.org.clone()) else {
            return;
        };
        self.usage.shown = Some(Usage::Loading);
        self.usage._reading = Some(cx.spawn(async move |this, cx| {
            let shown = match read(org).await {
                Ok(month) => Usage::Ready(month.into()),
                Err(Unread::Denied) => Usage::Denied,
                Err(Unread::Failed) => Usage::Failed,
            };
            this.update(cx, |this, cx| {
                this.usage.shown = Some(shown);
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn render_usage(
        &self,
        usage: &Usage,
        narrow: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = match usage {
            Usage::Loading => div()
                .debug_selector(|| "usage-loading".into())
                .text_color(palette.muted)
                .child("Loading usage"),
            Usage::Ready(totals) => {
                let spent = v_flex()
                    .gap(px(4.))
                    .child(div().text_size(px(12.)).text_color(palette.muted).child("Spent"))
                    .child(
                        div()
                            .debug_selector(|| "usage-spent".into())
                            .text_size(px(32.))
                            .line_height(px(40.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.strong)
                            .child(totals.spent.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(palette.muted)
                            .child(totals.month.clone()),
                    );
                summary(spent, totals.metrics.clone(), palette)
            }
            Usage::Denied | Usage::Failed => v_flex()
                .debug_selector(|| "usage-trouble".into())
                .items_start()
                .gap(px(12.))
                .children(usage.trouble())
                .when(*usage == Usage::Failed, |body| {
                    body.child(
                        button("usage-again", "Try again", false, palette)
                            .debug_selector(|| "usage-again".into())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.usage.close();
                                this.want_usage(PAGE, cx);
                                cx.notify();
                            })),
                    )
                }),
        };
        div()
            .id("usage-page")
            .debug_selector(|| "usage-page".into())
            .size_full()
            .overflow_y_scroll()
            .px(frame::settings_gutter(narrow))
            .pt(px(frame::SETTINGS_TOP))
            .pb(px(64.))
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(COLUMN))
                    .mx_auto()
                    .gap(px(20.))
                    .child(frame::page_title("Usage", palette))
                    .child(body),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use nexus_client_core::usage::{self, OverspendPrevented};

    fn month(totals: usage::Totals, overspend_prevented: Option<OverspendPrevented>) -> Month {
        Month {
            from: "2030-01-01".into(),
            to: "2030-01-02".into(),
            totals,
            overspend_prevented,
        }
    }

    #[test]
    fn totals_keep_fractions_of_a_cent() {
        let totals = Totals::from(month(
            usage::Totals {
                spent_usd_decimal: Some("0.002814".into()),
                calls: Some(11),
            },
            Some(OverspendPrevented {
                calls: Some(1),
                amount_usd_decimal: Some("0.000000".into()),
            }),
        ));
        assert_eq!(totals.month, "January 2030 UTC");
        assert_eq!(totals.spent, "$0.002814");
        assert_eq!(totals.metrics[0].value, "11");
        assert_eq!(totals.metrics[1].value, "$0.00");
        assert_eq!(totals.metrics[1].note, "1 call");
    }

    #[test]
    fn missing_amounts_are_not_zero() {
        let totals = Totals::from(month(usage::Totals::default(), None));
        assert_eq!(totals.spent, MISSING);
        assert!(totals.metrics.iter().all(|metric| metric.value == MISSING));
    }
}
