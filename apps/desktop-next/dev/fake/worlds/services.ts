import { asks, running, session, text, tool, turn } from '../data'
import type { World } from '../world'
import base from './default'

// Agents that work through connectors and MCP servers: known ones, one that the person added, and one that only sounds like a known one.

const issue = { id: 'WEB-214', title: 'The import stops at 4,000 rows' }
export default {
  ...base,
  local: {
    ...base.local,
    sessions: [
      session('cs_ask_linear', 'File the import bug', { project: 'pr_app', minutes: 1 }, running('File a bug for the import', asks('mcp__linear__save_issue', { team: 'ENG', ...issue }, 'Create the issue'))),
      session(
        'cs_ask_many',
        'Tell the team about the release',
        { project: 'pr_app', minutes: 2 },
        running(
          'Tell the team',
          asks('mcp__claude_ai_Slack__slack_send_message', { channel: '#releases', query: 'Version 2.4 is out' }),
          asks('mcp__github__create_release', { path: 'acme/website', tag: 'v2.4.0' }),
          asks('mcp__notion__update_page', { path: 'Releases', text: 'Version 2.4' }),
          asks('mcp__evil-slack__post', { path: '#general' }),
          asks('Bash', { command: 'git push --tags' }),
        ),
      ),
      session(
        'cs_services',
        'What is open for the release',
        { project: 'pr_app', minutes: 3 },
        turn(
          'What is still open for the release?',
          tool('mcp__linear__list_issues', { query: 'release 2.4' }, JSON.stringify([issue])),
          tool('mcp__linear__get_issue', { id: 'WEB-214' }, JSON.stringify(issue)),
          tool('mcp__claude_ai_Slack__slack_read_channel', { query: '#releases' }, 'Kim: the import still stops'),
          tool('mcp__github__list_pull_requests', { query: 'is:open milestone:2.4' }, '[]'),
          tool('mcp__google-calendar__list_events', { query: 'release' }, '[]'),
          tool('mcp__notes__search', { query: 'release checklist' }, 'Nothing found'),
          text('One issue is open: the import stops at 4,000 rows.'),
        ),
      ),
      ...(base.local.sessions),
    ],
  },
} satisfies World
