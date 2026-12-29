// Plays the Rust crate's fixtures, so both apps show the same thing. The short form is the one tests/sidebar.rs draws.
import { readFileSync } from 'node:fs'
import { describe, expect, it, test } from 'vitest'
import type { Project, SessionRow } from '../nexus-kit/protocol/types'
import {
  type Arrangement, DEFAULT_SECTION, eventNote, emptyArrangement, follow, limitBar, limitText, moves, parseReplyStreaming,
  REPLY_STREAMING, type ReplyStreaming, resetsOn, resetsSoon, Reveal, sessionSettings, sessionStatus, SessionView, type Sidebar, type SidebarGroup,
  sidebarOf, type SidebarRow,
} from '.'

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const fixture = (name: string): any => JSON.parse(readFileSync(new URL(`./fixtures/${name}.json`, import.meta.url), 'utf8'))

const session = (given: Partial<SessionRow>) =>
  ({
    kind: 'code', title: given.id, state: 'running', busy: false, openPrompts: 0, queued: 0, where: { kind: 'cloud' }, org: null,
    project: 'p', agent: 'claude', model: null, parent: null, archived: false, ...given,
  }) as SessionRow
const arrangement = (given: Partial<Arrangement> = {}): Arrangement => ({ ...emptyArrangement(), ...given })

/** Only the fields that say something. */
const short = (all: Record<string, [boolean, unknown]>) =>
  Object.fromEntries(Object.entries(all).flatMap(([key, [says, value]]) => (says ? [[key, value]] : [])))

const drawnRow = (row: SidebarRow) =>
  short({
    id: [true, row.id],
    kind: [row.kind !== 'code', row.kind],
    title: [row.title.startsWith('New '), row.title],
    name: [row.name !== undefined, row.name],
    keepsName: [row.keepsName, true],
    depth: [row.depth > 0, row.depth],
    mark: [row.mark !== 'idle', row.mark],
    state: [row.state !== undefined, row.state],
    open: [row.open, true],
    pinned: [row.pinned, true],
    keepsListing: [row.keepsListing, true],
    from: [row.from !== undefined, row.from],
    folded: [row.folded, true],
    children: [row.family.children > 0, row.family.children],
    needsYouBelow: [row.family.needsYouBelow, true],
  })
const drawnGroup = (group: SidebarGroup) =>
  short({
    key: [true, group.key],
    rows: [true, group.rows.map(drawnRow)],
    name: [group.id === DEFAULT_SECTION, group.name],
    pinned: [group.pinned, true],
    folded: [group.folded, true],
    mark: [group.mark !== undefined, group.mark],
    hidden: [group.hidden > 0, group.hidden],
  })
const drawn = (sidebar: Sidebar) =>
  short({
    groups: [true, sidebar.groups.map(drawnGroup)],
    snoozed: [sidebar.snoozed.length > 0, sidebar.snoozed.map(drawnRow)],
    settled: [sidebar.settled.length > 0, sidebar.settled.map(drawnRow)],
    archived: [sidebar.archived.length > 0, sidebar.archived.map(drawnRow)],
    needsYou: [sidebar.needsYou > 0, sidebar.needsYou],
  })

/** The fixtures say “Needs you”, as the older app does. This one says “Needs input” (docs/WORDS.md). */
const plain = <T>(wanted: T): T => JSON.parse(JSON.stringify(wanted).replaceAll('"Needs you"', '"Needs input"')) as T

for (const file of ['order', 'limit', 'families', 'sections', 'state', 'aside', 'listing', 'search']) {
  describe(`sidebar: ${file}`, () => {
    for (const one of fixture(`sidebar/${file}`).cases) {
      it(one.name, () => {
        const sidebar = sidebarOf({
          sessions: one.sessions.map(session),
          projects: one.projects.map((project: Project) => ({ ...project, org: null })),
          arrangement: arrangement(one.arrangement),
          open: one.open,
          query: one.query ?? '',
          now: one.now ?? 0,
        })
        expect(drawn(sidebar)).toEqual(plain(one.expect))
      })
    }
  })
}

describe('sidebar: what a device kept moves to its session', () => {
  for (const one of fixture('sidebar/moves')) {
    it(one.name, () => {
      const kept = arrangement(one.arrangement)
      expect(moves(kept, one.sessions.map(session), one.now)).toEqual(one.moves)
      const after = one.after.map(session)
      const left = follow(kept, after)
      expect(left).toEqual(arrangement(one.left))
      expect(follow(left, after)).toBe(left)
    })
  }
})

describe('the usage limit', () => {
  const { now, cases } = fixture('limit')
  for (const { name, row, when, expect: wanted } of cases) {
    it(name, () => {
      const bar = limitBar({ state: 'running', archived: false, busy: false, openPrompts: 0, ...row })
      expect(bar ? { text: limitText(bar, when ?? ''), atReset: bar.atReset ?? null } : null).toEqual(wanted)
      if (when) expect(resetsOn(Date.parse(row.limited.resetsAt), now, 'UTC')).toBe(when)
      if (when) expect(resetsSoon(Date.parse(row.limited.resetsAt), now, 'UTC')).toBe(when.replace('today ', ''))
    })
  }
})

describe('a session', () => {
  for (const { name, mode, steps } of fixture('session/streaming').cases) {
    test(name, () => {
      const view = new SessionView()
      const events: { seq: number; event: never }[] = []
      let partials: { id: string; text: string }[] = []
      for (const step of steps) {
        for (const event of step.events ?? []) events.push({ seq: events.length + 1, event: event as never })
        partials = step.partials ?? partials
        if (step.partials || step.events) view.update({ events, partials, prompts: 0 }, parseReplyStreaming(mode)!, step.at)
        if (step.stop) view.stop(step.at)
        expect(view.streaming(step.at), `at ${step.at}`).toEqual(step.expect)
      }
    })
  }
  const words = fixture('session/words')
  for (const { name, expect: wanted, ...given } of words.status) {
    test(name, () => expect(sessionStatus({ events: [], partials: [], prompts: 0, ...given }) ?? null).toEqual(wanted))
  }
  for (const { name, event, note } of words.events) {
    test(name, () => expect(eventNote(event, (kind) => kind !== 'hologram') ?? null).toBe(note))
  }
  for (const { name, row, expect: wanted } of fixture('session/settings').cases) {
    test(name, () => expect(sessionSettings(row)).toEqual(wanted))
  }
})

describe('how a streamed reply shows', () => {
  const { cases } = fixture('reply-reveal')
  for (const mode of REPLY_STREAMING as readonly ReplyStreaming[]) {
    for (const { name, steps } of cases) {
      it(`${mode}: ${name}`, () => {
        const reveal = new Reveal()
        let text = ''
        for (const step of steps) {
          text = (step.text ?? text) + (step.add ?? '')
          if (step.add !== undefined || step.text !== undefined) reveal.push(mode, text, step.at)
          if (step.end) reveal.end(step.at)
          const shown = reveal.view(step.at)
          expect([shown.text, shown.wakeAt], `at ${step.at} ms`).toEqual(step[mode])
        }
      })
    }
  }
})
