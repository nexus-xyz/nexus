import { session, text, turn } from '../data'
import type { World } from '../world'
import workbench from './workbench'

export default {
  ...workbench,
  local: {
    ...workbench.local,
    sessions: [
      session('cs_words', 'Check the names', { project: 'pr_app', minutes: 2 }, turn('Print the name', text('Here is the name.')), {
        terminals: [{ id: 'tm_words', kind: 'command', command: 'echo one\u200btwo', state: 'awaitingUser' }],
      }),
    ],
  },
} satisfies World
