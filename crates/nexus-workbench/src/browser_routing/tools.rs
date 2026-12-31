use serde_json::{Value, json};

/// The tools, as `tools/list` gives them. Every page tool names a tab (from `browser_tabs`); without one, the tab on
/// screen.
pub fn tool_definitions() -> Vec<Value> {
    let tab = json!({"type":"string","maxLength":64,"description":"The tab's id from browser_tabs. Default: this session's active agent tab, or its visible tab before first use."});
    let only_tab = json!({"type":"object","properties":{"tab":tab},"additionalProperties":false});
    let purchase = json!({"type":"boolean","description":"true when this action spends money: buy, pay, subscribe, place an order, upgrade a plan or donate. Nexus then asks the person first, in every mode. false when it does not."});
    let amount = json!({"type":"string","maxLength":100,"description":"With purchase: the price the page shows, such as \"$12.00 a month\"."});
    let what = json!({"type":"string","maxLength":200,"description":"With purchase: what is bought, in a few words."});
    vec![
        json!({"name":"browser_open","description":"Open an HTTP or HTTPS website or local server in this session. Nexus asks the person before the agent uses a new site, unless the session's mode allows it. Tabs work while hidden. Reusing the current address preserves its page state.","inputSchema":{"type":"object","properties":{"url":{"type":"string"},"tab":tab},"required":["url"],"additionalProperties":false}}),
        json!({"name":"browser_read","description":"Read the browser page, field labels, and selectors, even while its pane is hidden. Waits for navigation to finish. Use browser_open first for a new website. Do not substitute desktop capture if access is declined.","inputSchema":only_tab,"annotations":{"readOnlyHint":true}}),
        json!({"name":"browser_click","description":"Click an element by a selector returned by browser_read. Set purchase to true when the click spends money, and give amount and what. Set it to false when a control only looks like a purchase.","inputSchema":{"type":"object","properties":{"selector":{"type":"string","maxLength":2000},"purchase":purchase,"amount":amount,"what":what,"tab":tab},"required":["selector"],"additionalProperties":false}}),
        json!({"name":"browser_type","description":"Fill an enabled text field, or choose a select option by its exact value or visible label from browser_read. Focuses the field and dispatches input and change events. Never types a password, card number or ID: such a field is refused and handed to the person, who fills it themselves. Set purchase to true when typing submits a form that spends money.","inputSchema":{"type":"object","properties":{"selector":{"type":"string","maxLength":2000},"text":{"type":"string","maxLength":16000},"purchase":purchase,"amount":amount,"what":what,"tab":tab},"required":["selector","text"],"additionalProperties":false}}),
        json!({"name":"browser_screenshot","description":"Capture only the tab's webpage viewport, including when its pane is hidden. Never capture the desktop or the Nexus window as a substitute. Report a closed-tab or access error to the person. To show the capture in your reply, give a filename: it is saved under .nexus/artifacts/ in the project and the result names the saved path to link.", "inputSchema":{"type":"object","properties":{"filename":{"type":"string","maxLength":120,"description":"A .png file name (letters, digits, '.', '_', '-'), such as login.png, saved as .nexus/artifacts/<filename>."},"tab":tab},"additionalProperties":false}}),
        json!({"name":"browser_console","description":"Read the preview's latest console messages and errors.","inputSchema":only_tab,"annotations":{"readOnlyHint":true}}),
        json!({"name":"browser_back","description":"Go back in this tab's native browser history, preserving saved page state.","inputSchema":only_tab}),
        json!({"name":"browser_forward","description":"Go forward in this tab's native browser history.","inputSchema":only_tab}),
        json!({"name":"browser_reload","description":"Reload this tab from the website. Use this when fresh content is needed.","inputSchema":only_tab}),
        json!({"name":"browser_tabs","description":"List the session browser's tabs: each tab's id, address, and whether it is on screen and the agent may use it. A tab on a site the person did not allow shows only its host name.","inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true}}),
        json!({"name":"browser_new_tab","description":"Open an HTTP or HTTPS address in a new session tab. Keep it in the background when the pane is hidden. Returns the tab's id.","inputSchema":{"type":"object","properties":{"url":{"type":"string"}},"required":["url"],"additionalProperties":false}}),
        super::bypass_definition(),
    ]
}
