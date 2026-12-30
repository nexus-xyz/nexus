import { session, text, turn } from '../data'
import { hostile, instructions, sample } from '../notebook'
import { start, type World } from '../world'

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] },
  get local() {
    // The fake accepts setup frames up to 16 MiB. The on-disk fixture uses the full 20 MiB.
    const files = {
      'distance.ipynb': { text: sample },
      'hostile.ipynb': { text: hostile(undefined, 2 * 1024 * 1024) },
      'instructions.ipynb': { text: instructions },
    }
    return {
      projects: [{ id: 'pr_lab', name: 'lab', org: 'org_acme' }],
      start: start(['pr_lab']),
      sessions: [session('cs_lab', 'Check the measurements', { project: 'pr_lab' },
        turn('How far did the cart travel?', text('It travelled 16 metres in four seconds.')), { workspace: { files } })],
    }
  },
} satisfies World
