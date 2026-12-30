# Start here

For somebody new to this app. No Rust, and nothing of your installed Nexus changes.

## 1. Get it running

You need Git, Node 22.12 or newer ([nodejs.org](https://nodejs.org)) and GitHub's program `gh` ([cli.github.com](https://cli.github.com)), signed in once with `gh auth login`.

```sh
gh repo clone nexus-xyz/nexus
cd nexus/apps/desktop-next
npm ci
npm run dev:web     # the app in your browser, with made-up data: click anything
npm run try         # the real app with the real engine. It asks you to sign in, or go on without an account
```

The first `dev:web` or `try` fetches two programs for your computer, about 25 MB: the engine (`nexus-host`, which runs the sessions) and the made-up server.
GitHub built them, and they come through your `gh` sign-in. They are replaced by themselves when the app needs newer ones.
`npm run get` does only that, and says in plain words what is missing.
All commands here run in `apps/desktop-next`.

Only want to click around? Each night main makes one to install, kept for a week: open the newest green run of [build](https://github.com/nexus-xyz/nexus/actions/workflows/desktop-next-build.yml) and take your system under Artifacts. It is not signed, so your Mac or Windows warns you. On a Mac, "Apple menu › About This Mac" says whether you need `mac-arm64` (Apple chip) or `mac-x64` (Intel).

### Try the first run

Run `npm run dev:onboarding` for desktop or `npm run dev:onboarding -- --web` for the website.
Use the printed link on the web. All accounts and approvals are made up.
Connect a subscription and GitHub. Under “Your work”, connect Google and Linear for suggested tasks in your first session.

Press Enter in the desktop terminal or open the web link again to start over.
For a personal account without a company, run `npm run dev:onboarding -- --personal` or add `--personal` after `--web`.
On desktop, “Continue without an account” takes you through subscriptions to a local session.

With your own account, choose “Set up Nexus” in the profile menu to repeat the setup steps.
You stay signed in and keep your work.

## 2. The daily loop

Once: `npx playwright-core install chromium` gets the browser that takes pictures and measures.

1. `git switch -c yourname/what-it-does`
2. `npm run dev:web`, and change something: it shows at once. `?world=empty` opens another made-up world. `npm run dev:fake` is the same in the desktop app, and `npm run dev` the desktop app with your own account.
3. `npm run shots <feature>`, and look at the pictures in `out/shots`, light and dark.
4. `npm run check` before you commit: types, lint, tests and speed.

## 3. Where things are

| Place | What |
| --- | --- |
| `src/renderer/src/features/<name>/` | What you see. One folder for each feature, and its `register.ts` puts it in the app |
| `src/renderer/src/ui/` | Buttons, menus, dialogs, colours. `/gallery` in the running app shows them all |
| `src/renderer/src/models/` | What the app knows, and how it asks for it |
| `src/main/`, `src/host/` | The desktop side: windows, and the process that talks to the engine and keeps the sign-in |
| `dev/fake/` | The made-up data (`worlds/`) and the made-up server |
| `src/shared/nexus-kit/` | A copy of the protocol's client in `packages/kit`. Never edit it here |

Read next: [CONTRIBUTING.md](CONTRIBUTING.md) (how to add a feature), [ARCHITECTURE.md](ARCHITECTURE.md) (how it hangs together).
Words on the screen follow [WORDS.md](WORDS.md): the common name for a thing, "Billing" and not "Who pays".
What the server or the engine cannot do yet is an issue in this repository. Do not fake it on the page.

## 4. Send a pull request

Small ones, about one thing, with a picture when something looks different. Sign off each commit (`git commit -s`), push your branch, then `gh pr create`. [CONTRIBUTING.md](../../../CONTRIBUTING.md) at the top of the repository has the rest.
When something in `apps/desktop-next` changed, GitHub runs these checks, and `desktop (all systems)` waits for them.

| Check | When it is red |
| --- | --- |
| `types and lint`, `tests` | `npm run check` shows the same on your computer |
| `draws and size` | The page draws too often, or its first load grew too large. Load large parts late |
| `smoke` | The main path broke, in the app or in a browser. Its pictures are on the run's page |
| `opens in time` | A session opens too slowly on the real engine |
| `fake` | The made-up server could not be built. That is not your change: ask |

A merge to main builds the apps again, so put small fixes together.

## 5. What not to do

- **No real accounts in tests**, pictures or fakes: no real sign-in, keychain, customer or repository. Use the made-up worlds.
- **No tokens or keys** in code, logs, pictures or pull requests. The page never gets one either.
- Do not loosen what asks the person before an agent acts: approvals, folder trust, and the guard on their buttons.
- **A weakness that others could use is no issue and no pull request**: report it as [SECURITY.md](../../../SECURITY.md) says.

## When something is wrong

- **It says that GitHub has not built the engine yet**: the app was just moved to a newer one. Try again in 20 minutes; an older one goes on working meanwhile.
- **You change the engine or the made-up server yourself**: `npm run host:build` or `npm run fake:build` builds it from this checkout (these need Rust). This checkout may be newer than the commit that the app is made for; `NEXUS_REPO` names another one. Yours stay until `npm run get -- --again`.
- **Linux says that no app may make its sandbox**: `npm run try` prints the one line that allows it.
- **How long should this take?** On GitHub's computers, from nothing to a running engine: under a minute on an Apple chip and on Linux, about a minute and a half on an Intel Mac and on Windows. At home the network decides: about 800 MB of packages.
