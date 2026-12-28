import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The states of settings, the Inbox, Artifacts and the catalog that need something to go wrong or a button pressed.

const answer = (page: Page, path: string, status: number, body: unknown = { error: { message: 'The server is having trouble.' } }) =>
  page.route((url) => url.pathname.endsWith(path), (route) => route.fulfill({ status, json: body }))
const go = (page: Page, to: string) => page.evaluate((hash) => (location.hash = hash), to)
const see = (page: Page, text: string | RegExp) => page.getByText(text).first().waitFor()
const press = (page: Page, name: string | RegExp) => page.getByRole('button', { name }).first().click()
const tab = (page: Page, name: string) => page.getByRole('tab', { name }).click()

const at = (to: string, run: (page: Page) => Promise<unknown>, extra: object = {}) => ({
  ...extra,
  run: async (page: Page) => {
    await go(page, to)
    await run(page)
  },
})
/** `path` answers `status` from before the view asks. */
const broken = (to: string, path: string, status: number, text: string | RegExp, body?: unknown, extra: object = {}) => ({
  refused: 'status of',
  ...extra,
  run: async (page: Page) => {
    await answer(page, path, status, body)
    await go(page, to)
    await see(page, text)
  },
})
const settings = (section: string) => `/settings?section=${section}`

export default {
  'key-made': at(settings('api-keys'), async (page) => {
    await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
    await page.getByLabel('Key name').fill('Nightly job')
    await press(page, 'Create key')
    await press(page, 'Copy')
    await see(page, 'Copied')
  }),
  'keys-sign-out': at(settings('api-keys'), async (page) => {
    await press(page, /^Sign out (the other|all)/)
    await page.getByRole('dialog').waitFor()
  }),
  'developer-apps': at(settings('api-keys'), async (page) => {
    const popup = page.context().waitForEvent('page')
    await page.getByRole('region', { name: 'For developers' }).getByRole('button').last().click()
    const opened = await popup
    if (!opened.url().includes('/settings/developer')) throw new Error(`Opened ${opened.url()}`)
    await opened.close()
  }, { refused: 'Failed to load' }),
  'shortcut-record': at(settings('shortcuts'), async (page) => {
    await page.getByRole('button', { name: /^Change the shortcut of/ }).first().click()
    await see(page, 'Press the new shortcut')
  }),
  'shortcut-taken': at(settings('shortcuts'), async (page) => {
    await page.getByRole('button', { name: /^Change the shortcut of/ }).first().click()
    await page.keyboard.press('Control+Shift+D')
    await page.getByRole('alert').first().waitFor()
  }),
  'members-error': broken(settings('members'), '/v1/orgs/members', 500, 'Try again'),
  'repos-none': broken(settings('repositories'), '/v1/github/repositories', 200, 'No repositories linked', { repositories: [] }),
  'repos-error': broken(settings('repositories'), '/v1/github/repositories', 500, 'Try again'),
  'repos-not-set-up': broken(settings('repositories'), '/v1/github/app', 200, /isn't set up yet/, { configured: false }),
  'review-error': {
    refused: 'status of',
    run: async (page: Page) => {
      await answer(page, '/v1/policies/review-events', 500)
      await go(page, settings('general'))
      await page.getByText(/Couldn't load the code review settings/).scrollIntoViewIfNeeded()
    },
  },
  'devices-approvals': at(settings('general'), async (page) => {
    await page.getByRole('switch', { name: /approvals for new devices/i }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Save' }).click()
    await see(page, /New devices now need/)
  }),
  'skill-import': at(settings('skills'), async (page) => {
    await see(page, 'release-notes')
    await page.getByLabel('Import SKILL.md').setInputFiles({ name: 'SKILL.md', mimeType: 'text/markdown', buffer: Buffer.from('---\nname: tidy-commits\ndescription: Tidy commits before a push.\n---\nSquash the noise.\n') })
    await see(page, 'tidy-commits')
  }),
  'skill-export': at(settings('skills'), async (page) => {
    await press(page, /^release-notes$/)
    const download = page.waitForEvent('download')
    await press(page, /^More for/)
    await page.getByRole('menuitem', { name: 'Export…' }).click()
    await download
    await see(page, 'Saved SKILL.md.')
  }),
  'library-open': at(settings('skill-library'), async (page) => {
    await press(page, /code-review/)
    await see(page, /· Read-only$/)
  }),
  'library-old': {
    refused: 'status of',
    run: async (page: Page) => {
      await answer(page, '/v1/skill-library', 404)
      await go(page, settings('skill-library'))
      await see(page, "The skill library isn't available")
    },
  },
  'library-empty': {
    run: async (page: Page) => {
      await answer(page, '/v1/skill-library', 200, { skills: [] })
      await go(page, settings('skill-library'))
      await see(page, 'The library is empty')
    },
  },
  'promotions-mine': at(settings('skill-requests'), async (page) => {
    await see(page, 'Waiting for my approval')
    await page.getByText('My requests').click()
    await see(page, /No requests here/)
  }),
  // As a notice in the Inbox opens them.
  'promotion-opened': at(settings('skill-requests&row=request:spr_1'), async (page) => void (await page.getByRole('button', { name: 'Show changes from approved version' }).or(page.getByRole('button', { name: 'Approve…' })).first().waitFor())),
  'instructions-off': broken(settings('instructions'), '/v1/agent-instructions', 404, /aren't turned on for your account/),
  'inbox-read-all': at('/inbox', async (page) => {
    await press(page, 'Read all')
    await page.getByRole('button', { name: 'Read all' }).waitFor({ state: 'hidden' }).catch(() => {})
    await tab(page, 'Unread').catch(() => {})
  }),
  'inbox-off': broken('/inbox', '/v1/notifications', 404, /support the Inbox yet/),
  // This computer's sessions still show: the failure is one line over them, with a way to try again.
  'inbox-error': {
    refused: 'status of',
    run: async (page: Page) => {
      await answer(page, '/v1/notifications', 500)
      await go(page, '/inbox')
      const line = page.getByRole('alert').filter({ hasText: "Couldn't load updates from your organization. The server is having trouble." })
      await line.getByRole('button', { name: 'Try again' }).waitFor()
      await see(page, 'Ready and recent')
    },
  },
  'inbox-empty': broken('/inbox', '/v1/notifications', 200, /No requests|caught up/, { items: [] }, { world: 'empty' }),
  'artifacts-empty': {
    world: 'empty',
    run: async (page: Page) => {
      await answer(page, '/v1/artifacts', 200, { artifacts: [] })
      await answer(page, '/v1/pages', 200, { pages: [] })
      await go(page, '/library')
      await see(page, /Nothing here yet/)
    },
  },
  'artifacts-error': broken('/library', '/v1/artifacts', 500, /Couldn't/),
  'catalog-loading': {
    run: async (page: Page) => {
      await page.route((url) => url.pathname.endsWith('/v1/catalog'), () => {})
      await go(page, settings('catalog'))
      await page.getByRole('combobox', { name: 'Kind' }).waitFor()
    },
  },
  'catalog-error': broken(settings('catalog'), '/v1/catalog', 500, 'Try again'),
  'catalog-none': broken(settings('catalog'), '/v1/catalog', 404, "The catalog isn't available on this Nexus server yet."),
  'catalog-unreachable': {
    refused: 'net::',
    run: async (page: Page) => {
      await page.route((url) => url.pathname.endsWith('/v1/catalog'), (route) => route.abort())
      await go(page, settings('catalog'))
      await see(page, /Couldn't reach Nexus/)
    },
  },
  'catalog-no-picks': broken(settings('catalog'), '/v1/showcase', 404, 'Review kit'),
  'bring-setup-folder': at(settings('bring-setup'), async (page) => {
    await see(page, 'changelog-draft')
    await see(page, 'Choose folder…')
  }),
  'library-team': {
    run: async (page: Page) => {
      await answer(page, '/v1/skill-library', 200, { skills: [{ id: 'sk_t', name: 'deploy-checks', description: 'What to check before a deploy.', latestVersion: 3, updatedAt: '2026-12-01T12:00:00Z', scope: 'team', teamId: 'team_web', approvedAt: '2026-11-20T12:00:00Z' }] })
      await go(page, settings('skill-library'))
      await see(page, 'deploy-checks')
    },
  },
  'inbox-more': {
    run: async (page: Page) => {
      const note = (id: string, title: string) => ({ id, category: 'account', event: 'x', title, createdAt: '2026-12-01T12:00:00Z', readAt: null })
      await page.route(
        (url) => url.pathname.endsWith('/v1/notifications'),
        (route) => (new URL(route.request().url()).searchParams.get('cursor') ? route.fulfill({ status: 500, json: { error: { message: 'The server is having trouble.' } } }) : route.fulfill({ json: { items: [note('n1', 'A first notice')], nextCursor: 'more' } })),
      )
      await go(page, '/inbox')
      await press(page, 'Load more')
      await see(page, /Couldn't load more/)
    },
    refused: 'status of',
  },
  'inbox-mark-error': {
    refused: 'status of',
    run: async (page: Page) => {
      await page.route((url) => /\/v1\/notifications\/[^/]+\/done$/.test(url.pathname), (route) => route.fulfill({ status: 500, json: { error: { message: 'The server is having trouble.' } } }))
      await go(page, '/inbox')
      const row = page.getByRole('listitem').filter({ hasText: 'A spending limit stopped a call' }).first()
      await row.hover()
      await row.getByRole('button', { name: 'Done' }).click()
      await see(page, /Couldn't save the change/)
    },
  },
  'catalog-refused-kind': {
    refused: 'status of',
    run: async (page: Page) => {
      await page.route((url) => url.pathname.endsWith('/v1/catalog') && url.searchParams.get('kind') === 'mcp', (route) => route.fulfill({ status: 400, json: { error: { message: 'Unknown kind.' } } }))
      await go(page, settings('catalog'))
      await see(page, 'Review kit')
      await page.getByRole('combobox', { name: 'Kind' }).click()
      await page.getByRole('option', { name: 'Setups' }).waitFor()
      await page.getByRole('option', { name: 'MCP servers' }).waitFor({ state: 'detached' })
    },
  },
  'catalog-theme': at(settings('catalog'), async (page) => {
    await press(page, /^Ink$/)
    await see(page, 'Themes and bots are added from their page on the web.')
  }),
  'bring-setup-pressed': at(settings('bring-setup'), async (page) => {
    await see(page, 'changelog-draft')
    page.once('dialog', (dialog) => void dialog.accept('~/code/website'))
    await press(page, 'Choose folder…')
    await see(page, /code\/website/)
  }),
  'promotion-withdraw': at(settings('skill-requests'), async (page) => {
    await press(page, /^triage/)
    await press(page, /^Withdraw/)
    await page.getByRole('alertdialog').or(page.getByRole('dialog')).or(page.getByText(/Withdraw this request|Withdraw every/)).first().waitFor()
  }),
  'team-usage-by-person': at(settings('usage') + '&row=team%3Aplatform', (page) => see(page, /Only the team/)),
  'usage-agents-narrow': at(settings('usage-agents'), (page) => see(page, 'Personal subscriptions'), { size: [900, 640] }),
  'usage-agents-phone': at(settings('usage-agents'), (page) => see(page, 'By agent'), { size: [390, 800] }),
  'usage-cloud-narrow': at(settings('usage-cloud'), (page) => see(page, 'By person'), { size: [900, 640] }),
  'connections-mine-narrow': at(settings('connections'), (page) => see(page, 'Google Drive'), { size: [900, 640] }),
  'connections-narrow': at(settings('connector-rules'), (page) => see(page, 'Access'), { size: [900, 640] }),
  'mcp-narrow': at(settings('mcp'), (page) => see(page, /MCP/), { size: [900, 640] }),
} satisfies Shots
