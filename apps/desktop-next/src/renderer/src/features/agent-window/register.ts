import type { UiRequest } from '@shared/nexus-kit/protocol/types'
import { core, doWindowWork } from '@/services/core'
import { answer, type Reply } from './commands'

// The page does an agent's window commands for the engine on this computer (docs/CORE-PROTOCOL.md, "Window commands").

/** Answers that did not reach the engine yet. A request comes again after a reconnect, with the same id: it is done once. */
const answers = new Map<string, Promise<Reply>>()
const MOST = 50

export function takeWindowCommand({ id, command, args }: UiRequest) {
  let reply = answers.get(id)
  if (!reply) {
    reply = answer(command, args)
    answers.set(id, reply)
    if (answers.size > MOST) answers.delete(answers.keys().next().value!)
  }
  void reply
    .then((reply) => core('local').call('answerUiRequest', { request: id, answer: reply }))
    .then(
      () => answers.delete(id),
      () => {},
    )
}

doWindowWork(takeWindowCommand)
