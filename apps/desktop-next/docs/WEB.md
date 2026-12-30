# The app on a website

The page of this app also runs in a browser, as the signed-in part of the Nexus website (`/app/<organization>/…`). It is the same page as the desktop's, built for a browser. There are no local files and no local sessions there, so a session starts in the cloud.

This file says what the page expects from the website around it. `dev/site/server.ts` is such a website, small and made up, and `npm run site:check` proves the page on it.

1. A person opens `/app/acme/sessions/cs_1`. The website checks the cookie and that they are in `acme`. If not, its own sign-in or "no access" page shows.
2. The website answers a document with the boot data (below) and one script, `boot.js`. No token is in it.
3. The app draws the view that the address names. Each call goes to the website's own origin with the cookie. The website's server adds the token and passes the call to Gateway.
4. An address that is not in the list `owns` is a full page load of the website's own page.

## The document

`src/shared/siteBoot.ts` is the contract.

| Field | What |
| --- | --- |
| `v` | 1 |
| `org`, `base` | `acme`, and what stands before it: `''` or `/app` |
| `person` | Whose page it is: a name that stays the same for one person and says nothing about them. Never an address or a Gateway id |
| `gateway` | The website's relay of the REST calls |
| `core` | The website's relay of the live connection |
| `board` | The relay of Channels. Left out where there are none |
| `agent` | What stands before `/agent/…`, the calls of Nexus. Left out where there is no agent service, and then the app shows no Nexus |
| `signIn`, `signOut` | The website's pages for both |
| `owns` | The pages the app draws |
| `fresh` | The person made their account in the last seven days. Left out for everybody else, and then the app asks nothing about a first run |
| `links` | Pages that stay on the website and that this person can open now. The website leaves out what is switched off, so no link is dead |

The app refuses boot data that names another site: the person's cookie goes with each call.

A token never reaches the page, so the website has two relays. The one for REST calls reads the cookie, sends the call on with the token for that organization, drops the cookie and answers `no-store`. The one for the live connection adds the token to the client's first message and moves every other message as it is. It closes with 1008 when the sign-in no longer counts, and the page then asks who it is. Both check whose page is asking, and take only the methods and paths that the page needs.

## Nexus in the browser

A conversation with Nexus is a session of a core server that `src/shared/nexus-agent` makes out of the agent service's calls. On the desktop that module runs in the host process. In a browser it runs in the page itself (`services/platform/nexusPage.ts`), and each of its calls goes through the website's relay.

- The service finishes an answer that nobody hears, and keeps it. So nothing is lost when a tab goes.
- An approval waits at the service, which takes one answer to it: a second tab hears "already answered".
- A question is written down in the browser's storage before it leaves (`src/shared/nexus-agent/book.ts`), with its key and the messages that wait behind it. After a reload, a sleep or a connection that broke off, and in every other tab, the page finds it there and looks at the conversation until the answer is in it. It never sends it again by itself. A sign-out deletes the entry.
- The relay takes an exact list of methods and paths (`dev/site/agentPaths.ts`). The person's computer keeps the logins of the vault (`has.allowLogins`), so the page has no button for them.

A newer agent service lists the questions that it keeps without an answer:

| The service says | The page |
| --- | --- |
| `running` | Waits, for as long as it runs |
| `unanswered` | Says at once that the answer was lost. The person may send it again, with the same key |
| Not in its lists, 15 seconds after it left | Says that it is not known whether it arrived. The same key goes with it when the person sends it again |
| 409 to a key that it has | Reads the turn from the conversation |
| No `unanswered` in the answer, or 503 | It cannot say, which is no "did not arrive": after 130 seconds the page says that it is not known, and the person decides |

## Whose tab it is

A cookie belongs to the browser, not to a tab. When another person signs in, an old tab still shows the first person's work. So the page says whose it is, and the website decides:

1. The page knows its person from the document (`person`). Each REST call names them in `x-nexus-person`, and the first message of the live connection carries `person` and `org`.
2. The relay compares that with the cookie. Someone else, or no name at all: it refuses before anything reaches Gateway. REST answers 403 with the code `another_person`, the live connection closes with 4003. The relay takes both fields out before it passes the message on.
3. The page then clears the screen and its memory and loads again, as the person who is signed in now. If that happens twice within 5 seconds, it stops with "Reload".

The refusal is the guard. A message between tabs (`BroadcastChannel`, `nexus.person`) only makes it faster: old tabs start over at once. A page that Back brings from the browser's memory loads again too.

## Headers

The page uses scripts and styles from the site itself, inline styles, `blob:` for downloads and workers, and `https:` for avatars and for the frames of shared pages. It needs no `'wasm-unsafe-eval'` for the app itself. `npm run site:check` fails when the website's policy refuses anything.

## The build

`npm run build:site` writes `out/site`: `boot.js` and `forget.js`, which always have these names, and `assets/` with a hash in each name. Any static host can serve it.

**No code of the installed app.** A feature with an `index.web.ts` gives the website that file in place of its folder. The dev page's samples and Electron's side of the platform are out too. `dev/site/withoutDesktop.ts` does this, and stops the build when something gets in by another way. `npm run check` makes this build. The page calls itself `nexus-web`.

## A new build

For a release, follow [Release the web app](WEB-RELEASE.md).
The next build keeps the hashed files from the current dev and production builds.
A tab can still outlive those files, or open before a rollback. When a part of the app is gone, the page loads again by itself, at most once a minute and never without a network. Unsent words are kept. Safari remembers a file that failed for as long as the tab lives, also over a reload, so the failed files are asked for afresh first (`services/newBuild.ts`).

## Addresses

The website gives each organization its own base, empty or `/app`. Switch through `/app/<organization>` so a reserved name or an id still opens the workspace.

`src/shared/siteAddress.ts` has them all, with tests. Back, Forward and reload work as on any page.

| Address below the organization | View |
| --- | --- |
| `/` | New session |
| `/sessions/<id>`, `/sessions/<id>#m-<message>` | A session, at that message |
| `/sessions/<id>/pull/<number>` | Its pull request |
| `/projects/<id>` | A project's page |
| `/notifications?tab=<filter>` | Inbox |
| `/library` | Artifacts |
| `/board`, `/board/<channel>?thread=<id>&message=<id>` | Channels, at that message |
| `/nexus`, `/nexus?routine=<id>` | The page of Nexus, and one of its schedules |
| `/agent`, `/agent?c=<id>`, `/agent?view=<part>` | The page of Nexus, that conversation, and that part of its settings. Only read, never written |
| `/settings/<page>`, `/overview`, `/usage/<tab>`, `/skills`, `/bots`, `/models` | Settings. `SETTINGS` in the same file has the pages that are at another address than their name |
| `/bots/<id>` | A bot's page |
| `/meetings`, `/meetings?tab=<notes or recurring>`, `/meetings/<id>` | Meetings, and one of them |

Older addresses open the same thing: `/sessions/cloud/<id>`, `/inbox`, `/artifacts`, `/pages/<id>?v=<version>`, `/board?channel=…`, `/meetings/notes`, `/meetings/series`. So do the older pages of usage: `/spend`, `/spend/calls/<id>`, `/products/<product>`, `/analytics` and `/observe`, with their filters.

**What stays the website's opens in a new tab**, so the app's tab keeps its place. The website has no second page for an address in `owns`: each opens the app.

## Settings

Each page of Settings opens in the app, at the address in `SETTINGS`.
Project setup opens GitHub in Connectors. Inbox opens connector requests in the organization’s Connectors page. The Nexus command opens the assistant, so the website’s extra Assistant command is skipped. Agent session exports use the same download control as other usage reports.

Three things stay on the website: billing, because the payment service returns to it; API keys, because an answer has a token in it; and each page that finishes an install or a connection. After a connection the website sends the person to `/settings/connectors?open=…&notice=…` or `/repositories?notice=…`, and Settings says it.

Push in this browser (Settings, Notifications) uses the website's worker, `/push-worker.js`. The browser's subscription is the state (`services/webPush.ts`). At each start the app gives it to Nexus again, for the person and the organization that are open. The website's sign-out ends it.

## Sign-in

| What happens | What the person sees |
| --- | --- |
| Signed out, opens a link | The website's sign-in, then the link |
| The sign-in ends while the page is open | "Your sign-in expired". After the sign-in the same view, with the unsent words |
| Signed in again in another tab | The page goes on by itself when they come back to it |
| Not in the organization | The website's page "You don't have access to …" |
| Taken out while the page is open | "You no longer have access to …", with "Choose an organization" |
| In no organization | "Create or join one" |
| Another organization picked | Its own address, a new page |
| Nexus does not answer | "Can't reach Nexus" (or "Nexus is busy" when it asks to wait), with "Try again". It tries again by itself, with growing and uneven waits, no sooner than `Retry-After`. It never says "signed out" for that |
| Sign out | The website's sign-out, in every tab. What the browser kept for them is deleted |
| Another person signs in | Old tabs clear themselves and load again as that person |

Leaving and expiring are two things:

- **A person signs out.** Every tab of this browser goes to the signed-out page at once. What the browser kept for them is deleted, in all their organizations: unsent words and files, notes in PDFs, waiting messages, what was open or unread. The look, the shortcuts and the microphone stay, because they belong to the browser. So does what another person left here.
- **A sign-in expires.** Unsent words stay, under that person's name. They come back when the same person signs in. Another person does not see them.

A sign-out on one of the website's own pages does the same. It says `{ person, out: true }` on the `nexus.person` channel, loads `forget.js` from this build and calls `forget(person)`, and only then ends the sign-in. The desktop is different: it keeps drafts after a sign-out.

## When Nexus is paused

The website can pause the app for an organization while its pages are open. The next call then gets 403 `app_off`, and the live connection closes with 1008. Then (`services/appOff.ts`):

1. Everything that is not sent is written down in this browser, before anything else: words and files of every session with a draft, and messages on their way. Each entry has a key of its own, so tabs do not write over each other.
2. If something can't be written down, such as a file that is too large for the browser's storage, the page names it and offers a copy. It leaves only when the person presses Continue.
3. The same address loads again. The website answers 503 there, with a page that says "Nexus is paused for a moment" and tries again by itself. There is no other version of the page to go to. A second time within a minute the person has to press "Try again", so there is no loop.

When Nexus is back, the words and files are there, for the same person only. A 502 (`gateway_unavailable`, `gateway_refused`) is no such no: the page waits and tries again.

A part that holds words or files which are not sent calls `beforeLeaving` (`services/leaving.ts`). The installed app does none of this.

## What a browser does not have

Left out, with no empty place: "This computer" as a place, folders, cloning, the local engine and its settings, the Browser tool, computer use, updates, "open in editor", importing a setup from this computer. `Ctrl/⌘ N` belongs to the browser, so New session is `Alt N` there. The rule is `platform().has` (`services/platform/types.ts`), and `models/sessions/place.ts` for where a session starts.

## How it is proven

`npm run site:check` builds the page and acts as a person on `dev/site/server.ts`: a website with cookie sign-in, the document, a security policy and the two relays, in front of the fake Nexus. It listens to everything the page gets, sends and stores, and fails if a token is in it. `dev/site/guards.ts` tries two organizations in two tabs, a website that answers with errors, a late first word, another site and a neighbour on the same host, and words of an agent that want to run or send. The rest goes through sign-in and return, old addresses, a cloud start, Back and Forward, reload, files up and down, offline, another organization, a build that is gone, an ended sign-in, a removed member, another person in an old tab and a sign-out with more tabs open, and looks at each view at 1440, 820 and 390 px.

`CASE='every tab' npm run site:check -- --only=people` runs only the cases with those words in their name.

GitHub runs all of it once a day in the three browsers (`desktop-next-daily.yml`, "website"), and on any branch by hand. `--firefox` and `--webkit` (Safari's engine) do the same in those, `--only=walk`, `--only=phone`, `--only=people`, `--only=late` or `--only=guards` one part of it (`--only=people,walk` two), and `--built=<folder>` uses a build that is there. Each fits one version of Playwright; `PLAYWRIGHT_DRIVER` is the folder of that `playwright-core`. All of it is on made-up data.
