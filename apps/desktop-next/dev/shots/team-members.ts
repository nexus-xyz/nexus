import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const team = {
  id: 'team_platform',
  slug: 'platform',
  name: 'Platform',
  level: 'department',
  parent: '',
  description: 'Runs the pipes.',
  createdAt: '2026-01-05T00:00:00Z',
  members: 4,
  pending: 1,
  headcount: 5,
  childCount: 1,
  myRole: 'lead',
  isDefault: false,
  memberList: [
    { userId: 'u_ana', email: 'ana@example.com', name: 'Ana Lima', role: 'lead', isDefault: true },
    { userId: 'u_sam', email: 'sam@example.com', name: 'Sam Example', role: 'member', isDefault: false },
    { userId: 'u_alex', email: 'alexandria.montgomery-fitzgerald@very-long-company.example', name: 'Alexandria Montgomery-Fitzgerald', role: 'member', isDefault: false },
    { userId: 'u_kim', email: 'kim@example.com', name: 'Kim Park', role: 'lead', isDefault: false },
  ],
  pendingList: [{ id: 'p_1', teamId: 'team_platform', team: 'platform', email: 'new.person.with.a.long.email.address@example.com', role: 'member', home: true, createdAt: '2026-12-20T00:00:00Z' }],
  path: [],
  children: [{ slug: 'core', name: 'Core', level: 'team', members: 1, pending: 0, childCount: 0 }],
}

const open = async (page: Page) => {
  await page.getByRole('button', { name: 'Platform', exact: true }).waitFor()
  await page.route('**/v1/teams/platform', (route) => (route.request().method() === 'GET' ? route.fulfill({ json: team }) : route.fallback()))
  await page.getByRole('button', { name: 'Platform', exact: true }).click()
  await page.getByRole('table', { name: 'Members of the team' }).waitFor()
  await page.getByRole('button', { name: 'Remove Alexandria Montgomery-Fitzgerald' }).waitFor()
  await page.getByRole('table', { name: 'Members of the team' }).evaluate((table) => table.scrollIntoView({ block: 'center' }))
  const table = page.getByRole('table', { name: 'Members of the team' })
  const lead = table.getByRole('row').filter({ hasText: 'Ana Lima' }).getByText('Lead', { exact: true })
  if ((await lead.filter({ visible: true }).count()) !== 1) throw new Error('Show the role exactly once')
  if (await table.evaluate((el) => el.parentElement!.scrollWidth > el.parentElement!.clientWidth)) throw new Error('The members table runs off its card')
  for (const text of [team.memberList[2]!.name, team.memberList[2]!.email, team.pendingList[0]!.email]) {
    if (await table.getByText(text, { exact: true }).evaluate((el) => el.scrollWidth > el.clientWidth)) throw new Error('The member identity is cut off')
  }
}

const shot = (size?: [number, number]) => ({ path: '/settings?section=teams', size, run: open })

export default {
  members: shot([1280, 800]),
  'members-1000': shot([1000, 900]),
  'members-860': shot([860, 900]),
  'members-390': shot([390, 844]),
} satisfies Shots
