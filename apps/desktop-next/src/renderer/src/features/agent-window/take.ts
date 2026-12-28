import type { UiRequest } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { answer, type Reply } from './commands'

/** Answers that did not reach the engine yet. A request comes again after a reconnect, with the same id: it is done once. */
const answers = new Map<string, Promise<Reply>>()
const MOST = 50

/** As `answerUiRequest` carries it: the result is the answer, and a refusal is an `error` in words that start with its
 *  code (`unsupported: …`), which the agent reads. */
export const sent = (reply: Reply) => ('ok' in reply ? { answer: reply.ok } : { error: `${reply.error.code}: ${reply.error.message}` })

export function takeWindowCommand({ id, command, args }: UiRequest) {
  let reply = answers.get(id)
  if (!reply) {
    reply = answer(command, args)
    answers.set(id, reply)
    if (answers.size > MOST) answers.delete(answers.keys().next().value!)
  }
  void reply
    .then((reply) => core('local').call('answerUiRequest', { request: id, ...sent(reply) }))
    .then(
      () => answers.delete(id),
      () => {},
    )
}
