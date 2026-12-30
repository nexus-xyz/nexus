import { session, text, tool, turn } from '../data'
import type { World } from '../world'
import workbench from './workbench'

const HANG = 'cd ~/wt/gw-fixaudit && export GH_PAGER= && gh api repos/acme/gateway/pages --paginate'

/** A session whose agent was told twice that a watched command printed nothing: once by the notice's kind, once in the words of before. */
export default {
  ...workbench,
  local: {
    ...workbench.local,
    sessions: [
      session(
        'cs_silent',
        'Export the pages',
        { project: 'pr_app', minutes: 20 },
        turn(
          'Export the pages and fix the audit',
          text("I'll watch the export and pick it up when it ends."),
          tool('terminal_run', { command: HANG, watch: true }, 'Started tm_hang.'),
          {
            kind: 'notice',
            text: `No output from "${HANG.slice(0, 57)}..." (tm_hang) for 15 min. Last line: ":". It may be waiting for input. If it's hung, stop it with terminal_stop. If not, check it with terminal_read.`,
            noticeKind: { type: 'silent', id: 'tm_hang', name: `${HANG.slice(0, 57)}...`, minutes: 15, last: ':', delivered: true },
          },
          { kind: 'notice', text: 'The watched command "cargo test -p auth" (tm_tests) has printed nothing for 15 min; it may be hung. Check it with terminal_read, or stop it with terminal_stop. The agent was not told: notice limit reached' },
          text('The `gh` pager is waiting for a keypress. I stopped it and will run it again with `GH_PAGER=cat`.'),
        ),
        {
          terminals: [
            { id: 'tm_hang', kind: 'command', command: HANG, output: 'Fetching pages for acme/gateway\r\ngh api repos/acme/gateway/pages --paginate\r\n:' },
            { id: 'tm_tests', kind: 'command', command: 'cargo test -p auth', state: 'interrupted', output: 'test auth::refresh ... \r\n' },
          ],
        },
      ),
    ],
  },
} satisfies World
