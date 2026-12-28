import { kept } from '@/models/kept'
import { knownSession, readBeside, sendFirst, startFrom, trySend } from '@/models/sessions'
import { scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import type { Anchor } from '@shared/rest/pages'
import { type Answer, type AskedPage, changeRequest, prompt } from './answers'
import { type Asked, useAsked } from './asked'

// Comments that went to Nexus. This device keeps which side chat has which thread, never a comment's or an answer's
// words: those are read from Gateway and from the side chat. Only a person's own press starts any of this.

export const useAnswers = scopedStore<Record<string, Answer | undefined>>(() => ({}))
/** Whether the person sends comments to Nexus too. On until they say otherwise. */
const useSends = kept<boolean>('send-comments')
export const useSendsToNexus = () => useSends((all) => all.nexus !== false)
export const setSendsToNexus = (on: boolean) => useSends.put('nexus', on)

const put = (comment: string, next: Partial<Asked>) => {
  const was = useAsked.getState()[comment]
  if (was) useAsked.put(comment, { ...was, ...next })
}
/** The side chat of each thread that is being made: two quick comments share it. */
const making = new Map<string, Promise<string | undefined>>()
/** Nobody works on it any more: the app closed before the side chat was there. */
export const isLeft = (one: Asked) => !!one.failed || (!one.chat && !making.has(one.thread))

/** The side chat a thread has, when it is still there. */
async function chatOf(session: string, thread: string): Promise<string | undefined> {
  const chat = Object.values(useAsked.getState()).find((one) => one?.thread === thread && one.session === session && one.chat)?.chat
  if (!chat) return undefined
  await readBeside(session, chat)
  return knownSession(chat) ? chat : undefined
}

/** Asks Nexus about a comment, in its thread's own side chat. Messages of one thread are answered one after the other. */
export async function askNexus(session: string, page: AskedPage, comment: { id: string; thread: string; text: string; anchor?: Anchor }): Promise<void> {
  const { id, thread, text, anchor } = comment
  const words = prompt(page, id, text, anchor)
  const before = making.get(thread)
  let first = false
  const make = before ?? chatOf(session, thread).then((had) => had ?? ((first = true), startFrom(session, { kind: 'sideChat' })))
  if (!before) making.set(thread, make)
  useAsked.put(id, { session, page: page.id, thread })
  const chat = await make.finally(() => !before && making.delete(thread))
  if (!chat) return put(id, { failed: true })
  put(id, { chat })
  if (first) sendFirst(chat, words)
  else void trySend(chat, words)
}

/** An answer came. A change it asks for goes to the session, behind the turn that runs there, once. */
export function answered(comment: string, answer: Answer): void {
  useAnswers.setState((all) => (JSON.stringify(all[comment]) === JSON.stringify(answer) ? all : { ...all, [comment]: answer }))
  const one = useAsked.getState()[comment]
  if (answer.state === 'working' || !one || one.done) return
  if (answer.state === 'answered' && answer.change) void sendChange(comment, answer.text)
  else put(comment, { done: true })
}

const busy = new Set<string>()
async function sendChange(comment: string, answer: string) {
  if (busy.has(comment)) return
  busy.add(comment)
  const send = async () => {
    const one = useAsked.getState()[comment]
    if (!one || one.done) return
    const [page, { comments }] = await Promise.all([call('pages.page', { id: one.page }), call('pages.comments', { id: one.page })])
    const said = comments.find(({ id }) => id === comment)
    // Deleted meanwhile: nobody asks for it any more.
    if (!said) return put(comment, { done: true })
    if (useAsked.getState()[comment]?.done) return
    put(comment, { done: true, change: true })
    if ((await trySend(one.session, changeRequest({ id: one.page, title: page.title, version: said.version }, said.body, answer))) === 'refused') put(comment, { change: undefined })
    // Another window with the same session hears of it before its turn comes.
    await new Promise((heard) => setTimeout(heard, 300))
  }
  // Without Gateway it stays as it is, and goes when the answer is read the next time.
  await (navigator.locks ? navigator.locks.request(`nexus.page-comment.${comment}`, send) : send()).catch(() => {})
  busy.delete(comment)
}
