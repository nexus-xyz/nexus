# Documentation

This index lists the docs in this repository, for people and coding agents.
Start with [README.md](../README.md), [ARCHITECTURE.md](../ARCHITECTURE.md) and [CONTRIBUTING.md](../CONTRIBUTING.md).

## Rules

- [AGENTS.md](../AGENTS.md): the shared engineering rules for every Nexus repository, in a generated block.
- [engineering/rules.md](engineering/rules.md): this repository's rules. Where new code goes, designs, agent tools, agent ids.
- [engineering/licenses.md](engineering/licenses.md): the license policy for Nexus's own code and third-party notices.
- [`.review-bot/rules/`](../.review-bot/rules/): the rules the review bot checks.

## Guides

- [guides/contributing.md](guides/contributing.md): where code goes in each part, how to test it and how to debug.
- [apps/desktop-next/docs/START.md](../apps/desktop-next/docs/START.md): set up and run Nexus Desktop from a clone.
- [apps/desktop-next/docs/INSTALL.md](../apps/desktop-next/docs/INSTALL.md): install, update, verify and uninstall Nexus Desktop and the CLI.
- [guides/forks.md](guides/forks.md): build a fork or a client on the Nexus API.
- [guides/secrets.md](guides/secrets.md) explains how to share a secret with a coding agent and remove its file.
- [guides/machine-runner.md](guides/machine-runner.md): the machine runner.
- [crates/nexus-agents/ADDING-AGENTS.md](../crates/nexus-agents/ADDING-AGENTS.md): add a coding agent.
- [crates/nexus-credentials/ADDING-CREDENTIALS.md](../crates/nexus-credentials/ADDING-CREDENTIALS.md): add a credential.
- [crates/nexus-workbench/src/local_acp/README.md](../crates/nexus-workbench/src/local_acp/README.md): custom ACP session storage.

## Desktop app

Nexus Desktop is the Electron app in [apps/desktop-next](../apps/desktop-next).

- [apps/desktop-next/README.md](../apps/desktop-next/README.md): what it is and how to run, package and test it.
- [apps/desktop-next/docs/START.md](../apps/desktop-next/docs/START.md): get it running and send a pull request.
- [apps/desktop-next/docs/CONTRIBUTING.md](../apps/desktop-next/docs/CONTRIBUTING.md): add a feature, a tool, a route, a fake and a picture.
- [apps/desktop-next/docs/ARCHITECTURE.md](../apps/desktop-next/docs/ARCHITECTURE.md): the processes, the layers and where state lives.
- [apps/desktop-next/docs/CORE-PROTOCOL.md](../apps/desktop-next/docs/CORE-PROTOCOL.md): how the page talks to Gateway and the engine.
- [apps/desktop-next/docs/VISUAL-SPEC.md](../apps/desktop-next/docs/VISUAL-SPEC.md): layout, sizes and UI strings.
- [apps/desktop-next/docs/WEB.md](../apps/desktop-next/docs/WEB.md): the app on a website.
- [apps/desktop-next/docs/WEB-RELEASE.md](../apps/desktop-next/docs/WEB-RELEASE.md): release the website's app files.
- [apps/desktop-next/docs/WORDS.md](../apps/desktop-next/docs/WORDS.md): names on the screen.
- [apps/desktop-next/docs/ARRANGEMENT.md](../apps/desktop-next/docs/ARRANGEMENT.md): layouts a theme may hide or reorder.
- [apps/desktop-next/docs/RELEASE.md](../apps/desktop-next/docs/RELEASE.md): releases, updates and the switch of the older GPUI app.
- [apps/desktop-next/docs/INSTALL.md](../apps/desktop-next/docs/INSTALL.md): install, update, verify and uninstall.
- [apps/desktop-next/docs/STUCK-UPDATES.md](../apps/desktop-next/docs/STUCK-UPDATES.md): help a user stuck on an old version.

## Other parts

- [apps/mobile/README.md](../apps/mobile/README.md): the phone app.
- [packages/kit/recipes/README.md](../packages/kit/recipes/README.md): kit recipes.
- [plugins/template/README.md](../plugins/template/README.md), [plugins/manifest.md](plugins/manifest.md) and
  [plugins/publishing.md](plugins/publishing.md): plugins.
- [openapi/README.md](openapi/README.md): the Gateway API contract.
- [protocol/README.md](protocol/README.md): the core protocol between the Nexus engine and every app. A draft for review.
- The `README.md` files in [`crates/`](../crates/) describe those crates.
