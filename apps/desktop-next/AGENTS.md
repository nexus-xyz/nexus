# For agents

The Electron build of the Nexus desktop app. Its page also runs in a normal browser. Run each command below in `apps/desktop-next`.
The rules of the whole repository hold here too: [AGENTS.md](../../AGENTS.md) and [CONTRIBUTING.md](../../CONTRIBUTING.md).

New to this app, a person or an agent: [docs/START.md](docs/START.md) gets it running.

1. [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md): how to add a feature, a side-pane tool, a route, a fake and a picture. Start here.
2. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): the processes, the layers, where state lives.
3. [docs/CORE-PROTOCOL.md](docs/CORE-PROTOCOL.md): how the page talks to Gateway and to the engine.

Rules:

- Your feature is one folder in `src/renderer/src/features/`. Its `register.ts` puts it in the app. There is no shared list to edit.
- `npm run check` passes before each commit. `npm run shots <feature>` and look at the pictures before you say that a view works.
- Style with Tailwind classes. CSS that they cannot say goes into the three files in `src/renderer/src/ui/` (docs/CONTRIBUTING.md, "How things look and move").
- Use only the fakes, or a real `nexus-host` with its own home (`npm run core:check`). Never a real account, keychain or Gateway.
  The one exception: to try a change by hand in the built app, signed in as the person who asked, use the
  [desktop-sandbox](../../.agent/skills/desktop-sandbox/SKILL.md) skill. It copies their sign-in into a sandbox of its own and
  never into a check, a fixture or a commit.
- Words on the screen are the common names that people know from other apps ("Billing", not "Who pays"): docs/WORDS.md.
- A token never reaches the page, a log or a commit.
- `src/shared/nexus-kit` and `src/shared/view-models/fixtures` are copies of `packages/kit` and of the fixtures of `crates/nexus-view-models`. `npm run core:sync` writes them. Do not edit them.
