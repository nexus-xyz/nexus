# The login of a plan: who holds it, and where it goes

`claude setup-token` gives a token that runs Claude Code on another machine, on the person's plan, for about a year. Whoever has it can use the plan. So it is held like a password.

## Where it ends up

| The person | Claude | ChatGPT |
| --- | --- | --- |
| Signed in, and the server takes this maker's plans | In this computer's keychain. The app gives it to the machine of each of the person's sessions on Claude, sealed for that machine: **Nexus's servers carry it, keep nothing and cannot read it** | On Nexus's server. This computer never has it: the person types a code on ChatGPT's page |
| A server from before plan logins | In this computer's keychain, and on each cloud machine that runs a session on it | Nowhere. Each cloud machine asks for a code. The login of this computer (`auth.json`) is never copied |
| The server has this maker switched off | Off means off everywhere. Nothing is approved, and a machine is given nothing, also not from this computer. The app asks before Nexus credits pay. A token that is here already waits in the keychain, and can be disconnected | Nothing is approved |

Without a Nexus account there is no cloud, so nothing is approved and no token is made: the plan's own sign-in on this computer is all. After a sign-in to Nexus the app offers the cloud once, in place.

## Who holds the token on the way

| Who | When | How |
| --- | --- | --- |
| The host process | While the approval runs, and until it is stored | As a `PlanToken` (`src/shared/planToken.ts`), which shows `[plan token]` in a log, JSON, an error or a message to a window |
| The keychain | As above | `keychain.ts`. On a Mac the keychain holds the key, and the token is in `plans.bin`, sealed with it (`../sealed.ts`): with an item for each plan, the system could ask for a password for each. Never a file that others can read. A computer without a keychain says so and keeps nothing |
| Main | Only when the person copied it from a terminal by hand | `takeCopiedToken` in `src/main/host.ts` takes a Claude token and nothing else, empties the clipboard, and hands it to the host |

The page of the desktop app never holds it. No type in `src/shared/contract/plans.ts` has a place for it.

**On the website there is no host**, so the person runs `claude setup-token` themselves and pastes the token into a password field (`GiveToken`). The field is empty again at once, and the token stays in that browser (`planKeep.ts`): in IndexedDB, encrypted with a key that the browser holds and gives to no script, for that person only. It goes with Disconnect and with the sign-out. It is in no store of the page and no view. ChatGPT has a code only, also there.

A session that starts or wakes while none of the person's apps with the plan is open has no Claude login. It waits for a moment and then says so. It never goes on with Nexus credits by itself.

## Every place it goes

1. From Claude's terminal output to the host (`approval.ts`). The output is dropped when the approval ends. It runs in a folder of its own, `approvals/` in the app's config folder (only this person can enter it), deleted after and again at the next start of the app, so the person's own Claude sign-in is neither read nor changed.
2. To a cloud machine, sealed (`src/shared/planMachine.ts`, `planSeal.ts`). The server says which key the machine's host made and whether it waits, and passes on what the app sealed to that key. It goes when a session of the person starts, works or wakes, also one that another device started, and only if its machine wants it. The host keeps it in memory.
3. To the keychain and back (`keychain.ts`).
4. From the keychain to a cloud machine (`machine.ts`), only on a server from before plan logins, and never once a server has said that it knows them, but for a bot's run (5.). It goes as the setup call that the installed app makes, over TLS, through Gateway's relay, and the machine writes it to a file that only its agents' service reads. It goes when the session starts and each time its machine wakes. All of these must hold: the same person is signed in; they started that session on this account, in this app; the machine is that session's own; it is not a server of theirs or the machine of a bot's conversation; it is up.
5. To the machine of a run of the person's own bot, in the same way, after the server started that run for this app (`bots.ts`). This is the older way (4.) on every server, also on one that takes the person's own sessions sealed. The app asks for such runs only once the person chose the plan for a bot in it, or when a run waits for their computer already. A company's bot never gets one: the server starts none on a plan. What goes to the server is an id of this computer (`computer-id`, made up here), that there is a Claude plan, and until when it is used up.
6. To the machine of the person's own bot's conversation, to the machine of each recent chat of their Nexus on that plan, and to each plan worker that bot starts, in the same way as 4. (`signIns.ts`). The server names the machine and the approval it signs in with, and the app tells the server once the machine kept it. It goes only while a Claude plan is kept on this computer, and only for the machines the server lists for this person. The server wakes such a machine only for a turn, and a turn needs the login first. So the app wakes a listed machine that sleeps, and tries it again at each look until its host is up. Any other failure waits longer before each new try, and the log says why.

`reveal()` is the one way to the text. `plans.test.ts` holds the list of files that call it, so a new place fails the test until it is written here.

## What takes it away

- **Disconnect**: that login, on the server or here. The server then ends the agents that run on it, and their machines drop it. For Claude, those are all the person's sessions on their Claude plan: one on another account of theirs is given that one again. A server that cannot be reached leaves the plan in the list without its token, to disconnect once more. A bot's run on the plan keeps it until it stops.
- **Signing out**, or **somebody else signing in**: all that this computer keeps. What the server keeps stays: it is the person's on every device.
- A sign-in that ran out forgets nothing, and nothing is used until it is known who the person is.

`plans.json`, beside the app's settings, says which accounts there are and whose, with emails and plan names. It has the server's last list too, for a start without a network. Never a token.

## The last net

`withoutTokens` runs over each log line, each refusal that goes to a window, and each error that nobody caught.
