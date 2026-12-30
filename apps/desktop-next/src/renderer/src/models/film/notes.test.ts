import React, { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { beforeEach, expect, it, vi } from 'vitest'
import type { AuthState, FilmState } from '@shared/contract'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import type { FilmNote, NoteTarget } from './notes'
import type { Enqueue } from './notesSend'

const disk = new Map<string, string>()
const snapshots: Map<string, string>[] = []
const wire = vi.hoisted(() => ({
  requests: [] as { text: string; idempotencyKey: string }[],
  share: vi.fn(async (ids: string[]): Promise<(string | null)[]> => ids.map((id) => '.nexus/video/notes/' + id + '.png')),
  drops: [] as string[][],
  fail: false,
  allow: true,
  room: Infinity,
  reads: 0,
  capture: true,
  flush: true,
  readOnlyOutbox: false,
}))
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: {} }),
  call: async (method: string, args: { notes: string[] }) => {
    if (method === 'app.keepStorage' && !wire.flush) throw new Error('Storage unavailable')
    if (method === 'app.info') return { localSaving: wire.allow }
    if (method === 'app.film.keepPicture' && wire.capture) return '.nexus/video/notes/' + (args as unknown as { note: string }).note + '.png'
    if (method === 'app.film.sharePictures') return wire.share(args.notes)
    if (method === 'app.film.dropPictures') wire.drops.push(args.notes)
    return null
  },
}))
vi.mock('@/services/core', () => ({
  reconnectCore: () => {},
  newKey: () => crypto.randomUUID(),
  core: () => ({
    hello: () => ({ features: ['messageDelivery'] }),
    statusChanges: () => () => {},
    request: async (name: string, args: { text: string; idempotencyKey: string }) => {
      if (name === 'sendSessionMessage') wire.requests.push(args)
      if (wire.fail) throw new CallError('refused', 'Unavailable')
      return { turn: 't1', queued: false }
    },
  }),
}))
vi.mock('../sessions/lists', () => ({ knownSession: () => ({ server: 'local', row: { state: 'running', where: { kind: 'local' } } }) }))
vi.mock('../sessions/sidebar', () => ({ sessionOf: () => 's' }))
vi.mock('../sessions/live', () => ({ lastSeen: () => 10, liveNow: () => undefined }))

const account = (user: string): AuthState => ({
  status: 'signed-in', account: { gateway: 'example', user, org: 'org', orgName: null, userName: null, email: null },
})
const target: NoteTarget = { revision: '12345678', composition: 'Sample', from: 30, to: null, fps: 30, area: null, element: null }

async function open() {
  vi.resetModules()
  const { setAuth } = await import('../account')
  const notes = await import('./notes')
  const writing = await import('./notesWrite')
  const sending = await import('./notesSend')
  const progress = await import('./notesProgress')
  const { useFilms } = await import('./store')
  const box = await import('../sessions/outbox')
  const { flushKept } = await import('../kept')
  setAuth(account('one'))
  notes.useCanSendNote.setState({ s: true })
  await Promise.resolve()
  function send(_text: string, enqueue: Enqueue) {
    return enqueue()
  }
  return { ...notes, ...writing, ...sending, ...progress, ...box, useFilms, setAuth, send, flushKept }
}

beforeEach(() => {
  disk.clear()
  snapshots.length = 0
  wire.requests = []
  wire.drops = []
  wire.fail = false
  wire.allow = true
  wire.room = Infinity
  wire.reads = 0
  wire.capture = true
  wire.flush = true
  wire.readOnlyOutbox = false
  wire.share.mockClear()
  vi.stubGlobal('window', { addEventListener: () => {} })
  vi.stubGlobal('localStorage', {
    get length() { return disk.size },
    key: (i: number) => {
      wire.reads++
      return [...disk.keys()][i] ?? null
    },
    getItem: (key: string) => disk.get(key) ?? null,
    setItem: (key: string, value: string) => {
      if (wire.readOnlyOutbox && key.includes('/unsent/')) throw new Error('Storage unavailable')
      const growth = key.length + value.length - (disk.has(key) ? key.length + disk.get(key)!.length : 0)
      if (growth > wire.room) throw new Error('Quota exceeded')
      wire.room -= growth
      disk.set(key, value)
      if (key.includes('/filmSending/') || key.includes('/unsent/')) snapshots.push(new Map(disk))
    },
    removeItem: (key: string) => disk.delete(key),
  })
  let free = Promise.resolve()
  vi.stubGlobal('navigator', { locks: { request: (_: string, work: () => Promise<boolean>) => {
    const result = free.then(work)
    free = result.then(() => {}, () => {})
    return result
  } } })
})

it('sends exactly the captured notes before the message and keeps later notes and other sessions', async () => {
  const view = await open()
  const one = await view.addNote('s', target, 'first')
  await view.addNote('else', target, 'another')
  const two = await view.addNote('s', target, 'second')
  const sent = await view.sendNotes('s', [one, two], 'body', async (text, enqueue) => {
    await view.addNote('s', target, 'added during upload')
    return view.send(text, enqueue)
  })
  expect(sent).toBe(true)
  expect(wire.requests[0]!.text).toBe([one, two].map(({ id, text }) =>
    'On the video `Sample` at 0:01.0 (frame 30):\nPicture: .nexus/video/notes/' + id + '.png\n\n' + text).join('\n\n') + '\n\nbody')
  expect(wire.drops).toEqual([[one.id, two.id]])
  expect(view.waitingNotes('s').map((note) => note.text)).toEqual(['added during upload'])
  expect(view.waitingNotes('else')[0]?.text).toBe('another')
})

it('keeps a declined send and a failed share across reload, then sends just one note', async () => {
  const first = await open()
  const note = await first.addNote('s', target, 'one')
  expect(await first.sendNotes('s', [note], '', () => false)).toBe(false)
  wire.share.mockRejectedValueOnce(new Error('unavailable'))
  await expect(first.sendNoteNow('s', note)).rejects.toThrow()
  expect(wire.drops).toEqual([])
  const next = await open()
  expect(next.waitingNotes('s')[0]?.id).toBe(note.id)
  const other = await next.addNote('s', target, 'two')
  expect(await next.sendNoteNow('s', note)).toBe(true)
  expect(next.waitingNotes('s').map(({ id }) => id)).toEqual([other.id])
  expect(wire.requests.map(({ text }) => text.endsWith('\n\none'))).toEqual([true])
})

it('lets only one of two windows publish and send a note even before storage events arrive', async () => {
  const first = await open()
  const one = await first.addNote('s', target, 'one')
  const second = await open()
  const results = await Promise.all([first.sendNoteNow('s', one), second.sendNoteNow('s', one)])
  expect(results.sort()).toEqual([false, true])
  expect(wire.requests).toHaveLength(1)
  expect(wire.share).toHaveBeenCalledOnce()
  expect((await open()).waitingNotes('s')).toEqual([])
})

it('leaves a failed delivery with Retry in the outbox across reload, without another chip', async () => {
  const first = await open()
  wire.fail = true
  const one = await first.addNote('s', target, 'retry this')
  await first.sendNoteNow('s', one)
  await vi.waitFor(() => expect(first.unsentOf('s')[0]?.[1].state).toBe('failed'))
  first.flushKept()
  const next = await open()
  expect(next.waitingNotes('s')).toEqual([])
  const [id, entry] = next.unsentOf('s')[0]!
  expect(entry.text).toContain('retry this')
  wire.fail = false
  next.retryMessage(id)
  await vi.waitFor(() => expect(wire.requests).toHaveLength(2))
  expect(wire.requests[1]?.text).toBe(wire.requests[0]?.text)
  expect(wire.share).toHaveBeenCalledOnce()
})

it('isolates accounts even across a delayed share', async () => {
  const view = await open()
  const one = await view.addNote('s', target, 'private')
  wire.share.mockImplementationOnce(async () => {
    view.setAuth(account('two'))
    return ['image']
  })
  expect(await view.sendNoteNow('s', one)).toBe(false)
  expect(wire.requests).toEqual([])
  expect(view.waitingNotes('s')).toEqual([])
  view.setAuth(account('one'))
  expect(view.waitingNotes('s')[0]?.text).toBe('private')
})

it('does not acknowledge a draft when local saving is disabled', async () => {
  wire.allow = false
  const view = await open()
  await expect(view.addNote('s', target, 'private')).rejects.toThrow()
  expect(view.waitingNotes('s')).toEqual([])
})

it('requires the delivered message, its turn end and another live revision of the same film', async () => {
  const view = await open()
  const note = await view.addNote('s', target, 'one')
  await view.sendNoteNow('s', note)
  const notes = [{ ...note, state: 'sent' as const }]
  const message = { kind: 'user' as const, seq: 11, key: 'user:11', text: wire.requests[0]!.text, images: [] }
  const end = { kind: 'end' as const, key: 'end:t1', seq: 12, status: 'completed' }
  const film = { session: 's', revision: 'bbbbbbbb', open: { id: 'Sample' } } as FilmState
  view.seeTurns('s', notes, [{ ...message, seq: 9 }, end, message])
  view.seeRevision(notes, film)
  expect(view.finished.getState()[note.id]).toBeUndefined()
  view.seeTurns('s', notes, [message, end], new Map([['Sample', target.revision]]))
  view.seeRevision(notes, { ...film, revision: target.revision })
  view.seeRevision(notes, { ...film, showing: 'old', revision: 'cccccccc' })
  view.seeRevision(notes, { ...film, session: 'other', revision: 'cccccccc' })
  expect(view.finished.getState()[note.id]).toBeUndefined()
  view.seeRevision(notes, { ...film, revision: 'cccccccc' })
  expect(view.finished.getState()[note.id]).toBeDefined()
})

it('counts an edit made during the turn as soon as the turn ends', async () => {
  const view = await open()
  const note = await view.addNote('s', target, 'one')
  await view.sendNoteNow('s', note)
  view.seeTurns('s', [{ ...note, state: 'sent' }], [
    { kind: 'user', seq: 11, key: 'user:11', text: wire.requests[0]!.text, images: [] },
    { kind: 'end', key: 'end:t1', seq: 12, status: 'completed' },
  ], new Map([['Sample', 'bbbbbbbb']]))
  expect(view.finished.getState()[note.id]).toBeDefined()
})

it('saves half-written words once, and gives them back if that fails', async () => {
  const view = await open()
  view.startNote('s', target)
  const write = (text: string) => view.useWritingNote.setState({ s: { ...view.useWritingNote.getState().s!, text } })
  expect(await view.saveWriting('s')).toBeNull()
  write('slower')
  const [first, again] = [view.saveWriting('s'), view.saveWriting('s')]
  view.startNote('s', { ...target, from: 60 })
  expect(view.useWritingNote.getState().s?.text).toBe('')
  expect(await again).toBeNull()
  expect(await first).toMatchObject({ text: 'slower', from: 30 })
  expect(view.waitingNotes('s')).toHaveLength(1)
  write('and louder')
  wire.room = 0
  await expect(view.saveWriting('s')).rejects.toThrow()
  expect(view.useWritingNote.getState().s).toMatchObject({ text: 'and louder', from: 60 })
})

it.each([0, 1])('recovers a renderer stopped during outbox handoff after write %i', async (at) => {
  const first = await open()
  const note = await first.addNote('s', target, 'once')
  await first.sendNoteNow('s', note)
  const snapshot = snapshots[at]!
  disk.clear()
  for (const [key, value] of snapshot) disk.set(key, value)
  const next = await open()
  if (at === 0) {
    expect(next.waitingNotes('s').map(({ id }) => id)).toEqual([note.id])
    expect(next.unsentOf('s')).toEqual([])
  } else {
    await vi.waitFor(() => expect(wire.requests).toHaveLength(2))
    expect(next.waitingNotes('s')).toEqual([])
    expect(wire.requests[1]?.idempotencyKey).toBe(wire.requests[0]?.idempotencyKey)
  }
})

it('keeps a note private while the composer is blocked', async () => {
  const view = await open()
  const one = await view.addNote('s', target, 'private')
  view.useCanSendNote.setState({ s: false })
  expect(await view.sendNoteNow('s', one)).toBe(false)
  expect(wire.share).not.toHaveBeenCalled()
  expect(view.waitingNotes('s')).toHaveLength(1)
})

it('keeps the exact words after clicking outside while replacing the entire target for this session', async () => {
  const view = await open()
  view.startNote('s', { ...target, scene: 'Old scene', version: 3 })
  const words = '  Hold this title\nfor longer '
  view.useWritingNote.setState({ s: { ...view.useWritingNote.getState().s!, text: words } })
  view.startNote('other', target)
  expect(view.useWritingNote.getState().other?.text).toBe('')
  const next = { ...target, revision: 'bbbbbbbb', composition: 'Second', from: 180, to: 220, area: { x: 0, y: 0, width: 0.2, height: 0.5 } }
  view.startNote('s', next)
  expect(view.useWritingNote.getState().s).toEqual({ ...next, text: words, id: expect.any(String) })
  view.setAuth(account('two'))
  view.startNote('s', target)
  expect(view.useWritingNote.getState().s?.text).toBe('')
})

function markers(view: Awaited<ReturnType<typeof open>>) {
  const read = React.useSyncExternalStore
  const snapshot = vi.spyOn(React, 'useSyncExternalStore').mockImplementation((subscribe, current) => read(subscribe, current, current))
  let notes: FilmNote[] = []
  function Timeline() {
    notes = view.useFilmNotes('s')
    return null
  }
  try {
    renderToStaticMarkup(createElement(Timeline))
    return notes
  } finally {
    snapshot.mockRestore()
  }
}

it('keeps sent and done markers across reload and waits for a build after the delivered turn', async () => {
  const first = await open()
  const note = await first.addNote('s', target, 'hold')
  await first.sendNoteNow('s', note)
  const view = await open()
  const notes = markers(view)
  expect(notes).toMatchObject([{ id: note.id, state: 'sent', revision: target.revision }])

  // The film was already open when the composer mounted. A status push can repeat that build.
  const film = { session: 's', revision: target.revision, open: { id: 'Sample' } } as FilmState
  view.useFilms.setState({ s: film })
  view.seeTurns('s', notes, [
    { kind: 'user', seq: 11, key: 'user:11', text: wire.requests[0]!.text, images: [] },
    { kind: 'end', key: 'end:t1', seq: 12, status: 'completed' },
  ])
  view.seeRevision(notes, film)
  expect(markers(view)[0]?.state).toBe('sent')
  view.seeRevision(notes, { ...film, revision: 'bbbbbbbb' })
  expect(markers(await open())).toMatchObject([{ id: note.id, state: 'done', revision: target.revision }])
})

it('never counts a rebuild of the same files, a failed build or a progress update', async () => {
  const view = await open()
  const note = await view.addNote('s', target, 'hold')
  await view.sendNoteNow('s', note)
  const notes = markers(view)
  const film = { session: 's', revision: target.revision, open: { id: 'Sample' } } as FilmState
  view.seeTurns('s', notes, [
    { kind: 'user', seq: 11, key: 'user:11', text: wire.requests[0]!.text, images: [] },
    { kind: 'end', key: 'end:t1', seq: 12, status: 'completed' },
  ])
  const building = { ...film, building: true }
  view.seeRevision(notes, building)
  view.seeRevision(notes, { ...film, revision: 'bbbbbbbb', problem: { kind: 'build', at: null, text: 'Failed' } })
  view.seeRevision(notes, film)
  expect(markers(view)[0]?.state).toBe('sent')
  view.seeRevision(notes, { ...film, revision: 'bbbbbbbb' })
  expect(markers(view)[0]?.state).toBe('done')
})

it.each([
  { problem: { kind: 'run' as const, at: null, text: 'Failed' } },
  { building: true },
  { none: { why: 'untrusted' as const } },
])('keeps a note sent when the turn ends over a film that does not work: %o', async (broken) => {
  const view = await open()
  const note = await view.addNote('s', target, 'hold')
  await view.sendNoteNow('s', note)
  const notes = markers(view)
  view.useFilms.setState({ s: { session: 's', revision: 'bbbbbbbb', open: { id: 'Sample' }, ...broken } as unknown as FilmState })
  view.seeTurns('s', notes, [
    { kind: 'user', seq: 11, key: 'user:11', text: wire.requests[0]!.text, images: [] },
    { kind: 'end', key: 'end:t1', seq: 12, status: 'completed' },
  ])
  expect(markers(view)[0]?.state).toBe('sent')
})

it('does not mistake leaving an old version or a later status push for a build', async () => {
  const view = await open()
  const note = await view.addNote('s', { ...target, version: 1 }, 'hold')
  await view.sendNoteNow('s', note)
  const notes = markers(view)
  const old = { session: 's', revision: target.revision, showing: 'old', open: { id: 'Sample' } } as FilmState
  view.useFilms.setState({ s: old })
  view.seeTurns('s', notes, [
    { kind: 'user', seq: 11, key: 'user:11', text: wire.requests[0]!.text, images: [] },
    { kind: 'end', key: 'end:t1', seq: 12, status: 'completed' },
  ])
  const live = { ...old, showing: null, revision: 'bbbbbbbb' }
  view.seeRevision(notes, live)
  view.seeRevision(notes, { ...live })
  expect(markers(view)[0]?.state).toBe('sent')
  view.seeRevision(notes, { ...live, revision: 'cccccccc' })
  expect(markers(view)[0]?.state).toBe('done')
})

it('keeps the draft, note and private picture when the receipt fits but the message does not', async () => {
  const view = await open()
  const drafts = await import('../drafts')
  const body = 'body'.repeat(1000)
  const note = await view.addNote('s', target, 'saved')
  drafts.keepDraft('s', body)
  view.flushKept()
  wire.room = 650
  wire.fail = true
  const sent = await view.sendNotes('s', [note], body, view.send).catch(() => false)
  if (sent) drafts.takeSent('s', body)
  view.flushKept()
  expect(sent).toBe(false)
  expect(wire.requests).toEqual([])
  expect(wire.share).not.toHaveBeenCalled()
  expect(wire.drops).toEqual([])
  expect(view.unsentOf('s')).toEqual([])
  wire.room = Infinity
  const next = await open()
  expect(next.waitingNotes('s')).toMatchObject([{ id: note.id }])
  expect((await import('../drafts')).readDraft('s')).toBe(body)
  expect(next.unsentOf('s')).toEqual([])
})

it('does not publish before the composer accepts connection and upload', async () => {
  const view = await open()
  const note = await view.addNote('s', target, 'private')
  expect(await view.sendNotes('s', [note], '', async () => false)).toBe(false)
  expect(wire.share).not.toHaveBeenCalled()
  expect(wire.drops).toEqual([])
  expect(wire.requests).toEqual([])
})

it('keeps a required picture for retry if the project is unavailable after restart', async () => {
  const view = await open()
  const note = await view.addNote('s', { ...target, project: 'films' }, 'private')
  const next = await open()
  wire.share.mockResolvedValueOnce([null])
  const sent = await next.sendNoteNow('s', next.waitingNotes('s')[0]!).catch(() => false)
  expect(sent).toBe(false)
  expect(wire.requests).toEqual([])
  expect(wire.drops).toEqual([])
  expect(next.waitingNotes('s')).toMatchObject([{ project: 'films', picture: '.nexus/video/notes/' + note.id + '.png' }])
  expect(await next.sendNoteNow('s', note)).toBe(true)
  expect(wire.requests[0]?.text).toContain('Picture: films/.nexus/video/notes/')
})

it('never mistakes another message with identical words for this handoff', async () => {
  const view = await open()
  const note = await view.addNote('s', target, 'same')
  const sent = await view.sendNotes('s', [note], 'body', (text) => {
    void view.post('s', text, { key: 'other' })
    return false
  })
  expect(sent).toBe(false)
  expect(view.waitingNotes('s')).toHaveLength(1)
  expect(wire.drops).toEqual([])
})

it('does not scan unrelated keys when importing notes into an open account', async () => {
  vi.resetModules()
  const { setAuth } = await import('../account')
  await import('../kept')
  for (let i = 0; i < 1000; i++) disk.set('other.' + i, '{}')
  setAuth(account('one'))
  wire.reads = 0
  const notes = await import('./notes')
  expect(notes.waitingNotes('s')).toEqual([])
  expect(wire.reads).toBe(0)
})

it('does not publish, deliver or clear if main cannot confirm the outbox flush', async () => {
  const view = await open()
  const note = await view.addNote('s', target, 'keep this')
  wire.flush = false
  await expect(view.sendNoteNow('s', note)).rejects.toThrow()
  expect(wire.requests).toEqual([])
  expect(wire.share).not.toHaveBeenCalled()
  expect(wire.drops).toEqual([])
  wire.flush = true
  const next = await open()
  expect(next.waitingNotes('s')).toMatchObject([{ id: note.id }])
  expect(next.unsentOf('s')).toEqual([])
})

it('does not let stale caller data turn a captured note into a text-only send', async () => {
  const view = await open()
  const note = await view.addNote('s', { ...target, project: 'first' }, 'hold')
  expect(await view.sendNoteNow('s', { ...note, picture: null, project: 'second' })).toBe(false)
  expect(wire.requests).toEqual([])
  expect(wire.drops).toEqual([])
})

it('sends a text-only note without asking for a picture and names its project', async () => {
  wire.capture = false
  const view = await open()
  const note = await view.addNote('s', { ...target, project: 'first' }, 'hold')
  const next = await open()
  expect(await next.sendNoteNow('s', note)).toBe(true)
  expect(wire.share).not.toHaveBeenCalled()
  expect(wire.requests[0]?.text).toContain('first')
  expect(wire.requests[0]?.text).not.toContain('Picture:')
  expect(wire.drops).toEqual([])
})

it('resumes an already published enqueue by id without needing the project a second time', async () => {
  const first = await open()
  const note = await first.addNote('s', target, 'once')
  await first.sendNoteNow('s', note)
  const committed = new Map(snapshots[1]!)
  for (const [key, value] of disk) if (key.includes('/filmSent/')) committed.set(key, value)
  disk.clear()
  for (const [key, value] of committed) disk.set(key, value)
  const next = await open()
  await vi.waitFor(() => expect(wire.requests).toHaveLength(2))
  expect(wire.requests[1]?.idempotencyKey).toBe(wire.requests[0]!.idempotencyKey)
  expect(wire.share).toHaveBeenCalledOnce()
  expect(next.waitingNotes('s')).toEqual([])
})

it('enumerates storage only once at startup, also with local saving disabled', async () => {
  for (let i = 0; i < 1000; i++) disk.set('other.' + i, '{}')
  wire.allow = false
  await open()
  await (await import('../kept')).mayKeep()
  expect(wire.reads).toBeLessThanOrEqual(disk.size)
})

it('does not use a different active project to publish or complete a note', async () => {
  const view = await open()
  const note = await view.addNote('s', { ...target, project: 'first' }, 'hold')
  const second = { session: 's', project: 'second', open: { id: 'Sample' }, revision: 'bbbbbbbb' } as FilmState
  view.useFilms.setState({ s: second })
  expect(await view.sendNoteNow('s', note).catch(() => false)).toBe(false)
  expect(wire.share).not.toHaveBeenCalled()
  expect(wire.requests).toEqual([])
  const first = { ...second, project: 'first', revision: target.revision }
  view.useFilms.setState({ s: first })
  expect(await view.sendNoteNow('s', note)).toBe(true)
  const notes = markers(view)
  view.seeTurns('s', notes, [
    { kind: 'user', seq: 11, key: 'user:11', text: wire.requests[0]!.text, images: [] },
    { kind: 'end', key: 'end:t1', seq: 12, status: 'completed' },
  ])
  view.seeRevision(notes, { ...second, revision: 'cccccccc' })
  expect(markers(view)[0]?.state).toBe('sent')
  view.seeRevision(notes, { ...first, revision: 'cccccccc' })
  expect(markers(view)[0]?.state).toBe('done')
})

it('still retries the verified message when a later outbox update cannot be stored', async () => {
  const view = await open()
  const note = await view.addNote('s', target, 'once')
  wire.fail = true
  wire.share.mockImplementationOnce(async ([id]) => {
    wire.readOnlyOutbox = true
    return ['.nexus/video/notes/' + id + '.png']
  })
  expect(await view.sendNoteNow('s', note)).toBe(true)
  await vi.waitFor(() => expect(view.unsentOf('s')[0]?.[1].state).toBe('failed'))
  view.flushKept()
  wire.readOnlyOutbox = false
  wire.fail = false
  const next = await open()
  await vi.waitFor(() => expect(wire.requests).toHaveLength(2))
  expect(wire.requests[1]?.idempotencyKey).toBe(wire.requests[0]?.idempotencyKey)
  expect(wire.share).toHaveBeenCalledOnce()
  expect(next.waitingNotes('s')).toEqual([])
})

it('does not take a picture from another project if the selection changed while writing', async () => {
  const view = await open()
  view.useFilms.setState({ s: { project: 'second', session: 's', revision: target.revision } as FilmState })
  await expect(view.addNote('s', { ...target, project: 'first' }, 'hold')).rejects.toThrow(/project/)
  expect(view.waitingNotes('s')).toEqual([])
})

it('recovers every note when the renderer exits between two receipts after publication', async () => {
  const first = await open()
  const notes = [await first.addNote('s', target, 'a'), await first.addNote('s', target, 'b')]
  await first.sendNotes('s', notes, 'both', first.send)
  const partial = new Map(snapshots[1]!)
  const [key, value] = [...disk].find(([name]) => name.endsWith('/filmSent/' + notes[0]!.id))!
  partial.set(key, value)
  disk.clear()
  for (const [name, saved] of partial) disk.set(name, saved)
  const next = await open()
  await vi.waitFor(() => expect(wire.requests).toHaveLength(2))
  expect(wire.requests[1]?.idempotencyKey).toBe(wire.requests[0]?.idempotencyKey)
  expect(next.waitingNotes('s')).toEqual([])
  expect(wire.share).toHaveBeenCalledOnce()
})
