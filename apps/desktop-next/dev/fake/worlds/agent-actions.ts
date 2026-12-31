import type { FakeAgentActions } from '../routes/agentActions'
import { make, one } from '../routes/inbox'
import type { World } from '../world'
import day from './default'

// A Gateway that relays what agents do in the app: the organization allows less than the person would, and a bot's
// request to archive 7 sessions waits in the Inbox beside an approval of another kind.

const sessions = Array.from({ length: 7 }, (_, i) => `cs_old${i + 1}`)
const DEFAULT = ['session.archive', 'session.pin', 'session.rename', 'session.snooze', 'session.stop', 'session.mark_read']

export default {
  ...day,
  rest: {
    features: { bots: true, agentSessionAudit: true, actionRelay: true },
    inbox: [
      one('ntf_act1', 'requests.approval_waiting', 'requests_and_approvals', 'A bot wants to change your sessions', 0.2, { sources: [{ type: 'approval', approvalId: 'act_1' }] }),
      one('ntf_act2', 'requests.approval_waiting', 'requests_and_approvals', 'A cloud session wants to change your projects', 0.5, { sources: [{ type: 'approval', approvalId: 'act_2' }] }),
      ...make(),
    ],
    agentActions: {
      own: {
        bots: { state: [...DEFAULT, 'project.archive'], window: true, scope: 'team' },
        cloudSessions: { state: DEFAULT, window: false, scope: 'own' },
      },
      organization: {
        bots: { state: DEFAULT.concat('session.restore', 'project.pin'), window: false, scope: 'own' },
        cloudSessions: { state: DEFAULT.concat('session.restore', 'project.archive', 'project.restore', 'project.pin'), window: true, scope: 'team' },
      },
      requests: [
        { id: 'act_1', status: 'awaiting_approval', action: 'session.archive', targets: sessions, actor: { kind: 'bot_run', id: 'bot_triage', name: 'Triage bot' }, createdAt: '2026-12-29T09:00:00Z', local: true },
        { id: 'act_2', status: 'awaiting_approval', action: 'project.pin', targets: ['pr_docs'], actor: { kind: 'cloud_session', id: 'cs_login', name: 'Fix the login redirect' }, createdAt: '2026-12-29T08:40:00Z' },
      ],
    } satisfies FakeAgentActions,
  },
} satisfies World
