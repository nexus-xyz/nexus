// What the engine's fake lacks for the Changes tab and the pull request page: it has no git remote and runs no
// command. The hub answers these for the sessions a world gives a remote, and as strictly as a real server: a push
// behind the remote is refused, a merge names the head it read, and `gh` says so when there is no such pull request.

/** The remote of one session's repository, as `World.remotes` gives it. Changed by what the app does. */
export interface Remote {
  /** Absent before the first push. */
  upstream?: { ahead: number; behind: number }
  base: string
  pulls: FakePull[]
  /** A cloud session: its machine tells of its pull requests itself (`pullRequests`), and `old` is one that does not yet. */
  machine?: 'new' | 'old'
  /** Git refuses a commit until the person gave it a name. */
  nameless?: boolean
  /** A cloud machine that cannot give Git the GitHub sign-in: every push is refused, as nexus-host words it. */
  denied?: boolean
}
export interface FakePull {
  number: number
  title: string
  state: 'open' | 'draft' | 'merged' | 'closed'
  body?: string
  /** What `gh pr view --json` says beyond the fields above. */
  view?: Record<string, unknown>
  /** What GitHub's GraphQL says of the repository and the pull request. Without it: squash and merge, no auto-merge. */
  rules?: { methods?: ('squash' | 'merge' | 'rebase')[]; auto?: boolean; queue?: boolean; required?: string[] }
  threads?: FakeThread[]
  autoMerge?: string
  queued?: number
  /** `soon`: somebody pushes to it just before the first merge, so that one is refused. */
  pushed?: 'soon' | 'yes'
}
export interface FakeThread {
  id: string
  path: string
  line: number
  resolved?: boolean
  outdated?: boolean
  comments: { author: string; body: string; at: string }[]
}

type Args = Record<string, unknown>
export interface Answer {
  ok?: unknown
  error?: { type?: string; code: string; message: string; nexus?: Record<string, unknown> }
  /** Pushed after the answer, each with the subscription's number. */
  then?: { event: string; payload: unknown; sub?: number }[]
}
type Ask = (call: string, args: Args) => Promise<{ ok?: unknown; error?: unknown }>

export const headOf = (number: number) => String(number).padStart(40, 'a')
const urlOf = (number: number) => `https://github.com/acme/website/pull/${number}`
const refused = (message: string, code = 'git_failed'): Answer => ({ error: { type: 'invalid_request_error', code, message } })
/** What a cloud machine says when it cannot give Git the GitHub sign-in (`Remote.denied`). */
const unsigned = refused("nexus-host: Could not register the GitHub credential with the running host.\nfatal: could not read Username for 'https://github.com/acme/website.git': terminal prompts disabled")

const nameless: Answer = { error: { type: 'invalid_request_error', code: 'git_failed', message: 'Git did not do this.', nexus: { output: 'Git needs your name and email.', reason: 'noIdentity' } } }

const PULLS = ['getPullRequest', 'changePullRequest', 'mergePullRequest']

export class Git {
  readonly #terminals = new Map<string, { output: string; code: number }>()
  #next = 1
  #sub = 900_000
  /** The watch of each shell, so that a command typed into one is answered on it. */
  readonly #watched = new Map<string, number>()

  watched(terminal: string, sub: number) {
    this.#watched.set(terminal, sub)
  }

  constructor(private readonly remotes: Record<string, Remote>) {}

  /** The answer to a call, or nothing when the server behind the hub is the one to give it. */
  answer(call: string, args: Args, ask: Ask): Promise<Answer> | undefined {
    const terminal = this.#terminals.get(args.terminal as string)
    if (terminal && call === 'watchTerminal') return Promise.resolve(this.#watch(args.terminal as string, terminal))
    if (terminal && call === 'closeTerminal') return Promise.resolve((this.#terminals.delete(args.terminal as string), { ok: {} }))
    // The name is for the whole computer. The engine's fake looks at the words.
    if (call === 'setGitIdentity') return ask(call, args).then((answer) => (answer.error || Object.values(this.remotes).forEach((one) => (one.nameless = false)), answer as Answer))
    const remote = this.remotes[args.session as string]
    const typed = call === 'writeTerminal' ? Buffer.from(String(args.data), 'base64').toString() : ''
    if (/git( -C \S+)? remote'\r$/.test(typed)) return Promise.resolve(this.#answer(args.terminal as string, typed, { output: remote ? 'origin' : '', code: 0 }))
    // The folder of a repository, for the git lines to copy of an engine that has no `mergeBack`.
    if (/git( -C \S+)? worktree list --porcelain'\r$/.test(typed)) return Promise.resolve(this.#answer(args.terminal as string, typed, { output: 'worktree /home/sam/teahouse', code: 0 }))
    if (!remote) return
    if (remote.machine && PULLS.includes(call)) return Promise.resolve(remote.machine === 'old' ? refused(`This session's machine is older, and does not do ${call} yet.`, 'unknown_call') : this.#host(remote, call, args))
    if (call === 'getSessionGit') return this.#git(remote, args, ask)
    if (call === 'runSessionGit') return this.#run(remote, args, ask)
    if (call === 'openSessionPullRequest') return this.#open(remote, args, ask)
    if (call === 'openTerminal' && /(^| )gh (pr|api) /.test(String(args.command))) return Promise.resolve(this.#gh(remote, String(args.command)))
    if (/(^| )gh (pr|api) /.test(typed)) return Promise.resolve(this.#answer(args.terminal as string, typed, this.#ran(remote, typed)))
  }

  async #git(remote: Remote, args: Args, ask: Ask): Promise<Answer> {
    const real = await ask('getSessionGit', args)
    if (real.error) return real as Answer
    const git = real.ok as { branch?: string }
    return {
      ok: {
        ...git,
        remotes: [{ name: 'origin', host: 'github.com', repository: 'acme/website' }],
        baseBranch: `origin/${remote.base}`,
        upstream: remote.upstream && { name: `origin/${git.branch}`, ...remote.upstream },
        // As Gateway: it names none here, and the row has their addresses.
        pullRequests: (remote.machine ? [] : remote.pulls).map(({ number, title, state }) => ({ number, title, state, url: urlOf(number) })),
      },
    }
  }

  async #run(remote: Remote, args: Args, ask: Ask): Promise<Answer> {
    const action = args.action as { kind: string; rebase?: boolean }
    const { ahead = 0, behind = 0 } = remote.upstream ?? {}
    if (action.kind === 'commit' && remote.nameless) return nameless
    if (action.kind === 'push') {
      if (remote.denied) return unsigned
      if (behind) return refused('! [rejected] (non-fast-forward)\nerror: failed to push some refs. Pull first.')
      remote.upstream = { ahead: 0, behind: 0 }
    } else if (action.kind === 'pull') {
      if (!remote.upstream) return refused('There is no tracking information for the current branch.')
      if (ahead && behind && !action.rebase) return refused('fatal: Not possible to fast-forward, aborting.')
      remote.upstream = { ahead, behind: 0 }
    } else if (action.kind !== 'fetch') {
      const real = await ask('runSessionGit', args)
      if (real.error) return real as Answer
      if (action.kind === 'commit' && remote.upstream) remote.upstream.ahead += 1
    }
    return this.#git(remote, { session: args.session, repo: args.repo }, ask)
  }

  async #open(remote: Remote, args: Args, ask: Ask): Promise<Answer> {
    const title = String(args.title ?? '').trim()
    if (!title) return refused('A pull request needs a title.', 'invalid_request')
    if (remote.upstream?.behind) return refused('! [rejected] (non-fast-forward)\nerror: failed to push some refs. Pull first.')
    const git = (await ask('getSessionGit', { session: args.session })).ok as { uncommitted?: { files?: number } }
    if (git.uncommitted?.files) {
      if (remote.nameless) return nameless
      const committed = await ask('runSessionGit', { session: args.session, action: { kind: 'commit', message: title }, idempotencyKey: `${String(args.idempotencyKey)}:commit` })
      if (committed.error) return committed as Answer
    }
    if (remote.denied) return unsigned
    remote.upstream = { ahead: 0, behind: 0 }
    let pull = remote.pulls.find(({ state }) => state === 'open' || state === 'draft')
    if (!pull) remote.pulls.push((pull = { number: 1 + Math.max(0, ...remote.pulls.map(({ number }) => number)), title, state: 'open', body: String(args.body ?? '') }))
    return { ok: { url: urlOf(pull.number), number: pull.number } }
  }

  /** The code host as a cloud session's machine tells of it, with the rules of nexus-host's `v2/pull_requests.rs`. */
  #host(remote: Remote, call: string, args: Args): Answer {
    const pull = args.url ? remote.pulls.find(({ number }) => urlOf(number) === args.url) : remote.pulls.at(-1)
    if (!pull) return refused('The session has no such pull request linked.', 'pull_request_not_found')
    const { methods = ['squash'], auto = false, queue = false, required = [] } = pull.rules ?? {}
    const view = (pull.view ?? {}) as { statusCheckRollup?: Record<string, string>[]; reviews?: Record<string, unknown>[]; comments?: Record<string, unknown>[] }
    const state = (c: Record<string, string>) => (c.status !== 'COMPLETED' ? 'pending' : c.conclusion === 'SUCCESS' ? 'passed' : c.conclusion === 'SKIPPED' ? 'skipped' : 'failed')
    const checks = (view.statusCheckRollup ?? []).map((c) => ({ name: c.name!, state: state(c), url: c.detailsUrl, required: required.includes(c.name!) }))
    const failed = checks.filter((c) => c.required && c.state === 'failed')
    const waits = checks.some((c) => c.required && c.state === 'pending')
    const open = pull.state === 'open' && !pull.queued && !pull.autoMerge
    const blocked = !open ? [] : failed.length ? [`The required check “${failed[0]!.name}” failed.`] : waits && !auto && !queue ? ['Required checks are still running, and the repository does not allow auto-merge.'] : []
    const how = open && !blocked.length ? (queue ? 'queue' : waits ? 'automatic' : 'now') : undefined
    if (call === 'mergePullRequest' && pull.pushed) pull.pushed = 'yes'
    const head = (pull.pushed === 'yes' ? 'b' : '') + headOf(pull.number)
    if (call === 'getPullRequest') {
      const by = (v: Record<string, unknown>) => (v.author as { login: string }).login
      return {
        ok: {
          pullRequest: {
            url: urlOf(pull.number), codeHost: 'github', number: pull.number, title: pull.title, state: pull.state, branch: 'feat', base: remote.base, conflicts: false, checks,
            reviews: (view.reviews ?? []).map((r, i) => ({ id: `rv_${i}`, author: by(r), state: r.state === 'CHANGES_REQUESTED' ? 'changesRequested' : String(r.state).toLowerCase(), body: r.body, at: r.submittedAt })),
          },
          head,
          comments: (view.comments ?? []).map((c, i) => ({ id: `co_${i}`, author: by(c), body: c.body, at: c.createdAt })),
          threads: (pull.threads ?? []).map((t) => ({ id: t.id, path: t.path, line: t.line, resolved: !!t.resolved, outdated: !!t.outdated, canReply: true, canResolve: true, comments: t.comments.map((c, i) => ({ id: `${t.id}_${i}`, ...c, url: urlOf(pull.number) })) })),
          merge: { how, blocked, methods, method: methods[0], automatic: pull.autoMerge ? { method: pull.autoMerge, by: 'maya' } : undefined, queued: !!pull.queued, position: pull.queued },
        },
      }
    }
    if (typeof args.idempotencyKey !== 'string' || !args.idempotencyKey) return refused(`${call} needs an idempotencyKey.`, 'invalid_request')
    if (call === 'mergePullRequest') {
      if (args.head !== head || args.how !== how) return refused('The pull request changed after you confirmed.', 'pull_request_changed')
      if (!methods.includes(args.method as 'squash')) return refused(`The repository allows only ${methods.join(' and ')}.`, 'merge_blocked')
      if (how === 'automatic') pull.autoMerge = String(args.method)
      else if (how === 'queue') pull.queued = 1
      else pull.state = 'merged'
      return { ok: {} }
    }
    const change = args.change as { kind: string; body?: string; thread?: string }
    const body = change.body?.trim()
    if (body === '') return refused('Write something first.', 'invalid_request')
    if (change.kind === 'comment') pull.view = { ...view, comments: [...(view.comments ?? []), { author: { login: 'you' }, body, createdAt: '2026-12-02T09:00:00Z' }] }
    else if (change.kind === 'stopAutomaticMerge') pull.autoMerge = undefined
    else {
      const thread = pull.threads?.find((one) => one.id === change.thread)
      if (!thread) return refused('The code host has no such thread.', 'code_host_failed')
      if (change.kind === 'reply') thread.comments.push({ author: 'you', body: body!, at: '2026-12-02T09:00:00Z' })
      else thread.resolved = change.kind === 'resolve'
    }
    return { ok: {} }
  }

  /** A command typed into a shell that the agent cannot read, which ends the shell (models/workbench/run.ts). */
  #answer(terminal: string, line: string, { output, code }: { output: string; code: number }): Answer {
    const sub = this.#watched.get(terminal)
    return {
      ok: {},
      then: [
        { sub, event: 'terminalOutput', payload: { terminal, at: 0, data: Buffer.from(`${line.trimStart()}\r\nnexus-begin\r\n${output}\r\n`).toString('base64') } },
        { sub, event: 'terminalExit', payload: { terminal, exitCode: code } },
      ],
    }
  }

  /** `gh` in a one-off terminal: what it prints and how it ends. */
  #gh(remote: Remote, command: string): Answer {
    const { output, code } = this.#ran(remote, command)
    const id = `tm_gh${this.#next++}`
    this.#terminals.set(id, { output, code })
    return { ok: { terminal: { id, kind: 'command', command, state: 'running', title: 'gh', createdAt: new Date(0).toISOString() } } }
  }

  /** `gh api graphql`: the page's one query and its three writes, with the variables each needs. */
  #api(remote: Remote, command: string): { output: string; code: number } {
    const fail = (output: string) => ({ output: `gh: ${output}`, code: 1 })
    const done = (data: unknown) => ({ output: JSON.stringify({ data }), code: 0 })
    const flag = (name: string) => new RegExp(` -[fF] ${name}=([\\w=.-]+)`).exec(command)?.[1]
    const query = / -f query='([^']+)'/.exec(command)?.[1] ?? ''
    if (query.startsWith('query(')) {
      const pull = remote.pulls.find((one) => one.number === Number(flag('number')))
      if (flag('owner') !== 'acme' || flag('name') !== 'website' || !pull) return fail('Could not resolve to a PullRequest.')
      const { methods = ['squash'], auto = false, queue = false, required = [] } = pull.rules ?? {}
      const view = (pull.view ?? {}) as { mergeStateStatus?: string }
      return done({
        repository: {
          mergeCommitAllowed: methods.includes('merge'),
          squashMergeAllowed: methods.includes('squash'),
          rebaseMergeAllowed: methods.includes('rebase'),
          autoMergeAllowed: auto,
          viewerDefaultMergeMethod: (methods[0] ?? 'merge').toUpperCase(),
          pullRequest: {
            headRefOid: headOf(pull.number),
            mergeStateStatus: view.mergeStateStatus ?? 'CLEAN',
            isMergeQueueEnabled: queue,
            isInMergeQueue: !!pull.queued,
            mergeQueueEntry: pull.queued ? { position: pull.queued } : null,
            autoMergeRequest: pull.autoMerge ? { mergeMethod: pull.autoMerge.toUpperCase(), enabledBy: { login: 'maya' } } : null,
            commits: { nodes: [{ commit: { statusCheckRollup: { contexts: { nodes: required.map((name) => ({ __typename: 'CheckRun', name, isRequired: true })) } } } }] },
            reviewThreads: {
              nodes: (pull.threads ?? []).map((t) => ({
                id: t.id,
                path: t.path,
                line: t.line,
                originalLine: t.line,
                isResolved: !!t.resolved,
                isOutdated: !!t.outdated,
                viewerCanReply: true,
                viewerCanResolve: !t.resolved,
                viewerCanUnresolve: !!t.resolved,
                comments: { nodes: t.comments.map((c, i) => ({ id: `${t.id}_${i}`, author: { login: c.author }, body: c.body, createdAt: c.at, url: urlOf(pull.number) })) },
              })),
            },
          },
        },
      })
    }
    const thread = remote.pulls.flatMap((one) => one.threads ?? []).find((one) => one.id === flag('thread'))
    if (!thread) return fail('Could not resolve to a node with the global id.')
    if (query.includes('addPullRequestReviewThreadReply(')) {
      const words = /-f body="\$\(printf %s ([\w+/=]+) \| base64 -d\)"/.exec(command)?.[1]
      if (!words) return fail('Body is required.')
      thread.comments.push({ author: 'you', body: Buffer.from(words, 'base64').toString(), at: '2026-12-02T09:00:00Z' })
    } else if (query.includes('unresolveReviewThread(')) thread.resolved = false
    else if (query.includes('resolveReviewThread(')) thread.resolved = true
    else return fail('Unknown query.')
    return done({})
  }

  #ran(remote: Remote, typed: string): { output: string; code: number } {
    // A typed line quotes its quotes (shared/typedLine.ts).
    const command = typed.replaceAll(`'\\''`, `'`)
    if (/(^| )gh api graphql /.test(command)) return this.#api(remote, command)
    const [, verb, number] = /gh pr (view|merge) (\d+)/.exec(command) ?? []
    const pull = remote.pulls.find((one) => one.number === Number(number))
    let output = `GraphQL: Could not resolve to a PullRequest with the number of ${number}.`
    let code = 1
    if (pull && verb === 'view') {
      code = 0
      output = JSON.stringify({ number: pull.number, title: pull.title, url: urlOf(pull.number), state: pull.state === 'draft' ? 'OPEN' : pull.state.toUpperCase(), isDraft: pull.state === 'draft', body: pull.body ?? '', baseRefName: remote.base, headRefName: 'main', headRefOid: headOf(pull.number), mergeable: 'MERGEABLE', mergeStateStatus: 'CLEAN', statusCheckRollup: [], reviews: [], comments: [], ...pull.view })
    } else if (pull && verb === 'merge' && command.includes('--disable-auto')) {
      pull.autoMerge = undefined
      return { output: `✓ Auto-merge disabled for pull request #${number}`, code: 0 }
    } else if (pull && verb === 'merge') {
      const method = /--(squash|merge|rebase) /.exec(command)?.[1]
      if (!command.includes(`--match-head-commit ${headOf(pull.number)}`)) output = 'GraphQL: Head branch was modified. Review and try the merge again.'
      else if (pull.state !== 'open') output = `X Pull request #${number} is not mergeable.`
      else if (!method || !(pull.rules?.methods ?? ['squash']).includes(method as 'squash')) output = `GraphQL: ${method} merges are not allowed on this repository.`
      else if (command.includes(' --auto')) {
        if (!pull.rules?.auto) output = 'GraphQL: Auto merge is not allowed for this repository'
        else {
          pull.autoMerge = method
          code = 0
          output = `✓ Pull request #${number} will be automatically merged`
        }
      } else if (pull.rules?.queue) {
        pull.queued = 1
        code = 0
        output = `✓ Pull request #${number} will be added to the merge queue`
      } else if (pull.view?.mergeStateStatus === 'BLOCKED') output = 'X Pull request is not mergeable: the base branch policy prohibits the merge.'
      else {
        pull.state = 'merged'
        code = 0
        output = `✓ Merged pull request #${number}`
      }
    }
    return { output, code }
  }

  #watch(id: string, { output, code }: { output: string; code: number }): Answer {
    return {
      ok: { sub: this.#sub++ },
      then: [
        { event: 'terminalOutput', payload: { terminal: id, at: 0, data: Buffer.from(`${output}\r\n`).toString('base64') } },
        { event: 'terminalExit', payload: { terminal: id, exitCode: code } },
      ],
    }
  }
}
