import type { Access } from '@/models/access'
import { site } from '@/services/site'

// What the website's page of a setting has and ours does not yet. In a browser on the website a row at the foot of the
// page opens it in a new tab, so that nothing it has is out of reach. When a part is built here, its row goes.

export interface OnWebsite {
  label: string
  /** Below the organization. */
  path: string
  visible?(access: Access): boolean
}

/** For the page `section`, in a browser on the website. The installed app has none. */
export const onWebsite = (section: string, access: Access): readonly OnWebsite[] => (site ? (ON_WEBSITE[section] ?? []).filter((one) => one.visible?.(access) ?? true) : [])

const can = (permission: string) => (access: Access) => access.can(permission)

/** By the id of the section. */
const ON_WEBSITE: Record<string, readonly OnWebsite[]> = {
  account: [{ label: 'Public profile', path: '/settings/profile' }],
  appearance: [{ label: 'Color themes and agent logos', path: '/settings/preferences#colour-theme' }],
  notifications: [{ label: 'Push notifications in this browser', path: '/settings/preferences#web-push' }],
  connections: [{ label: 'Connector requests and what your agents may write', path: '/settings/connectors' }],
  skills: [{ label: 'Publish a skill', path: '/skills?publish=skill' }],
  overview: [{ label: 'Live routes, session costs and setup commands', path: '/overview' }],
  general: [{ label: 'Public page, synced sessions and what members may change', path: '/settings/general' }],
  members: [{ label: 'People who have not joined, and who manages billing', path: '/settings/members', visible: can('members.manage') }],
  'model-policy': [{ label: 'Bots, meetings and mobile navigation', path: '/settings/model-policy' }],
  models: [{ label: "A model's spend and who can use it", path: '/models' }],
  'connector-rules': [{ label: 'Connector requests and personal accounts', path: '/settings/connectors' }],
  'skill-library': [{ label: 'Export a skill', path: '/skills' }],
  bots: [{ label: 'Company bots and their spend', path: '/bots', visible: can('spend.read_all') }],
  audit: [{ label: 'Coding agent sessions', path: '/settings/audit' }],
}
