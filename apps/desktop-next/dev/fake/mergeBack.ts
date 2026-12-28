// A session with no parent on a branch of its own, and `finishSession` `merge` for it, with the refusals of a real
// engine (nexus-workbench `linked/merge_back.rs`). The engine's fake has no conflict and no world that starts with
// such a branch.

import type { Answer } from './git'
import type { Ask } from './rewind'

/** The branch of one session, as `World.branches` gives it. */
export interface OwnBranch {
  branch: string
  base: string
  /** Its commits that the base does not have. */
  ahead: number
  /** The files that conflict with the base. */
  conflicts?: string[]
  /** Its cloud machine is from before the merge, though its server offers it. */
  older?: boolean
}

const refused = (message: string): Answer => ({ error: { type: 'invalid_request_error', code: 'invalid_request', message } })

export class MergeBack {
  constructor(
    private readonly branches: Record<string, OwnBranch>,
    private readonly notice: (session: string, text: string) => Promise<void>,
  ) {}

  answer(call: string, args: Record<string, unknown>, ask: Ask): Promise<Answer> | undefined {
    const own = this.branches[args.session as string]
    if (!own) return
    if (call === 'getSessionGit' || call === 'runSessionGit') return this.#git(call, args, own, ask)
    if (call === 'finishSession' && args.how === 'merge') return this.#merge(String(args.session), own, ask)
  }

  async #git(call: string, args: Record<string, unknown>, own: OwnBranch, ask: Ask): Promise<Answer> {
    const real = await ask(call, args)
    if (real.error) return real as Answer
    if ((args.action as { kind?: string } | undefined)?.kind === 'commit') own.ahead += 1
    return { ok: { ...(real.ok as object), branch: own.branch, branches: [], base: { name: own.base, ahead: own.ahead, behind: 0 }, baseBranch: own.base } }
  }

  async #merge(session: string, own: OwnBranch, ask: Ask): Promise<Answer> {
    if (own.older) return { error: { type: 'invalid_request_error', code: 'unknown_call', message: "This session's machine is older, and does not do this yet." } }
    const { row } = ((await ask('getSession', { session })).ok ?? {}) as { row?: { busy?: boolean } }
    if (row?.busy) return refused('The agent is still working. Wait for its turn to end, or stop it, then merge.')
    const git = (await ask('getSessionGit', { session })).ok as { uncommitted?: { files?: number } }
    if (git.uncommitted?.files) return refused(`The session left work it did not commit in ${git.uncommitted.files} files.`)
    const { branch, base: into } = own
    if (own.conflicts) return { ok: { merge: { kind: 'conflict', branch, into, paths: own.conflicts } } }
    if (!own.ahead) return { ok: { merge: { kind: 'upToDate', branch, into } } }
    own.ahead = 0
    await this.notice(session, `Merged ${branch} into ${into} on this computer.`)
    return { ok: { merge: { kind: 'merged', branch, into, commit: '8c1f0d2a9b7e4f31c6a5d8e2b0f4719a3c5e6d21' } } }
  }
}
