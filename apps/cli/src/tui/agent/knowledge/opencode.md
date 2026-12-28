# OpenCode

Use this topic for OpenCode billing, sessions, and tools.
For the command's own usage and flags, ask for `nexus opencode`.

On a cloud machine, OpenCode runs on Team API.
Gateway pays its calls with one of the organization's own provider keys, never with Nexus credits.
Pick OpenCode, or an open-weight model, for a Cloud session in Nexus Desktop or on the website.
In Nexus Desktop, the model menu also lists the organization's open-weight models as OpenCode rows on this computer.
Pick one before the first message. The session runs on the organization's budget.
Nexus configures OpenCode's provider. You configure nothing.
OpenCode never runs on a personal plan.
On macOS and Linux, Nexus Desktop can also start OpenCode locally with the provider configured in OpenCode.
In a terminal, `nexus opencode` starts it the same way. Arguments go to `opencode` unchanged.

```sh
nexus opencode -- --session ses_abc    # continue a session by its id
```

Its TUI connects to a server that `nexus opencode` starts for the run, never to OpenCode's background service.
The phone reads the run, and with Phone control on, it sends messages, stops turns and answers requests.
Signed-in sessions on this computer or a remote server linked to Desktop can use Nexus tools and the Browser tab.
Nexus tools include shared memory locally.
In Desktop, turn on **Let agents start subsessions** in Settings under Subsessions.
The `nexus_app` server requires an OpenCode version with ACP HTTP support.
Saved-provider sessions start without `nexus_app`.
When shared terminal tools are available, OpenCode stages commands or opens shells through the Terminal tab.
Ask first and Accept edits ask in the Terminal tab before running commands or opening shells.
Ask first and Accept edits ask before Settings tools, unless your OpenCode config allows them.
They ask before Nexus, browser, and subsession tools, including reads, by default.
Plan only blocks those tools by default. Full access allows them.
On macOS and Linux, use Settings > Agents > OpenCode to allow read-only Nexus and `nexus_app` tools without asking.
The option also allows subsession waits, subscriptions, and reports.
Browser tools follow the mode.
Send a message between turns to apply the change to a running OpenCode session.
Nexus's OpenCode rules ask before edits in Plan only. With shared terminal tools on, Plan only runs no commands.
In Auto and Full access, commands run directly in the Terminal tab.
Your own or a trusted project's config can allow `nexus_app` tools with a later wildcard or more specific rule.
OpenCode can switch live between Ask first and Plan only.
Restart the session to switch from Accept edits, Auto or Full access to Plan only.
OpenCode sessions on cloud machines have no Nexus tools.

Auto is OpenCode's default mode. OpenCode has no reviewer of its own, so Auto is a fixed rule set.
Auto runs edits, commands, web fetches and read-only Nexus tools without asking.
Auto asks before work outside the project folder and before other MCP tools.
Pass `permission_mode auto`, `default`, `acceptEdits` or `plan`, or `bypassPermissions` for Full access.
