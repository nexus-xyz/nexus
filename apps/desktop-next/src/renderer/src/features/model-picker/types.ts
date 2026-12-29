import type { Choice } from '@shared/nexus-kit/protocol/types'
import type { SessionLogin } from '@shared/rest/sessionLogin'
import type { OwnKey } from '@/models/ownKey'
import type { PickerPlace } from './offers'

export interface Picked {
  agent?: string
  model?: string
  /** '': the model's own. */
  effort?: string
  mode?: string
  fast?: boolean
  /** Who pays from now on. Only with a model of another account or agent. */
  payer?: 'gateway' | 'subscription'
  /** The same, as a start takes it. Undefined: the server does not say that it takes one. */
  provider?: string
  /** The plan account, by the engine's id. Undefined: the server lists none. */
  account?: string
  /** An agent of the person's own was picked: `model` is its id, and this its name. */
  name?: string
}

export interface PickerProps {
  /** Where it runs. Absent: only the models of the agent in use. */
  at?: PickerPlace
  agent: string | null | undefined
  model: string | null | undefined
  effort: string | null | undefined
  mode: string | null | undefined
  /** Who pays now, and with which plan account. */
  provider?: string | null
  account?: string | null
  /** It is open already: not everything can change. */
  session?: boolean
  /** When an open session goes to that account, and what it keeps there. Said before the pick. */
  moving?(account: string): string
  /** The organization's own key can pay for this open session until its plan resets, or does (`until`). `says`: what comes of the pick. */
  ownKey?: OwnKey & { says: string }
  /** The credits of the session's own plan pay past its limit until then: the person said so. */
  creditsUntil?: string
  /** Nexus's own agent can go on with this open session, on credits: what comes of the pick. */
  nexusSays?: string
  /** The plan login that an open cloud session runs on. Undefined: none, and it can get none. */
  login?: SessionLogin
  /** Absent: this model has one speed. */
  fast?: boolean | null
  /** Undefined while the server is asked. */
  choices?: { agent: Choice[]; model: Choice[]; effort: Choice[]; mode: Choice[] }
  /** Why the session cannot go to that agent. */
  refuses?(agent: string): string | undefined
  /** False: the shortcuts are for another picker, such as beside a side chat. */
  main?: boolean
  onPick(change: Picked): void
}
