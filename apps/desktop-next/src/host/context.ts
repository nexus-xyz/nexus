import type { BotsNews } from '@shared/botNews'
import type { AuthState, CloudOff } from '@shared/contract'
import type { Auth } from './auth'
import type { Documents } from './code/documents'
import type { Engine } from './code/place'
import type { installedLatex } from './latex/installed'
import type { LocalService } from './local'
import type { LocalTurns } from './localBots/turns'
import type { Plans } from './plans'
import type { Remote } from './remote'

/** What every host handler can reach. Built once in index.ts when main sends the config. */
export interface HostContext {
  latex: ReturnType<typeof installedLatex>
  auth: Auth
  local: LocalService
  /** The person's plans on cloud machines. */
  plans: Plans
  /** The turns of the person's local bots, which run here. */
  bots: LocalTurns
  /** Remote control of this computer from the person's other devices. */
  remote: Remote
  /** The folders of this computer, and the files that language servers have open. */
  code: { engine: Engine; documents: Documents }
  /** `checking` until the stored sign-in has been read. */
  authState(): AuthState
  /** Whether Gateway said that it has the core protocol switched off. */
  cloudOff(): CloudOff
  /** Somebody looks at a window, or it was hidden: the cloud is read on, or not (src/shared/cloud-read). */
  cloudLooked(looks: boolean): void
  /** The person looks at a session of this computer. */
  sessionOpened(session: string): void
  /** The person's bots as the host watches them (src/shared/botWatch.ts). */
  botNews(): BotsNews
}
