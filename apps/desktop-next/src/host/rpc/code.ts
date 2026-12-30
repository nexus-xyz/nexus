import type { CodeApi, HostEventName, HostEvents } from '@shared/contract'
import { restHandlers } from '@shared/rest'
import type { AgentAccess } from '@shared/rest/agents'
import { blame } from '../code/blame'
import { checkCodex, suggest, troubleOf } from '../code/codex'
import { Documents } from '../code/documents'
import { type Engine, fileIn, folderOf } from '../code/place'
import type { HostContext } from '../context'
import { projectFolders, readFolder } from '../folder'
import type { LocalService } from '../local'
import type { Handlers } from './types'

const MARK = 'project:'

export function codeOf(local: LocalService, push: <E extends HostEventName>(event: E, payload: HostEvents[E]) => void): HostContext['code'] {
  const engine: Engine = {
    sessionFolder: async (session) => (await local.ask('getSessionGit', { session })).folder ?? undefined,
    projectFolders: () => projectFolders((call, args) => local.v1(call, args)),
    trusted: async (place) => {
      const project = place.startsWith(MARK) ? place.slice(MARK.length) : (await local.ask('getSession', { session: place })).row.project
      return project ? (await readFolder((call, args) => local.v1(call, args), project)).trusted : null
    },
  }
  return { engine, documents: new Documents(engine, { problems: (doc, version, problems) => push('code.problems', { doc, version, problems }), gone: (docs) => push('code.gone', { docs }) }) }
}

/** Nearby code, as the desktop app sends it: 4 KiB before the cursor and 1 KiB after it. In characters, so never more than this. */
const [BEFORE, AFTER] = [4_096, 1_024]

export const codeHandlers: Handlers<keyof CodeApi> = {
  'code.suggestCheck': async (_params, { auth }) => {
    // The organization says whether its people may use plans of their own.
    const access = await Promise.resolve(restHandlers['agents.access']!(undefined, auth.gateway)).catch(() => undefined)
    if (!access) return 'policy-unknown'
    if (!(access as AgentAccess).plansAllowed) return 'policy'
    return checkCodex().then(() => null, troubleOf)
  },
  'code.suggest': ({ language, prefix, suffix }) =>
    suggest(JSON.stringify({ language: String(language).slice(0, 40), prefix: String(prefix).slice(-BEFORE), suffix: String(suffix).slice(0, AFTER) })).then((text) => ({ text }), (error) => ({ problem: troubleOf(error) })),
  'code.blame': async ({ place, path }, { code }) => blame(await fileIn(await folderOf(code.engine, place), path)),
  'code.open': (params, { code }) => code.documents.open(params),
  'code.change': (params, { code }) => code.documents.change(params),
  'code.saved': (params, { code }) => code.documents.saved(params),
  'code.close': (params, { code }) => code.documents.close(params),
  'code.keep': (params, { code }) => code.documents.keep(params),
  'code.hover': (params, { code }) => code.documents.hover(params),
  'code.definition': (params, { code }) => code.documents.definition(params),
  'code.complete': (params, { code }) => code.documents.complete(params),
  'code.format': (params, { code }) => code.documents.format(params),
}
