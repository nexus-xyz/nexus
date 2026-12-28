# Words on the screen

Rule: **use the common name for a thing.** The word a person already knows from GitHub, Slack, Linear, Stripe, Claude or VS Code. No riddles, no little sentences as titles ("Who pays", "Its job", "Woke by"), no words of our own for things that have a name.

- A title, tab, menu item or column is a **noun** ("Billing", "Triggers"). A button is a **verb and its object** ("Change billing", "Connect GitHub"). A switch names what is on ("Require an expiry for public links").
- Would a new person guess what is behind it without opening it? If not, it is the wrong word.
- One thing has one name everywhere: page, search, palette, message, help text.
- Short and plain still holds. Common beats short.
- A question to the person says exactly what will happen. Never trade that for a shorter word. Approval cards: the action and its consequence stay word for word unless the new words are clearer.
- Old words stay findable: add them to the `words` of a setting, so search still finds them.

| Not | But |
| --- | --- |
| Who pays (title) | Billing |
| Who pays (a fact in a list) | Billed to |
| Change who pays | Change billing |
| How you pay | Payment method |
| Needs you | Needs input |
| Its job, Job (bot) | Instructions |
| Woke by | Triggered by |
| When it runs | Triggers |
| How it repeats | Repeat |
| Look (bot) | Icon |
| Works in (bot) | Project |
| Runs on (bot) | Model |
| Who can see it | Visibility |
| Bring your setup | Import settings |
| Bring your subscriptions | Connect your subscriptions |
| Where do you want to start? | Choose a project |
| Sign in or sign up | Continue with Google, Continue with email |
| Sign in with a key | Sign in with an API key |
| What agents can use | Tools |
| Where work runs | Environments |
| Rules (group in organization settings) | Policies |
| Shared work | Resources |
| Remove a worktree when | Worktree cleanup |
| Code sources go with a shared session | Include source references in shared sessions |
| Readers outside may continue a session | Allow external viewers to continue sessions |
| Every public link must have an expiry | Require an expiry for public links |
| Longest hold | Maximum time |
| Pay after the fact | Pay as you go |
| Rules (tab for models) | Model policy |
| Cloud machine rules | Cloud machine policy |
| Who can use each connector | Access |
| Changes by Nexus | Write access, Write permissions |
| What agents can do (of a connector) | Actions |
| Agents on personal plans | Allow personal plans |
| Sharing outside the organization | External sharing |
| Who can open what you share | External access |
| Auto (what an agent may do) | Auto-approve. "Auto" alone is the model that Nexus picks |
| Manual, Ask for approval | Ask first: "Asks before edits and commands" |
| Accept edits, Auto-accept edits | Edit files: "Edits freely, asks before commands" |
| Plan (what an agent may do) | Plan only: "Plans first, changes nothing" |
| Bypass permissions, Full access | Do everything: "Never asks. No safety checks." |
| 62% used (of a plan's limit) | 38% left. A plan's limit always says what is left, and so does its bar |
| General (sessions in no project) | No project |
| Keep sessions with no project for | Session retention |
| What reviewers may post | Automated reviews |
| Gateway, Gateways | Nexus server |
| What keeps a machine awake | Keep awake for |
| Your computer for cloud sessions | Local subsessions |
| Where it went (usage) | Spend breakdown |
| Top movers | Biggest changes |
| Ask it to, Cron line | Instructions, Cron expression |
| Readers can | Permission |
| Settled, Settle the session | Done, Mark session as done |
| Bring back, Put back | Restore |
| Held, Hold back, Release (queue) | Paused, Pause, Resume |
| Refuse (a request) | Reject |
| Wake up now (a snoozed session) | Unsnooze |
| Load it again, Read again | Reload |
| See-through | Amount |
| Stashed drafts | Saved drafts |
| Only when started (a schedule) | Manually |
| Make again | Regenerate |
| The usual one | The default |
| Take back (a message) | Cancel message |

## Sentences

- One idea in a sentence, and it reads once. Say who or what: no "it" or "they" with nothing clear behind it.
- Talk to the person: what happens, then what they can do. Not how the machine does it, and no clever contrast. Not "The conversation says that you answered, not what" but "Only the agent sees this. It isn't shown in the conversation."
- Our inside words stay inside: no Gateway, core, engine, host, worker, payer, route, runtime. Say "Nexus", "the Nexus server", "this computer", "the background service". Worktree, branch, pull request and MCP server are what people call them, and stay.
- An error says what happened, then what to do: "Couldn't load the list. Try again." Never a code alone, and never the person's fault. A title given to `failed()` starts with "Couldn't".
- "Loading…", not "Reading…". "No longer available", not "not here any more". "Image", not "picture". "Continue", not "go on". "Deleted", not "goes away".
- "Couldn't", "can't", "doesn't", with a straight apostrophe ('). Quotes around a name are curly (“Name”).
- Do not repeat the title in the text under it.
- A text is a promise. Before you make one shorter, look in the code at what really happens, most of all for deleting, cost, privacy and approvals.
- What Nexus says aloud never holds a word that can also be the answer ("approve", "deny"): it would hear itself.

The table is a start, not the whole list. Add a line when you meet one more.
