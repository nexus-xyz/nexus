import { Refused, type Routes } from '../routes'

const issue = (id: number, title: string, state: string, type: string) => ({ identifier: `ACME-${id}`, title, url: `https://linear.example/acme/issue/ACME-${id}`, priority: 2, state: { name: state, type }, assignee: null })

export default {
  // Linear as this world's connections have it (routes/connections.ts).
  'POST /v1/connectors/linear/issues/read': ({ body }) => {
    if ((body as { assignee?: string }).assignee !== 'me') throw new Refused(400, 'invalid_request', 'Only your own.')
    return {
      issues: [
        issue(12, 'The sign-in page loops when the session has expired', 'In Progress', 'started'),
        issue(31, 'Show the invoice number in the receipt email', 'Todo', 'unstarted'),
        issue(27, 'Export the usage table as CSV', 'Todo', 'unstarted'),
        issue(8, 'Dark mode: the charts have no labels', 'Backlog', 'backlog'),
      ],
      next: null,
    }
  },
} satisfies Routes
