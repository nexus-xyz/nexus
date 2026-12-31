//! Runs every case in `packages/kit/fixtures/theme-rules`: the cases any implementation of these rules must agree on.

use std::fs;
use std::path::Path;

use nexus_theme_rules::{Refusal, Theme, account, account_theme, background, layout, theme, tokens};
use serde_json::{Map, Value};

fn modes(theme: &Theme) -> Vec<&'static str> {
    let mut modes = Vec::new();
    if theme.light.is_some() {
        modes.push("light");
    }
    if theme.dark.is_some() {
        modes.push("dark");
    }
    modes
}

/// A theme's fields a case may check: its modes, whether it has a layout, each mode as stored, the layout as stored,
/// whether it has a background and the background as stored.
fn theme_fields(theme: &Theme, out: &mut Map<String, Value>) {
    out.insert("modes".into(), modes(theme).into());
    out.insert("layout".into(), theme.layout.is_some().into());
    out.insert(
        "light".into(),
        theme.light.as_ref().map_or(Value::Null, theme::mode_json),
    );
    out.insert("dark".into(), theme.dark.as_ref().map_or(Value::Null, theme::mode_json));
    out.insert(
        "layoutJson".into(),
        theme.layout.as_ref().map_or(Value::Null, layout::to_json),
    );
    out.insert("background".into(), theme.background.is_some().into());
    out.insert(
        "backgroundJson".into(),
        theme.background.as_ref().map_or(Value::Null, background::to_json),
    );
}

/// What a case's input gives, in the fixture's terms, or every refusal.
fn outcome(suite: &str, input: &Value) -> Result<Value, Vec<Refusal>> {
    let mut out = Map::new();
    match suite {
        "account_theme" => {
            let checked = account_theme::check(input)?;
            theme_fields(&checked.theme, &mut out);
            out.insert("name".into(), checked.name.into());
        }
        "catalog_manifest" => {
            let theme = theme::parse(input, &tokens::CATALOG).map_err(|refusal| vec![refusal])?;
            theme_fields(&theme, &mut out);
        }
        "layout" => {
            let layout = layout::parse(input).map_err(|refusal| vec![refusal])?;
            out.insert(
                "focus".into(),
                layout
                    .focus
                    .as_ref()
                    .map_or(Value::Null, |focus| focus.tool.clone().into()),
            );
            out.insert("tools".into(), layout.tools.clone().map_or(Value::Null, Value::from));
            out.insert("json".into(), layout::to_json(&layout));
        }
        "catalog_stored" => {
            let stored = theme::stored_json(input, &tokens::CATALOG).map_err(|refusal| vec![refusal])?;
            out.insert("stored".into(), stored);
        }
        "account_write" => {
            let record = account::check_write(input)?;
            out.insert("imported".into(), record.imported.len().into());
        }
        "account" => {
            let record = account::check(input)?;
            out.insert("imported".into(), record.imported.len().into());
            match record.resolve().map_err(|refusal| vec![refusal])? {
                None => {
                    out.insert("worn".into(), Value::Null);
                }
                Some(worn) => {
                    out.insert("worn".into(), worn.id.into());
                    theme_fields(&worn.theme, &mut out);
                }
            }
        }
        "content_hash" => {
            out.insert(
                "hash".into(),
                nexus_theme_rules::page_notice::content_hash(input).into(),
            );
        }
        other => panic!("unknown suite {other}"),
    }
    Ok(Value::Object(out))
}

/// Every `*.json` in `dir`, sorted.
fn json_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .expect("fixtures")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    files
}

/// Where `got` differs from what the case expects, or `None` when the case holds.
fn mismatch(expect: &Value, got: Result<Value, Vec<Refusal>>) -> Option<String> {
    if expect["ok"] == true {
        let got = match got {
            Ok(got) => got,
            Err(refusals) => return Some(format!("refused ({refusals:?})")),
        };
        // Each field the case names must match; fields it leaves out are not checked.
        return expect
            .as_object()
            .expect("an object")
            .iter()
            .filter(|(field, _)| *field != "ok")
            .find(|(field, want)| got[field.as_str()] != **want)
            .map(|(field, want)| format!("{field}: got {}, want {want}", got[field.as_str()]));
    }
    let code = expect["code"].as_str().expect("a code");
    let refusals = match got {
        Ok(value) => return Some(format!("accepted ({value}), expected {code}")),
        Err(refusals) => refusals,
    };
    if refusals[0].code != code {
        return Some(format!("{refusals:?}, expected {code}"));
    }
    // `at`: where the first refusal applies, as the server names it (a contrast ratio included).
    if let Some(at) = expect.get("at").and_then(Value::as_str)
        && refusals[0].at != at
    {
        return Some(format!("at {:?}, expected {at:?}", refusals[0].at));
    }
    // `codes`: every refusal, in any order.
    if let Some(codes) = expect.get("codes").and_then(Value::as_array) {
        let mut want: Vec<&str> = codes.iter().filter_map(Value::as_str).collect();
        let mut got: Vec<&str> = refusals.iter().map(|refusal| refusal.code).collect();
        want.sort_unstable();
        got.sort_unstable();
        if got != want {
            return Some(format!("every refusal: {got:?}, expected {want:?}"));
        }
    }
    None
}

/// The shared cases, in the kit (`packages/kit/fixtures/theme-rules`): the TypeScript rules run the same files.
fn fixture_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/kit/fixtures/theme-rules")
}

#[test]
fn every_fixture_case_holds() {
    let dir = fixture_dir();
    let mut cases = 0;
    // `server/`: the server's write and storage forms. `attacks/`: hostile input, every case refused.
    let files: Vec<_> = json_files(&dir)
        .into_iter()
        .chain(json_files(&dir.join("server")))
        .chain(json_files(&dir.join("attacks")))
        .collect();
    for path in &files {
        let file: Value = serde_json::from_str(&fs::read_to_string(path).expect("readable")).expect("JSON");
        let suite = file["suite"].as_str().expect("a suite");
        for case in file["cases"].as_array().expect("cases") {
            cases += 1;
            let name = case["name"].as_str().expect("a name");
            let wrong = mismatch(&case["expect"], outcome(suite, &case["input"]));
            // `pending`: a case the rules do not meet yet. It must still fail, so the flag goes once they meet it.
            match (case.get("pending").and_then(Value::as_str), wrong) {
                (None, Some(wrong)) => panic!("{suite}: {name}: {wrong}"),
                (Some(_), None) => panic!("{suite}: {name}: holds now; remove its `pending`"),
                _ => {}
            }
        }
    }
    assert!(cases >= 60, "only {cases} cases ran");
}

#[test]
fn the_built_ins_check_out_and_carry_one_mode() {
    for id in nexus_theme_rules::builtin::IDS {
        let theme = nexus_theme_rules::builtin::find(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(modes(&theme).len(), 1, "{id}");
    }
}
