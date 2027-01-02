import type { BotsApi, HostStateApi, LocalApi, OwnMethod } from '@shared/contract'
import { history, readDesktopData } from '../desktopData'
import { goneFolder, localAgents, projectFolders, readFolder, searchMessages } from '../folder'
import { answerStart, startRequests } from '../startRequests'
import { gatewayUrl } from '../settings'
import { authHandlers } from './auth'
import { codeHandlers } from './code'
import { latexHandlers } from './latex'
import { planHandlers } from './plans'
import { projectHandlers } from './project'
import { remoteHandlers } from './remote'
import { secretsHandlers } from './secrets'
import type { Handlers } from './types'

const hostHandlers: Handlers<keyof HostStateApi | keyof LocalApi | keyof BotsApi> = {
  'host.state': (_params, { authState, local, cloudOff }) => ({ auth: authState(), local: local.view, gateway: gatewayUrl(), cloudOff: cloudOff() }),
  'host.bots': (_params, { botNews }) => botNews(),
  'host.looked': ({ looks }, { cloudLooked }) => cloudLooked(looks),
  'local.retry': (_params, { local }) => local.start(),
  'local.opened': ({ session }, { sessionOpened }) => sessionOpened(session),
  'local.updateNow': (_params, { local }) => local.updateNow(),
  'local.liveRuns': (_params, { local }) => local.liveRuns(),
  'local.search': ({ query }, { local }) => searchMessages((call, args) => local.v1(call, args), query),
  'local.botTurns': ({ bot }, { bots }) => bots.turnsOf(bot),
  'local.agents': (_params, { local }) => localAgents((call, args) => local.v1(call, args)),
  'local.projectFolders': (_params, { local }) => projectFolders((call, args) => local.v1(call, args)),
  'local.desktopData': () => readDesktopData(),
  'local.history': () => history(),
  'local.startRequests': ({ session }, { local }) => startRequests((call, args) => local.v1(call, args), session),
  'local.answerStart': ({ session, request, choice, remember }, { local }) => answerStart((call, args) => local.v1(call, args), session, request, choice, remember),
  'local.folder': ({ project }, { local }) => readFolder((call, args) => local.v1(call, args), project),
  'local.folderGone': ({ project }, { local }) => goneFolder((call, args) => local.v1(call, args), project),
  'local.trustFolder': async ({ project, trusted }, { local }) => void (await local.v1('wb_project_claude_trust_set', { projectId: project, trusted })),
  'local.shareMemory': async ({ project, sharing }, { local }) => void (await local.v1('wb_project_memory_sharing_set', { projectId: project, sharing })),
  'local.forgetSites': async (_params, { local }) => void (await local.v1('wb_browser_sites_forget', {})),
}

/** What the host answers by itself. Gateway's REST calls are in src/shared/rest. */
export const ownHandlers: Handlers<OwnMethod> = { ...hostHandlers, ...authHandlers, ...codeHandlers, ...latexHandlers, ...planHandlers, ...projectHandlers, ...remoteHandlers, ...secretsHandlers }
