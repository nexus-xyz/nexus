use super::{McpServer, VAULT_ACCOUNT, Values, apply, save};
use crate::desktop_settings::TempFile;
use nexus_desktop_core::{secrets::Vault, settings};
use nexus_desktop_mcp::mcp::values;

fn server(name: &str) -> McpServer {
    serde_json::from_value(serde_json::json!({"name":name,"command":"srv","secrets":["KEY"]})).unwrap()
}

fn fixture(id: &str) -> (TempFile, Vault) {
    let file = TempFile::new(id);
    file.update(|settings| {
        settings.mcp_servers = vec![server("Nexus"), server("nexus_browser"), server("Docs")];
        Ok(())
    })
    .unwrap();
    let vault = Vault::Memory(Default::default());
    vault.set(VAULT_ACCOUNT,r#"{"Nexus":{"KEY":"one"},"nexus_browser":{"KEY":"two"},"Docs":{"KEY":"keep"},"docs":{"KEY":"wrong-case"},"new":{"KEY":"stale"}}"#).unwrap();
    (file, vault)
}

#[test]
fn rename_then_remove_preserves_unmodified_values() {
    let (file, vault) = fixture("rename-first");
    let mut rows = settings::load(file.path()).mcp_servers;
    rows[0].name = "new".into();
    file.update(|s| save(s, rows.clone(), &Values::new(), &vault))
        .expect("first rename");
    assert_eq!(settings::load(file.path()).mcp_servers, rows);
    let saved = values(&vault);
    assert_eq!(saved.len(), 2);
    assert_eq!(saved["nexus_browser"]["KEY"], "two");
    assert_eq!(saved["Docs"]["KEY"], "keep");
    rows.remove(1);
    file.update(|s| save(s, rows, &Values::new(), &vault))
        .expect("last removal");
    assert_eq!(values(&vault).len(), 1);
    assert_eq!(values(&vault)["Docs"]["KEY"], "keep");
}

#[test]
fn remove_then_rename_accepts_only_fresh_values() {
    let (file, vault) = fixture("remove-first");
    let mut rows = settings::load(file.path()).mcp_servers;
    rows.remove(0);
    file.update(|s| save(s, rows.clone(), &Values::new(), &vault))
        .expect("first removal");
    rows[0].name = "new".into();
    let given = serde_json::from_str(r#"{"new":{"KEY":"fresh"}}"#).unwrap();
    file.update(|s| save(s, rows, &given, &vault)).expect("last rename");
    assert_eq!(values(&vault)["new"]["KEY"], "fresh");
    assert!(!values(&vault).contains_key("nexus_browser"));
}

#[test]
fn recovery_rejects_substitution_and_invalid_edits_before_vault_changes() {
    let (file, vault) = fixture("invalid-recovery");
    let original = settings::load(file.path()).mcp_servers;
    let before = values(&vault);
    let mut modified = server("Nexus");
    modified.enabled = false;
    for rows in [
        original.clone(),
        vec![modified],
        vec![server("nexus_app")],
        vec![server("bad name")],
        vec![server("Nexus"), server("Docs"), server("docs")],
    ] {
        assert!(file.update(|s| save(s, rows.clone(), &Values::new(), &vault)).is_err());
        assert!(file.update(|s| apply(s, rows)).is_err());
    }
    let given = serde_json::from_str(r#"{"Nexus":{"KEY":"changed"}}"#).unwrap();
    assert!(file.update(|s| save(s, vec![server("Nexus")], &given, &vault)).is_err());
    assert_eq!(values(&vault), before);
    assert_eq!(settings::load(file.path()).mcp_servers, original);
}

#[test]
fn last_rename_cannot_revive_a_stale_target() {
    let (file, vault) = fixture("stale-target");
    file.update(|s| save(s, vec![server("new"), server("Docs")], &Values::new(), &vault))
        .unwrap();
    assert!(!values(&vault).contains_key("new"));
}
