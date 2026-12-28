use super::*;

#[test]
fn open_sends_additional_directories_only_when_supplied() {
    for resume in [false, true] {
        for folder in [None, Some("/nexus/instructions")] {
            let start = Start { resume, ..start() };
            let driver = Box::new(Driver::new(&start, Profile::generic("Example ACP".into())));
            let mut driver = if resume {
                crate::title::hide(driver)
            } else {
                crate::title::wrap(driver, "fixture")
            };
            if let Some(path) = folder {
                driver.additional_directories(vec![PathBuf::from(path)]);
            }
            let id = sent(&driver.open())[0]["id"].clone();
            let out = sent(&driver.read(&json!({
                "jsonrpc":"2.0", "id":id, "result":{"protocolVersion":1,"agentCapabilities":{"loadSession":true}}
            }).to_string()));
            let mut params = json!({"cwd":start.cwd,"mcpServers":[]});
            if let Some(path) = folder {
                params["additionalDirectories"] = json!([path]);
            }
            let method = if resume {
                params["sessionId"] = json!(start.native_id);
                "session/load"
            } else {
                "session/new"
            };
            assert_eq!(out, [json!({"jsonrpc":"2.0","id":2,"method":method,"params":params})]);
        }
    }
}
