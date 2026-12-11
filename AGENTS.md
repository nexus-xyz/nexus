<!-- BEGIN shared rules (generated; do not edit inside this block) -->

# Nexus engineering rules

These rules apply to every Nexus repository.
Agents and people follow them when they change code, docs or pull requests.
Rules keep stable ids, because code cites some of them by number.

## Content

- **R4. Flag gaps.** If the docs do not answer a question, say so. Do not extrapolate from old material.
  Then do not stop. If the choice is easy to undo, take the common industry default, and name it in the PR body.
  Ask first only when the choice is hard to undo.
- **R6. Small files.** Keep files small and focused. Prefer explicit code to clever code.
- **R24. Write for a human reader.** PR bodies, review comments and Markdown docs follow the ASD-STE100 writing rules:
  - one idea per sentence, and 20 words or fewer per sentence;
  - active voice, simple tenses, and one word for one meaning;
  - the imperative for instructions.

  Code names, paths and product names stay as they are.
  Put the conclusion first.
  Do not write a preamble, a recap of the question, repeated hedges or filler words ("robust", "seamless", "leverage").
  Do not use headings, tables or bold for text that fits in three sentences.
  A review comment says the problem, why it matters and the fix.
  A doc starts with what it is for and who reads it.
  Keep history in git, not in the text.
  When you edit a doc, write only the new text this way.
  Frozen archives and generated files are exempt.
  Put long output (logs, test runs) in a collapsed `<details>` block or a linked file.
  When the user has their own format or tool, use it. These limits still apply.

## Working style

Agents carry habits from their training that do not fit a small, fast team.
These rules replace those habits.

- **R34. Own the change.** You build it and you keep it running. Pick the design that you want to maintain in a year.
  - Do not stop to ask for a step that the task or a written rule already allows. Do it, then report.
  - When you have a recommended default, apply it, and say so in the PR body. Do not wait for a reply.
  - To ask a person, give a recommendation: "X or Y? I recommend X, because...". Do not pass on a decision with no view.
  - If your planned tool is blocked, or the person you need is away, reach the goal another way, then report.
  - Report a result or a decision. Send no message when nothing changed.
- **R35. Size work for agents.** Agents do most of the work in minutes to hours.
  - Do not estimate in human days or weeks. Say what the agent does, and what waits on a person or on CI.
  - A large rewrite or refactor is cheap for an agent. Judge options by the end state, not by the cost to reach it.
  - Do not cut scope to save effort. Do not split a feature into phases, unless a real dependency or a risk to users needs it.
  - A high PR volume is normal. Do not treat it as a warning sign. Plan for parallel PRs.
- **R36. Build the end state, and copy proven designs.** Rework later costs more than the right design now.
  - Before you design a new surface or architecture, study how the main players solve it.
    For agent products, that means Amp, Cursor, Devin and Capy, and the same idea in other leaders in the field.
    Read their docs, and use them when you can.
  - Compare them. Where they agree, treat it as the standard. Where they differ, pick the one that fits our users, and say why.
  - Copy the shape, unless a written reason says otherwise. Do not copy names or branding.
  - Do not ship an interim design that you know needs a rewrite. Build the design that you would keep.
  - If you choose a different design than the main players, say why in the PR body.
- **R37. Process is a cost.** Every gate takes someone's time. Add one only when a written rule requires it.
  - Do not add an approval, sign-off, label, checklist or bot that no written rule requires.
  - When the required approval arrives, merge. Do not wait for more reviewers.
  - Do not make your PR wait on another PR, unless it needs that PR's code. R17 covers the dependency.
  - If a gate costs more than the risk it covers, say so in the PR body and propose a change. Do not route around it.
  - Remove your own worktrees and build output when you finish.
- **R42. Start every session with measurable outcomes.** Before the first change, propose the outcomes and how you will measure each one.
  - An outcome is an end state, not an activity. Write "PR #N is green and ready for review", not "work on X".
  - A measure is a check that a person can repeat. Use a command and its expected result, a number with a threshold, or a URL.
  - "Looks better" is not a measure.
  - Do not wait for agreement. State the proposal, then start, under R34.
  - If the scope changes, state the new outcomes and their measures.
  - At the end, report each outcome as met or not met, with the measured value. An outcome with no measurement is not met.

## Code

- **R8. Optional endpoints mount unconfigured.** An endpoint whose upstreams are not configured still mounts.
  - Missing config returns a machine-readable 503.
  - Total upstream failure returns a machine-readable 502.
  - A usable partial snapshot returns a 200 with per-entry errors.
- **R11. Cached endpoints bound their refresh.** A cached snapshot refresh runs under an explicit deadline (`tokio::time::timeout`, Go `context.WithTimeout` or the equivalent). The deadline is at least 5 s below the HTTP write timeout. Without one, a slow upstream wedges every in-flight request.
- **R12. Format Rust.** Run `cargo fmt` from the workspace root before you commit Rust changes.
- **R7. Lint Markdown.** Markdown passes `markdownlint-cli2` with the repository's `.markdownlint.jsonc`.
- **R32. Test the difference, and find the hidden state machine.** Do both before you open a PR that changes behavior. A docs-only or config-only PR skips them.
  - Differential test: run the base and your branch on the same inputs.
    Pick inputs that separate them: a boundary value, the empty case, the error path.
    Every difference must be one the PR declares. A refactor shows none.
    Say in the PR body what you ran and what differed.
  - Hidden state machine: a status enum, a `status` column, mode flags or a retry loop is a state machine.
    When your change touches one, list its states and the transitions you add or change.
    Check that every `match`, `switch` and consumer handles a new state. No wildcard arm may treat it as another state.
    Check that no state has no way out.
    Check that a crash, retry or duplicate between two writes leaves a state that the next run can read.
    Add a test for each new transition.

## Pull requests

- **R18. One concern per PR.** Split unrelated work into separate PRs. Single-purpose PRs review faster and revert cleanly.
- **R16. Close the loop on review feedback.** Answer each review comment, nits included. Say how you addressed it, link a follow-up issue, or say why you will not do it. Do not merge over unanswered comments.
- **R21. Check the author before you merge.** Run `gh pr view <number> --json author --jq '.author.login'`. Merging a PR that another person opened is unusual: get the user's confirmation first.
- **R39. Put unfinished features behind a flag.** A user-visible feature that takes more than one PR stays off until all of it lands.
  - Put it behind a flag that is off by default. Merge each PR to `main` when it is ready. Do not keep work on a long branch.
  - Use the flag or config mechanism that the repository already has. Do not build a flag system for one feature.
  - Turn the flag on only after every PR of the feature has merged and the feature works on dev.
  - When the feature is on and stable, remove the flag and the old code path. A flag that nobody removes is debt.
- **R40. Keep stacks short, and land the whole stack.** Fixes stacked on a merged PR do not ship by themselves.
  - Prefer small PRs to `main` behind an R39 flag. Stack only when a PR needs code that is not on `main` yet.
  - When you stack, use GitHub's native stacked PRs, and keep the stack to a few PRs.
  - Merge one PR at a time, bottom up, each with green checks. Do not merge the whole stack at once: one break would undo all of it.
  - When a parent PR merges, rebase the next child onto `main` and merge it the same day.
  - A feature is not done while a PR in its stack is still open.

## CI

- **R27. Be frugal with CI.** Every job takes a runner slot that another PR waits for. Add the fewest checks that cover the risk, and prove the need first.
  - Extend an existing workflow before you add one.
  - Never check the same thing twice. If two checks cover the same files, merge them, or give each a distinct failure mode.
  - Use a `paths:` filter.
  - Never trigger the same work on both `push` and `pull_request`.
  - Set `timeout-minutes` on each job.
  - Add `concurrency` with `cancel-in-progress` for PR runs.
  - Say in the PR body which pipeline you extended, and how many runner minutes the change adds.
- **R28. Keep CI fast.** PR checks take 3 to 5 minutes at p50 and 10 at most at p90. No job waits more than 15 minutes for a runner. The runner queue is the limit, not the runtime.
  - Put short checks in one job. GitHub bills each job as at least one minute, and each job takes a queue slot.
  - Do not trigger on `labeled` or `edited` unless the check reads labels or the title.
  - Run independent steps with `parallel:`. Do not put `name:`, `id:` or `if:` on a `parallel:` group: GitHub rejects the whole file.
  - Test only what changed. A path filter covers every file the job reads.
  - Make a slow check faster; do not move it to a schedule.
  - When `main` is red, fix it or revert the cause before you merge anything else.
  - A check blocks a merge only when it is deterministic, fails only on a product defect, has an owner who fixes it the same day, and fits the time limit. Anything else runs as signal, or in quarantine.
  - A test that fails and then passes on the same commit is a defect. Fix it or quarantine it the same day, with an owner and an expiry date. Never loosen the assertion. Do not rerun it until it passes. Tests use fakes, not the network.
  - Say in the PR body how long a new or changed job takes.

## Contributions

This repository is public.
Nexus maintainers approve every change before it merges.

- Open a GitHub issue before a large change, so a maintainer can agree on the approach.
- A maintainer links each merged PR to Nexus's internal tracker. Contributors do not need access to it.
- Nexus's own agents track their work in that tracker and never open issues here. A maintainer decides whether to open one.
- Never commit secrets, customer data, or text copied from Nexus's private repositories.
- Do not link to Nexus's private repositories or internal tools. Readers of this repository cannot open them.

<!-- END shared rules -->

## This repository

The rules in `.review-bot/rules/` outside `shared/` belong to this repository.

### Where new code goes

- Cloud session code follows a spec that Nexus maintainers keep.
  It covers `crates/nexus-host`, `crates/nexus-cloud`, `crates/nexus-desktop-sessions/src/cloud/`, `crates/nexus-desktop-sessions/src/machines/` and `crates/nexus-workbench/src/cloud_agent/`.
  Open a GitHub issue before you change that code, so a maintainer can match the change to the spec.
- Keep sorting, grouping, labels, defaults and parsing in plain functions with unit tests.
  Call these functions from the view.
- Put session logic shared by Desktop and the host or CLI in `nexus-workbench`.
  See [`nexus_workbench::tool_rows`](crates/nexus-workbench/src/tool_rows.rs).
- Give each Desktop feature a module or view that owns its state.
  Keep feature fields off `Workspace`.
- Split a file when it gains a separate responsibility.
  Move large inline test modules to sibling `*_tests.rs` files.
- Reuse [`motion`](crates/nexus-desktop-ui/src/motion.rs) for animation.
  Use [`MenuTrigger::menu_trigger`](crates/nexus-desktop-ui/src/menu.rs) for menu triggers.
  Use [`wakeups::pace`](apps/desktop/src/wakeups.rs) for polling.
  Search for existing formatters before adding one.
- Define each API path once and use typed request bodies where the client provides them.
  Use the [account context](crates/nexus-desktop-gateway/src/account.rs) for signed-in Desktop operations.
  Let that dependency determine which operations are available.
  Do not add availability lists.

### Designs

These rules apply to every new design: a Nexus page, an HTML or image mock, a sketch in a PR, or a view built
straight in code.

- Use the `@nexus/brand` design system (`ds_nexus_brand`) for every colour, type size, radius and space.
  Read its tokens and notes first, with `getDesignSystem` or `nexus design-system show`.
  In the app, use [`palette`](crates/nexus-desktop-ui/src/palette.rs) and [`tokens`](crates/nexus-desktop-ui/src/tokens.rs).
  Do not write a raw value that a token already names.
- Keep the interface monochrome. A hue carries data or status, never decoration.
  Do not add glows, gradients or shadows on flat surfaces.
- Animate with the app's motion: the durations and easings in [`motion`](crates/nexus-desktop-ui/src/motion.rs).
  A design names the helper or constant for each movement, such as `motion::reveal` or `COLLAPSE`.
  Do not invent a timing that `motion` does not have.
- Draw on the real view's chrome from `main`, and honour reduced motion.
- Link a page with `<meta name="nexus-design-system" content="ds_nexus_brand">`, so it gets the tokens.
  Run `checkPage` on it when the server has a page checker.

### Agent tools

Agents use and test Nexus through MCP tools, such as the `nexus_app` server in `crates/nexus-workbench/src/orchestra/`.
Keep these tools in step with the product.

- When you build something new, decide whether an agent must be able to use it through an MCP tool or app action.
  If it must, build the tool in the same PR or in a PR stacked on it.
  Write the decision and its reason in the PR body.
- When you cannot test a change end to end with the MCP tools that exist, decide whether a new MCP tool would make the test possible.
  If it would, build the tool, then use it to run the test.
  Write in the PR body which test the tool made possible.

### Ids and agents

- Parse coding agent ids at request, response, storage and config boundaries with `Agent::parse`.
  Use `SessionAgent::parse` when the id can also name the built-in session agent.
- Use the parsed type for fields, arguments and map keys past the boundary.
  Check for an existing type before adding a field.
- Reject unknown agent ids in requests and config.
  Keep stored ids as text and report unrecognized values as unknown.
- Read the [agent guide](crates/nexus-agents/ADDING-AGENTS.md) and the [review rules](.review-bot/rules/) before adding an agent.
