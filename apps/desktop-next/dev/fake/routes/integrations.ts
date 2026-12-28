import type { Routes } from '../routes'

export default {
  'GET /v1/slack/workspaces': () => ({ workspaces: [] }),
  'GET /v1/bots/linear/installs': () => ({ installs: [] }),
  'GET /v1/policies/grants': () => ({ grants: [], grantable: {} }),
} satisfies Routes
