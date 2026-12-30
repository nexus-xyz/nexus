import { GETS_STARTED } from '../../../src/shared/nexus-agent/words'
import { session, text, turn, user } from '../data'
import { start, type World } from '../world'

export default {
  local: {
    projects: [{ id: 'pr_app', name: 'website' }],
    start: start(['pr_app']),
    sessions: [
      session('cs_header', 'Check the notes', { project: 'pr_app' }, [
        ...turn(GETS_STARTED, text('Ready.')),
        { ...user('Check the links.'), from: { kind: 'session', threadId: 'cs_other', title: 'Update the guide' } },
        ...turn(`Attached files (on this session's computer):\n- "notes.csv": "/tmp/notes.csv"`, text('I have the notes.')),
        ...turn('Referenced Nexus artifacts:\n- Notes · Document · page p_notes · latest · notes', text('I have the page.')),
        ...turn('Compare the notes with the page and list the links that do not work. Include the source and the target for each link.', text('All links work.')),
      ]),
    ],
  },
} satisfies World
