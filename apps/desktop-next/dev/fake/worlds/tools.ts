import { GITHUB, LINEAR, SIXTY, SLACK, type Tool } from '../connectorTools'
import type { World } from '../world'
import many from './nexus-many'

// Many accounts, two of one service apart from each other, and tools that say what they do at length. The organization
// allows most changes, not all.

const allowed = (connector: string, tools: Tool[], but: string[] = []) => tools.filter((tool) => tool.effect === 'mutate' && !but.includes(tool.name)).map((tool) => ({ connector, operation: tool.name }))

export default {
  ...many,
  rest: {
    ...many.rest,
    connections: [
      { connector: 'github', account: 'mine', identity: 'sam-dev', scope: 'user', status: 'active' },
      { connector: 'linear', account: 'a1', identity: 'Sam Rivera', scope: 'user', status: 'active' },
      { connector: 'jira', account: 'j1', identity: 'sam@example.com', scope: 'user', status: 'active' },
      { connector: 'github', account: 'o1', identity: 'acme', scope: 'org', status: 'active' },
      { connector: 'slack', account: 's1', identity: 'acme_connectors', scope: 'org', status: 'active' },
    ],
    chatWrites: {
      enabled: true,
      default: false,
      operations: [...allowed('github', GITHUB, ['pull_merge', 'check_run']), ...allowed('linear', LINEAR), ...allowed('slack', SLACK), ...allowed('jira', SIXTY, SIXTY.filter((tool) => tool.name.endsWith('_delete')).map((tool) => tool.name))],
    },
    agentAccounts: [
      { connector: 'github', account: 'sam-dev', scope: 'user' },
      { connector: 'linear', account: 'Sam Rivera', scope: 'user' },
      { connector: 'jira', account: 'sam@example.com', scope: 'user' },
      { connector: 'google-drive', account: 'sam@example.com', scope: 'user' },
      { connector: 'google-drive', account: 'sam.rivera.with.a.long.address@home.example', scope: 'user' },
      { connector: 'github', account: 'acme', scope: 'org' },
      { connector: 'slack', account: 'acme_connectors', scope: 'org' },
      { connector: 'shop-numbers', account: 'Acme', scope: 'org' },
      { connector: 'sentry', account: 'acme-errors', scope: 'org', error: 'Sentry could not be described: Nexus Gateway did not answer' },
    ],
  },
} satisfies World
