import type { World } from '../world'
import base from './default'

// What the connector pages protect people from: the browser is signed in at Linear as somebody else, a teammate saves a
// rule in the same moment, and Nexus may still make a change that the connector no longer lists.

export default {
  ...base,
  approves: 1_200,
  rest: {
    browser: { account: 'a2', identity: 'sam@home.example' },
    connections: [
      { connector: 'linear', account: 'a1', identity: 'sam@example.com', scope: 'user', status: 'needs_reconnect' },
      { connector: 'github', account: 'o1', identity: 'acme-bot', scope: 'org', status: 'needs_reconnect' },
    ],
    meanwhile: { connector: 'github', change: { availability: 'disabled' } },
    chatWrites: { enabled: true, default: false, operations: [{ connector: 'google-drive', operation: 'google_drive_file_create' }, { connector: 'google-drive', operation: 'google_drive_permission_edit' }] },
  },
} satisfies World
