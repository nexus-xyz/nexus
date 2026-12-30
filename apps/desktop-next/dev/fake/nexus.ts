import { randomUUID } from 'node:crypto'
import { clockOf, timeIn } from './data'
import { EventStream, part, Refused } from './routes'
import type { World } from './world'

// The agent service: the person's own agent, Nexus.
// It answers by the words of a question, so a test and a person can get each kind of card: "email", "buy", "remember",
// "connect", "session", "watch", "fail".

export interface Turn {
  role: 'user' | 'assistant'
  text: string
  at: string
  /** The key that a question came with, from a service that keeps it. */
  key?: string
  messages?: object[]
  /** Not said by anybody: here the messages before it became a summary. */
  compaction?: boolean
}
export interface Talk {
  id: string
  title: string
  updatedAt: string
  unread?: boolean
  archived?: boolean
  turns: Turn[]
}
export interface FakeNote {
  id: string
  text: string
  createdAt: string
  audience: 'dm' | 'channel'
  platform?: string
  kind?: string
  source?: { kind: string; surface?: string; from?: string; import?: string }
  editedAt?: string
}
/** As the service sends it. Sites and people are made up, and no secret is in it. */
export interface FakeVault {
  view: {
    manager: object | null
    logins: { id: string; name: string; site: string; grant: object | null; lastUsed: string | null; [key: string]: unknown }[]
    card: { last4: string; state: 'active' | 'frozen'; spent: string; limit: string; period: 'month' } | null
    merchants: object[]
    applePay: boolean
    asks: { id: string; login: { id: string; name: string; account: string }; manager: string; site: string; task: string; until: string | null; expiresAt: string }[]
  }
  uses: object[]
}
export interface FakeNexus {
  /** The switch that keeps conversations. Off: one, in memory only. */
  many: boolean
  talks: Talk[]
  notes: FakeNote[]
  learning: boolean
  /** Undefined: the service has no choice about it, as before. */
  summarizes?: boolean
  approvals: { signs?: boolean; tiers: 'on' | 'off'; own: string | null; rules: { id: string; kind: string; to?: string; since: string }[]; trust: Record<string, string> }
  pausedAt: string | null
  links: { id: string; agent: string; label: string; createdAt: string }[]
  /** Undefined: the service keeps no watches. */
  watches?: Record<string, unknown>[]
  /** Undefined: the service has no vault. */
  vault?: FakeVault
  model: string
  /** Undefined: the service writes no brief. */
  brief?: { head: string; lines: string[] }
  /** The person was greeted before. */
  greeted: boolean
  /** Its service can look for work. Undefined: one from before that. */
  finds?: boolean
  /** The morning look that the person has. Undefined: its service cannot. */
  look?: { id: string; conversation: string; at: string } | null
  /** What it does at set times, beside the look. */
  routines?: { routine: Record<string, unknown>; runs: object[] }[]
  /** Of the questions it took. */
  keys: string[]
  /** The questions that arrived and have no answer. Undefined: a service from before it kept keys. */
  unanswered?: { talk: string; role: 'user'; text: string; at: string; key: string; state: 'running' | 'unanswered' }[]
  /** The sessions it started, and when the person took each over. */
  children: Record<string, string | null>
  holds: Record<string, { status: string; releaseAt: number }>
  writes: Record<string, { talk: string; message: Pending; state: 'waiting' | 'settled' }>
}
export interface Pending {
  kind: 'pending_action'
  card: string
  write: { connector: string; operation: string; summary: string; arguments: Record<string, unknown>; effect: string }
  asks: Record<string, unknown>
  [key: string]: unknown
}

const hex = () => randomUUID().replaceAll('-', '')
/** A world that says nothing of it has all of it, and nothing in it yet. worlds/nexus.ts has the least. */
const empty = (): FakeNexus => ({ many: true, watches: [], routines: [], talks: [], notes: [], learning: true, approvals: { tiers: 'on', own: null, rules: [], trust: {} }, pausedAt: null, links: [], model: 'auto', greeted: true, keys: [], unanswered: [], children: {}, holds: {}, writes: {} })
export const nexusOf = (world: World): FakeNexus => {
  const mine = part<Partial<FakeNexus>>(world, 'nexus', empty)
  return Object.assign(mine, { ...empty(), ...mine })
}

const emailTo = (at: (later: number) => string, to: string, body: string): Pending => ({
  kind: 'pending_action', card: `card_${hex()}`, text: 'I wrote it. Read it before it goes.', approveUrl: 'https://nexus.inc/approve/apr_1', inChat: 'approve-or-decline', expiresAt: at(30),
  write: { connector: 'gmail', operation: 'messages_send', summary: `Send an email to ${to}`, arguments: { to: [to], subject: 'Friday’s review', body }, effect: 'reversible' },
  asks: { tier: 'asks-first', to: [to], newTo: [to], text: body, always: true, voice: 'you', why: { said: 'email Ana that the review moves to Friday', at: at(0) } },
  edit: [{ name: 'to', label: 'To', kind: 'addresses', required: true }, { name: 'subject', label: 'Subject', kind: 'line', required: false }, { name: 'body', label: 'Message', kind: 'lines', required: true }],
})
const purchase = (at: (later: number) => string): Pending => ({
  kind: 'pending_action', card: `card_${hex()}`, text: 'This one needs you.', approveUrl: 'https://nexus.inc/approve/apr_2', inChat: 'decline-only', expiresAt: at(30),
  write: { connector: 'stripe', operation: 'checkout_pay', summary: 'Pay Figma for 3 seats', arguments: { merchant: 'Figma', plan: 'Professional, yearly', seats: 3, amount: '540.00 USD', card: '•••• 4021' }, effect: 'irreversible' },
  asks: { tier: 'always-asks', to: ['Figma'], amountUsd: '540.00', why: { said: 'buy three Figma seats', at: at(0) } },
})

const answer = (text: string, more: object = {}) => ({ kind: 'answer', text, model: 'claude-sonnet-5-6', costUsd: 0.004, ...more })

/** Work that it sees across what is connected. A fake for `find`: each needs all of its places. */
const SAW = [
  { text: 'Your launch review is on Thursday at 10:00', connectors: ['google-calendar', 'slack'] },
  { text: 'The login fix is the last open item, and one check fails', connectors: ['github', 'linear'] },
  { text: 'Two customers wrote about the same export bug', connectors: ['gmail', 'linear'] },
]
const OFFERS = [
  { id: 'p1', title: 'Get the login fix ready for Thursday', why: 'It’s the last open item for the launch. One test fails, and Kim asked about it in #launch.', how: 'I fix the test, then draft your answer to Kim.', connectors: ['github', 'linear', 'slack'], start: { kind: 'session', repo: 'acme/website', title: 'Login fix', prompt: 'Fix it.' } },
  { id: 'p2', title: 'Fix the export bug and answer both customers', why: 'Two emails and APP-218 describe the same bug. Nobody has started on it.', how: 'I open a pull request and draft both replies.', connectors: ['gmail', 'linear', 'github'], start: { kind: 'session', repo: 'acme/website', title: 'Export bug', prompt: 'Fix it.' } },
  { id: 'p3', title: 'Prepare your launch review', why: 'The plan in Drive is a week behind Linear.', how: 'I write a one-page brief with what’s done, late and at risk.', connectors: ['google-drive', 'linear'], start: { kind: 'draft', line: 'Prepare it.' } },
]
const NAMED: Record<string, string> = { github: 'GitHub', linear: 'Linear', slack: 'Slack', gmail: 'Gmail', 'google-calendar': 'Google Calendar', 'google-drive': 'Google Drive' }
function findWork(world: World): Said {
  const has = part(world, 'connections', (): { connector: string }[] => []).map(({ connector }) => connector).filter((one) => one in NAMED)
  if (!has.length)
    return {
      steps: [],
      messages: [answer('I can take work off your hands, but I can’t see any of it yet. Connect one place where your work lives, or tell me what you’re working on.', {
        model: 'none', costUsd: 0,
        connect: [['github', 'Fix, review and finish pull requests'], ['linear', 'Take an issue and open a pull request'], ['slack', 'Draft answers to threads that wait for you']].map(([id, summary]) => ({ connector: id, label: NAMED[id!], url: `https://nexus.inc/app/acme/connectors?add=${id}`, summary })),
      })],
    }
  const all = ({ connectors }: { connectors: string[] }) => connectors.every((one) => has.includes(one))
  const [seen, proposals] = [SAW.filter(all), OFFERS.filter(all)]
  const names = has.map((one) => NAMED[one]!).join(', ')
  return { steps: [`Reading ${names}`], seen, messages: [answer(proposals.length ? 'Your week is about Thursday’s launch. One fix still blocks it, and an export bug reached two customers. Here’s what I can take off your hands.' : `I read ${names} and found nothing that waits for you right now. Tell me what’s on your mind.`, { ...(seen.length && { seen }), ...(proposals.length && { proposals }) })] }
}

interface Said {
  steps: string[]
  seen?: object[]
  messages: object[]
}
/** What it says to a question: its steps, then its messages. */
function reply(question: string, nexus: FakeNexus, at: (later: number) => string, named: string[] = [], texts = false): { steps: string[]; messages: object[] } {
  const has = (...words: string[]) => words.some((word) => question.toLowerCase().includes(word))
  if (question === 'brief now') return { steps: ['Reading your calendar'], messages: [answer('Two meetings today, and Kim waits for the new numbers.')] }
  const offer = OFFERS.find(({ title }) => title === question)
  if (offer?.start.kind === 'session') return { steps: [], messages: [answer(`Started: ${offer.title}. I will tell you here when it is done or needs you.`, { model: 'none', costUsd: 0, sessions: [{ id: `cs_${offer.id}`, title: offer.title, state: 'working', repo: 'acme/website', url: `https://nexus.inc/app/acme/code/cs_${offer.id}` }] })] }
  if (offer) return { steps: ['Reading the launch plan'], messages: [answer('Here is the brief for Thursday:\n\n- **Done:** the new pricing page and the import\n- **Late:** the login fix, by two days\n- **At risk:** the export bug, which reached two customers')] }
  if (question === 'forget that') return { steps: [], messages: [answer(nexus.notes.shift() ? 'I forgot the last note.' : 'There is no note to forget.')] }
  if (question.startsWith('!web ')) return { steps: ['Searching the web'], messages: [answer(`Here is what I found about ${question.slice(5)}.`, { sources: [{ url: 'https://en.wikipedia.example/', title: 'Wikipedia' }] })] }
  if (named.length) return { steps: [`Reading ${named.join(' and ')}`], messages: [answer(`I read ${named.join(' and ')}. Nothing there waits for you.`)] }
  if (has('text ', 'invite')) {
    // Only for an app that can open Messages.
    if (!texts) return { steps: [], messages: [answer('I can text people only from the app on a Mac.')] }
    return { steps: [], messages: [answer('Here is the text. You send it in Messages.', { texts: [has('invite') ? { to: 'Lee', text: 'I use Nexus for my work. You should try it.', invite: true } : { to: 'Ana', text: 'The demo works now. Do you want to see it at 15:00?' }] })] }
  }
  // A request that ends in a moment, and one that a read-only account refuses after the yes.
  if (has('expires')) return { steps: [], messages: [answer('I wrote the email.'), { ...emailTo(at, 'ana@acme.example', 'Hi Ana'), expiresAt: at(0.03) }] }
  if (has('issue for')) return { steps: [], messages: [answer('I can create it in Linear.'), { ...emailTo(at, 'ana@acme.example', 'Review'), edit: [], write: { connector: 'linear', operation: 'create_issue', summary: 'Create an issue: Review on Friday', arguments: { title: 'Review on Friday' }, effect: 'reversible' } }] }
  if (has('email')) return { steps: ['Looking up Ana'], messages: [answer('I wrote the email. It goes out once you say yes.'), emailTo(at, 'ana@acme.example', 'Hi Ana,\n\nThe review moves to Friday at 10:00. The agenda stays the same.\n\nSam')] }
  if (has('buy', 'pay')) return { steps: ['Reading the prices of Figma'], messages: [answer('Three seats are $540.00 for a year.'), purchase(at)] }
  if (has('remember')) {
    const note = { id: `note_${hex().slice(0, 12)}`, text: question.replace(/^.*remember( that)?/i, '').trim() || 'You like short answers.' }
    nexus.notes.unshift({ ...note, createdAt: at(0), audience: 'dm', source: { kind: 'told', surface: 'api' } })
    return { steps: [], messages: [answer('I’ll keep that in mind.', { remembered: [note] })] }
  }
  if (has('connect')) return { steps: [], messages: [answer('I need your calendar for that.', { connect: [{ connector: 'google-calendar', label: 'Google Calendar', url: 'https://nexus.inc/app/acme/connectors?add=google-calendar', summary: 'Read events, and write them after your yes' }] })] }
  if (has('start a session', 'hand this off')) {
    nexus.children.cs_sync ??= null
    return { steps: ['Reading acme/docs'], messages: [answer('I started a session for it. It reports back here.', { sessions: [{ id: 'cs_sync', title: 'Make the sync test stable', state: 'working', repo: 'acme/docs', url: 'https://nexus.inc/app/acme/code/cs_sync' }] })] }
  }
  if (has('session', 'fix')) return { steps: ['Reading acme/docs'], messages: [answer('I started a session for it. It reports back here.', { sessions: [{ id: 's_sync', title: 'Fix the flaky sync test', state: 'working', repo: 'acme/docs', url: 'https://nexus.inc/app/acme/code/s_sync' }] })] }
  if (has('watch')) return { steps: [], messages: [answer('I can tell you when it merges.'), { kind: 'notice', topic: 'watches', state: 'proposed', text: 'Watch PR #482 of acme/docs until it merges.', watch: { target: { kind: 'pull', repo: 'acme/docs', number: 482 }, every: false, said: question, cadence: 'often', days: 14, tells: ['push'] } }] }
  if (has('every morning')) return { steps: [], messages: [{ kind: 'notice', topic: 'routines', state: 'proposed', text: 'I can do this every day at 09:00 and keep the result here. Nothing runs until you press Keep.', routine: { title: 'Summarize what my PRs need', prompt: 'summarize what my PRs need', said: question, schedule: { at: '09:00', timezone: 'UTC' } } }] }
  if (has('fail')) return { steps: ['Reading your inbox'], messages: [{ kind: 'error' }] }
  return {
    steps: ['Reading your calendar', 'Reading 6 messages from today'],
    messages: [
      answer('You have **two meetings** left today:\n\n- 14:00 Design review, with Kim and Lee\n- 16:30 Weekly sync\n\nKim asked twice for the new numbers, so I would answer that first.', {
        sources: [{ url: 'https://calendar.example/event/1', title: 'Design review' }, { url: 'https://mail.example/thread/9', title: 'Re: The new numbers' }],
        suggestions: ['Draft an answer to Kim', 'Move the weekly sync to tomorrow'],
      }),
    ],
  }
}

const frame = (event: string, data: unknown) => `event: ${event}\ndata: ${JSON.stringify(data)}\n\n`
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))

/** What `@` may name: accounts, projects, people, notes and conversations of the person. The fake adds an errand, which our app leaves out. */
export const contextOf = (world: World) => ({
  items: [
    { kind: 'connector', id: 'gmail', label: 'Gmail', detail: 'sam@acme.example' },
    { kind: 'connector', id: 'github', label: 'GitHub', detail: 'sam-acme' },
    { kind: 'errand', id: 'e_1', label: 'Renew the domain', detail: 'Open' },
    { kind: 'project', id: 'Website', label: 'Website' },
    { kind: 'person', id: 'person_kim', label: 'Kim Lee', detail: 'Design' },
    { kind: 'person', id: 'person_ana', label: 'Ana Souza', detail: 'Finance' },
    ...nexusOf(world).notes.filter(({ audience }) => audience === 'dm').map(({ id, text }) => ({ kind: 'note', id, label: text.slice(0, 80) })),
    ...nexusOf(world).talks.map(({ id, title }) => ({ kind: 'conversation', id, label: title })),
  ],
})
/** The command of a skill, as the service words it. Undefined: it needs words. */
const SKILL: Record<string, (words: string) => string | undefined> = {
  find: () => 'find work',
  brief: () => 'brief now', forget: () => 'forget that',
  watch: (words) => words && `watch ${words}`, remember: (words) => words && `remember that ${words}`, web: (words) => words && `!web ${words}`, handoff: (words) => words && `Hand this off to a cloud session with start_session: ${words}`,
}

export const MODELS = [{ id: 'claude-opus-5-6', name: 'Opus 5.6', maker: 'Anthropic' }, { id: 'claude-sonnet-5-6', name: 'Sonnet 5.6', maker: 'Anthropic' }, { id: 'gpt-5.4', name: 'GPT-5.4', maker: 'OpenAI' }]

export function askNexus(world: World, conversation: string, message: string, { model, skill, context = [], texts, key }: { key?: string; texts?: boolean; model?: string; skill?: string; context?: { kind: string; id: string }[] } = {}): EventStream {
  const command = skill === undefined ? message : SKILL[skill]?.(message.trim())
  if (skill === 'find' && !nexusOf(world).finds) throw new Refused(404, 'not_available', 'Nexus cannot look for work here yet.')
  const named = context.map((ref) => (Object.keys(ref).sort().join() === 'id,kind' ? contextOf(world).items.find(({ kind, id }) => kind === ref.kind && id === ref.id) : undefined))
  if (!command || context.length > 8 || named.includes(undefined)) throw new Refused(400, 'bad_request', 'The skill or the context is not one of the Assistant.')
  const nexus = nexusOf(world)
  // It answers one key once. By the time it knows, the stream is open, so the 409 is in there.
  const before = nexus.unanswered?.find((one) => one.key === key)
  if (key && nexus.unanswered && nexus.keys.includes(key) && before?.state !== 'unanswered') throw new Refused(409, 'repeated', 'You already asked this, with the same key.')
  if (key && !nexus.unanswered && nexus.keys.includes(key)) return new EventStream(frame('error', { status: 409, error: 'repeated', detail: 'You already asked this, with the same key.' }))
  const at = (later = 0) => timeIn(world, later)
  if (nexus.pausedAt) throw new Refused(409, 'paused', 'You paused Nexus. Resume it in Settings.')
  if (key) nexus.keys.push(key)
  const talkOf = () => {
    let mine = nexus.talks.find(({ id }) => id === conversation)
    if (!mine) nexus.talks.unshift((mine = { id: conversation, title: message.split('\n')[0]!.slice(0, 80), updatedAt: at(), turns: [] }))
    return mine
  }
  if (key && nexus.unanswered) {
    talkOf()
    if (before) before.state = 'running'
    else nexus.unanswered.push({ talk: conversation, role: 'user', text: message.trim(), at: at(), key, state: 'running' })
  }
  const { steps, messages, seen = [] }: Said = skill === 'find' ? findWork(world) : reply(command, nexus, at, named.map((one) => one!.label), texts)
  const pace = world.pace ?? 1
  const said = messages.find((one) => (one as { kind: string }).kind === 'answer') as { text: string } | undefined
  return new EventStream(
    (async function* () {
      yield frame('started', { conversation })
      yield frame('model', { model: model ?? (MODELS.some(({ id }) => id === nexus.model) ? nexus.model : 'claude-sonnet-5-6') })
      for (const line of steps) {
        yield frame('step', { line })
        await wait(900 * pace)
      }
      for (const one of seen) {
        yield frame('seen', one)
        await wait(700 * pace)
      }
      for (const word of said?.text.split(/(?<= )/) ?? []) {
        yield frame('text', { delta: word })
        await wait(25 * pace)
      }
      // The answer is kept whether or not somebody still listens.
      for (const one of messages) if ('card' in one) nexus.writes[(one as Pending).card] = { talk: conversation, message: one as Pending, state: 'waiting' }
      // An older service keeps the question together with its answer, and not before.
      const mine = talkOf()
      const open = nexus.unanswered?.findIndex((one) => one.key === key) ?? -1
      // The first time only: the same key again gets its answer.
      if (open >= 0 && !before && message.startsWith('Lose the answer')) {
        nexus.unanswered![open]!.state = 'unanswered'
        yield frame('error', { status: 504, error: 'timeout' })
        return
      }
      const asked = open >= 0 ? nexus.unanswered!.splice(open, 1)[0]! : undefined
      mine.turns.push({ role: 'user', text: message.trim(), at: asked?.at ?? at(), ...(asked && { key: asked.key }) })
      const count = mine.turns.filter(({ role }) => role === 'user').length
      const whole = messages.map((one) => ((one as { kind: string }).kind === 'answer' ? { ...one, conversation: { answers: count } } : one))
      mine.turns.push({ role: 'assistant', text: said?.text ?? '', at: at(), messages: whole })
      mine.updatedAt = at()
      yield frame('done', { conversation, messages: whole })
    })(),
  )
}

/** A yes or a no. As the service: a yes only for what may be answered in the chat. */
export function decide(world: World, card: string, yes: boolean, always: boolean): object {
  const nexus = nexusOf(world)
  const found = nexus.writes[card]
  if (!found) throw new Refused(404, 'not_found', 'You have no write that waits with this card, or it ended.')
  if (found.state !== 'waiting') throw new Refused(409, 'already_decided', 'This was already approved or declined.')
  const { message } = found
  if (yes && message.inChat !== 'approve-or-decline') throw new Refused(403, 'confirm_in_nexus', 'You approve this one on its page.')
  found.state = 'settled'
  const { summary } = message.write
  if (!yes) return { card, decision: 'decline', outcome: 'declined', text: `You declined, so I didn't do it: ${summary}.` }
  const { connector } = message.write
  if (connector === 'linear')
    return { card, decision: 'approve', outcome: 'failed', text: 'This account may only read.', consent: { connector, account: 'sam', scopes: ['write'], consent: { method: 'POST', path: `/v1/connections/${connector}/oauth`, body: { scope: 'user', access: 'write' } } } }
  if (always) nexus.approvals.rules.unshift({ id: `allow_${hex().slice(0, 24)}`, kind: 'send', to: 'ana@acme.example', since: timeIn(world) })
  const id = `hold_${hex()}`
  const releaseAt = clockOf(world) + 12_000
  nexus.holds[id] = { status: 'pending', releaseAt }
  const hold = { id, releaseAt: new Date(releaseAt).toISOString() }
  return { card, decision: 'approve', outcome: 'held', text: `Sending in a few seconds: ${summary}.`, hold, ...(always && { always: true }) }
}

export function edited(world: World, card: string, changes: Record<string, unknown>): object {
  const nexus = nexusOf(world)
  const found = nexus.writes[card]
  if (found?.state !== 'waiting') throw new Refused(404, 'not_found', 'You have no write that waits with this card, or it ended.')
  found.state = 'settled'
  const { message, talk } = found
  const args = { ...message.write.arguments, ...changes }
  const to = args.to as string[]
  const next: Pending = { ...message, card: `card_${hex()}`, edited: true, write: { ...message.write, summary: `Send an email to ${to.join(', ')}`, arguments: args }, asks: { ...message.asks, to, newTo: to, text: args.body as string } }
  nexus.writes[next.card] = { talk, message: next, state: 'waiting' }
  return { card, replaces: card, action: next }
}

export function holdOf(world: World, id: string, cancel = false): object {
  const hold = nexusOf(world).holds[id]
  if (!hold) throw new Refused(404, 'not_found', 'No such hold.')
  if (hold.status === 'pending' && hold.releaseAt <= clockOf(world)) hold.status = 'sent'
  if (cancel) {
    if (hold.status !== 'pending') throw new Refused(409, 'hold_settled', 'It already went out.', { hold: { id, status: hold.status } })
    hold.status = 'cancelled'
  }
  return { id, status: hold.status, releaseAt: new Date(hold.releaseAt).toISOString() }
}
