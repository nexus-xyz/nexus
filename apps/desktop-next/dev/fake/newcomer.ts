// The connectors as somebody meets them on their first day: all of them connect in the browser, and nothing is connected.

const one = (name: string, displayName: string, purpose: string, connects = ['user']) => ({ name, displayName, purpose, category: 'Work', description: purpose, offered: true, usable: true, connects, oauth: true, form: null, operations: [] })

export const newcomer = {
  connectors: [
    one('github', 'GitHub', 'Repositories, pull requests and issues.', ['user', 'org']),
    one('slack', 'Slack', 'Channels and messages.', ['org']),
    one('linear', 'Linear', 'Issues, comments and projects.', ['user', 'org']),
    one('gmail', 'Gmail', 'Your mail.'),
    one('google-calendar', 'Google Calendar', 'Events and their guests.'),
    one('google-drive', 'Google Drive', 'Files, folders and who can open them.'),
    one('notion', 'Notion', 'Pages and databases.'),
  ],
  connections: [],
  /** Who they are at each service. At any other: `browser`. */
  approvedAs: {
    slack: { account: 'T1', identity: 'Acme' },
    ...Object.fromEntries(['linear', 'gmail', 'google-calendar', 'google-drive'].map((name) => [name, { account: 'sam@acme.example', identity: 'sam@acme.example' }])),
  },
}
