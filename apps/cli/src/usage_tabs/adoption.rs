//! `nexus analytics adoption`: Usage › Adoption (`engineer-adoption.tsx`). Active engineers per day, by product, and
//! how many of them reached a coding agent through Nexus Gateway or on their own subscription.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{Read, count, head, key_text, read_first, span_path, table};
use crate::cli::Cmd;
use crate::error::Result;
use crate::json::{a, n_opt, s};
use crate::style::{Column, col, locale, right};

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
        lines.extend(adoption.missing_text(style, ROUTE));
        return lines;
    };
    if s(body, "scope") == Some("member") {
        lines.push(style.dim("You see your own adoption."));
        lines.push(String::new());
    }
    let days = a(body, "days");
    // A Gateway older than the active-engineers count answers the days without `engineers`: the column stays out.
    let counted = days.iter().any(|day| n_opt(day, "engineers").is_some());
    let active = days
        .iter()
        .filter(|day| n_opt(day, "engineers").is_some_and(|engineers| engineers > 0.0))
        .count();
    if days.is_empty() || (counted && active == 0) {
        lines.push(style.dim("No active engineers in this range."));
        return lines;
    }
    let products = products_of(days);
    let mut columns: Vec<Column> = vec![col("Day"), right("Active engineers")];
    columns.extend(products.iter().map(|product| right(product)));
    columns.push(right("Through Gateway"));
    columns.push(right("Own subscription"));
    let rows = days.iter().rev().map(|day| day_row(day, &products)).collect();
    lines.extend(table(style, &columns, rows));
    if counted {
        // Out of the days Gateway counted engineers on, not every day of the range.
        let measured = days.iter().filter(|day| n_opt(day, "engineers").is_some()).count();
        lines.push(String::new());
        lines.push(style.dim(&format!("{active} of {measured} days with an active engineer")));
    }
    lines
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
fn day_row(day: &Value, products: &[String]) -> (String, Vec<Option<String>>) {
    let mut cells = vec![count(day, "engineers")];
    for slug in products {
        let figures = a(day, "products")
            .iter()
            .find(|product| s(product, "product") == Some(slug.as_str()));
        cells.push(figures.and_then(|product| count(product, "engineers")));
    }
    cells.push(route_count(day, "people"));
    cells.push(route_count(day, "subscription"));
    (key_text(day, "day"), cells)
}

/// The people Gateway listed on a route that day; `None` (a gap, not 0) when the day carries no list for it.
fn route_count(day: &Value, route: &str) -> Option<String> {
    day.get(route)
        .and_then(Value::as_array)
        .map(|people| locale(people.len() as f64))
}
