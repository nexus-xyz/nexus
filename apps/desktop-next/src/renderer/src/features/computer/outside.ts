import { type Change, useEngineSettings, useOffered } from '@/models/engineSettings'
import { useDesktopData } from './data'

/** What the row says. The engine keeps it, so another app's change shows here too. */
export const OUTSIDE_HINT = 'Any program you run on this computer, such as the nexus CLI or a script, can then list, start, message and stop your sessions.'

/**
 * Whether other programs reach the sessions on this computer, and whether the person can change it here. Only an engine
 * that says what it keeps (`outsideAccess` in its settings) applies the switch. Before, the settings file says it.
 */
export function outsideAccessOf(offered: boolean | undefined, kept: object | undefined, file: { outsideAccess: boolean } | undefined): { on?: boolean; canChange: boolean } {
  if (offered && kept && 'outsideAccess' in kept && typeof kept.outsideAccess === 'boolean') return { on: kept.outsideAccess, canChange: true }
  return { on: file?.outsideAccess, canChange: false }
}

/** The engine's change for the switch. The kit's copy names `outsideAccess` after its next `npm run core:sync`. */
export function outsideChange(on: boolean): Change {
  const change: Change & { outsideAccess: boolean } = { outsideAccess: on }
  return change
}

export function useOutsideAccess() {
  return outsideAccessOf(useOffered('engineSettings'), useEngineSettings().data, useDesktopData().data)
}
