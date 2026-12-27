import type { LocalView } from '@shared/contract'

const turn = { kind: 'turn', session: 'a', title: 'Fix the login redirect' }
/** For the pictures: an update that waits, and a store that does not open. */
export const updateSample = (wanted: string): Partial<LocalView> =>
  ({
    turn: { update: { waitsFor: [turn] } },
    terminals: { update: { waitsFor: [{ kind: 'terminal' }] } },
    elsewhere: { update: { waitsFor: [{ kind: 'unknown', elsewhere: true }] } },
    old: { state: 'update-waits' as const, update: { waitsFor: [turn, { kind: 'question', session: 'b', title: 'Plan the next release' }] } },
    store: { storeBroken: true },
  })[wanted] ?? {}
