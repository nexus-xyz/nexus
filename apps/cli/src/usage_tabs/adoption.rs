//! `nexus analytics adoption`: Usage › Adoption (`engineer-adoption.tsx`). Active engineers per day, by product, and
//! how many of them reached a coding agent through Nexus Gateway or on their own subscription.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{NOT_MEASURED, Read, count, head, key_text, read_first, span_path};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n_opt, s};
use crate::style::{Column, Style, col, list, locale, right, rows_of};

const ROUTE: &str = "/v1/analytics/agents";

/// The products in the order the tab shows them; one Gateway names beyond these follows, alphabetically.
const PRODUCT_ORDER: [&str; 3] = ["core", "agents", "chat"];

pub fn command(cmd: &Cmd) -> Result<i32> {
    let path = span_path(cmd, ROUTE, &[])?;
    let adoption = read_first(cmd, &path)?;
    if cmd.json {
        return Ok(cmd.print(&json!({ "adoption": adoption.json() })));
    }
    cmd.lines(adoption_lines(cmd, &adoption));
    Ok(0)
}

fn adoption_lines(cmd: &Cmd, adoption: &Read) -> Vec<String> {
    let style = cmd.style;
    let mut lines = vec![head(style, "Adoption", adoption.value(), cmd), String::new()];
    let Some(body) = adoption.value() else {
        lines.push(unsupported(style));
        return lines;
    };
    if s(body, "scope") == Some("member") {
        lines.push(style.dim("You see your own adoption."));
        lines.push(String::new());
    }
    let days = a(body, "days");
    // A Gateway older than the active-engineers count answers the days without `engineers`.
    if !days.is_empty() && days.iter().all(|day| n_opt(day, "engineers").is_none()) {
        lines.push(unsupported(style));
        return lines;
    }
    let active = days
        .iter()
        .filter(|day| n_opt(day, "engineers").is_some_and(|engineers| engineers > 0.0))
        .count();
    if active == 0 {
        lines.push(style.dim("No active engineers in this range."));
        return lines;
    }
    let products = products_of(days);
    let mut columns: Vec<Column> = vec![col("Day"), right("Active engineers")];
    columns.extend(products.iter().map(|product| right(product)));
    columns.push(right("Through Gateway"));
    columns.push(right("Own subscription"));
    let rows = days.iter().rev().map(|day| day_row(style, day, &products)).collect();
    lines.extend(list(style, &columns, rows_of(rows), None));
    lines.push(String::new());
    lines.push(style.dim(&format!("{active} of {} days with an active engineer", days.len())));
    lines
}

fn unsupported(style: &Style) -> String {
    style.dim(&format!(
        "{NOT_MEASURED}: this Gateway does not count active engineers yet."
    ))
}

/// Every product slug the range names, in the tab's order.
fn products_of(days: &[Value]) -> Vec<String> {
    let slugs: BTreeSet<&str> = days
        .iter()
        .flat_map(|day| a(day, "products"))
        .filter_map(|product| s(product, "product"))
        .collect();
    let mut slugs: Vec<String> = slugs.into_iter().map(String::from).collect();
    slugs.sort_by_key(|slug| {
        PRODUCT_ORDER
            .iter()
            .position(|product| *product == slug.as_str())
            .unwrap_or(PRODUCT_ORDER.len())
    });
    slugs
}

/// One day: its active engineers, the count in each product (a dash for a product with no one that day), and the
/// people on each route.
fn day_row(style: &Style, day: &Value, products: &[String]) -> Vec<String> {
    let mut cells = vec![key_text(day, "day"), count(style, day, "engineers")];
    for slug in products {
        let figures = a(day, "products")
            .iter()
            .find(|product| s(product, "product") == Some(slug.as_str()));
        cells.push(match figures.and_then(|product| n_opt(product, "engineers")) {
            Some(engineers) => locale(engineers),
            None => style.dim("–"),
        });
    }
    cells.push(locale(a(day, "people").len() as f64));
    cells.push(locale(a(day, "subscription").len() as f64));
    cells
}
