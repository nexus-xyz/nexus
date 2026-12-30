import assert from 'node:assert/strict'
import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'

// Every button of Settings that writes, pressed against the fake. The fake refuses what Gateway would (a missing
// If-Match, scope or reason), and a refusal fails the state: the dialog stays, or "Saved" never shows.

const write = (section: string, act: (page: Page) => Promise<unknown>) => ({
  path: `/settings?section=${section}`,
  run: async (page: Page) => {
    await act(page)
  },
})
const click = (scope: Page | Locator, name: string | RegExp) => scope.getByRole('button', { name, exact: typeof name === 'string' }).first().click()
/** Press the dialog's action and wait for it to close, which it does only when Gateway took the change. */
const confirm = async (page: Page, action: string | RegExp) => {
  await click(page.getByRole('dialog'), action)
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
}
// Views stay in the page hidden, with the same words.
const see = (scope: Page | Locator, text: string | RegExp) => scope.getByText(text).filter({ visible: true }).first().waitFor()
/** One of the things behind a skill's "...". */
const more = async (page: Page, name: string) => {
  await click(page, /^More for/)
  await page.getByRole('menuitem', { name }).click()
}
const choose = async (page: Page, label: string, option: string) => {
  await page.getByRole('combobox', { name: label }).first().click()
  await page.getByRole('option', { name: option, exact: true }).click()
}

/** The artifact is a chip over the message box; the box holds the person's own words, here none yet. */
const referred = async (page: Page, title: string) => {
  await page.getByRole('list', { name: 'Referenced artifacts' }).filter({ visible: true }).getByText(title, { exact: true }).waitFor()
  assert.equal(await page.locator('textarea[data-composer]').filter({ visible: true }).inputValue(), '')
}

const sharing = (keyboard: boolean) => write('general', async (page) => {
  const dialog = page.getByRole('dialog')
  const access = page.getByRole('combobox', { name: 'External access' })
  if (keyboard) {
    await access.press('Enter')
    await page.getByRole('option', { name: 'Specific people' }).press('Enter')
  } else {
    await choose(page, 'External access', 'Specific people')
  }
  await dialog.waitFor()
  assert.match(await dialog.innerText(), /Now: Anyone with the link[.\s]+After: Specific people/)
  await page.keyboard.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  assert.equal(await access.innerText(), 'Anyone with the link')
  await page.getByLabel('Allowed email domains', { exact: true }).fill('@Example.org, partner.test')
  const save = page.getByRole('button', { name: 'Save: Allowed email domains' })
  if (keyboard) await save.press('Enter')
  else await save.click()
  await dialog.waitFor()
  assert.match(await dialog.innerText(), /Now: Any domain[.\s]+After: example.org, partner.test/)
})

export default {
  'sharing-question': sharing(false),
  'sharing-keyboard': sharing(true),
  'sync-nothing': write('general', async (page) => {
    await choose(page, "What leaves a person's computer", 'Nothing')
    await confirm(page, 'Save')
    const row = page.getByRole('region', { name: 'Synced sessions' })
    await row.getByText('Nothing', { exact: true }).waitFor()
    assert.match(await row.innerText(), /Only usage numbers sync/)
  }),
  'stop-bots': write('bot-rules', async (page) => {
    await page.getByRole('switch', { name: 'Personal bots' }).click()
    const dialog = page.getByRole('dialog')
    await dialog.waitFor()
    assert.match(await dialog.innerText(), /Nexus/)
  }),
  setup: write('bring-setup', async (page) => {
    await click(page, /^Import \d/)
    await see(page, 'changelog-draft: imported as a skill')
    await see(page, /added to your instructions/)
    await see(page, 'A skill with this name is already in Nexus')
    // Publishing asks first, one skill or all of them.
    await click(page, /^Publish .* to your profile$/)
    await confirm(page, 'Publish')
    await click(page, 'Publish these as one setup')
    await click(page.getByRole('dialog'), 'Show the text of changelog-draft')
    await see(page, 'Read the log.')
    await page.waitForTimeout(700)
    await click(page.getByRole('dialog'), 'Publish')
    await page.getByRole('button', { name: 'On your profile' }).nth(1).waitFor()
  }),
  // Only the servers that the person picks, each with what it runs.
  'setup-servers': write('bring-setup', async (page) => {
    await see(page, 'npx -y @sentry/mcp-server --host sentry.example.com')
    await see(page, /Already in your MCP servers as linear/)
    assert.equal(await page.getByRole('checkbox', { name: 'Import automations' }).isEnabled(), false)
    assert.equal(await page.getByRole('checkbox', { name: 'Import sentry' }).isChecked(), false)
    await page.getByRole('checkbox', { name: 'Import sentry' }).click()
    await see(page, 'so this one is added as sentry-2')
    await click(page, 'Import 3')
    await see(page, 'sentry-2: added to your MCP servers. Add a value for SENTRY_ACCESS_TOKEN there.')
    await page.getByRole('button', { name: 'Publish these as one setup' }).waitFor()
    await click(page, 'Open MCP servers')
    await page.getByRole('switch', { name: 'sentry-2' }).waitFor()
    assert.equal(await page.getByRole('switch', { name: 'notes' }).count(), 0)
  }),
  // All that others will see, one server that stays out, and what then goes to the server.
  'setup-publish': write('bring-setup', async (page) => {
    await see(page, 'npx -y @sentry/mcp-server --host sentry.example.com')
    await page.getByRole('checkbox', { name: 'Import sentry' }).click()
    await page.getByRole('checkbox', { name: 'Import notes' }).click()
    await click(page, 'Import 4')
    await click(page, 'Publish these as one setup')
    const dialog = page.getByRole('dialog')
    await dialog.getByText('My setup: 1 skill and 1 MCP server.').waitFor()
    await dialog.getByText('Left out: something that looked like a key was left out of it.').waitFor()
    await page.waitForTimeout(700)
    const [sent] = await Promise.all([page.waitForRequest((one) => one.method() === 'POST' && one.url().endsWith('/v1/profile/items')), click(dialog, 'Publish')])
    assert.deepEqual((sent.postDataJSON() as { manifest: { mcpServers: unknown } }).manifest.mcpServers, [{ name: 'sentry', transport: 'stdio', command: 'npx', args: ['-y', '@sentry/mcp-server', '--host', 'sentry.example.com'], env: ['SENTRY_ACCESS_TOKEN'] }])
    await page.getByRole('button', { name: 'On your profile' }).waitFor()
  }),
  appearance: write('appearance', async (page) => {
    await page.getByRole('radio', { name: 'Fit window' }).click()
    await page.locator(':root[data-width=fit]').waitFor()
    const motion = page.getByRole('switch', { name: 'Reduce motion' })
    const sounds = page.getByRole('switch', { name: 'Sounds' })
    await motion.click()
    await page.locator(':root[data-reduce-motion]').waitFor()
    assert.equal(await sounds.isChecked(), false, 'Reduced motion silences sounds')
    assert.ok(await sounds.isDisabled())
    await page.emulateMedia({ reducedMotion: 'no-preference' })
    assert.ok(await sounds.isDisabled())
    await motion.click()
    await sounds.and(page.locator(':enabled')).waitFor()
    assert.ok(await sounds.isChecked(), 'The saved sound preference returns')
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await sounds.and(page.locator(':disabled')).waitFor()
    assert.equal(await sounds.isChecked(), false)
    await motion.click()
    await sounds.scrollIntoViewIfNeeded()
  }),
  'conversation-width': write('appearance', async (page) => {
    await page.getByRole('radio', { name: 'Custom' }).click()
    await page.getByRole('slider', { name: 'Share of the window' }).fill('100')
    const line = page.getByText(/In this window: column/)
    await line.scrollIntoViewIfNeeded()
    const size = page.viewportSize()!
    if (size.width === 390) {
      assert.match(await line.innerText(), /column 342 px/)
      await page.setViewportSize({ ...size, width: 500 })
      await page.getByText(/column 452 px/).waitFor()
      await page.setViewportSize(size)
      await page.getByText(/column 342 px/).waitFor()
    }
  }),
  devices: { refused: '404', ...write('cloud-machines', async (page) => {
    await choose(page, 'Your computer for cloud sessions', 'Build box')
    await see(page, 'Saved')
  }) },
  // The last publish is refused on purpose.
  skills: { refused: '400', ...write('skills', async (page) => {
    // A new skill, its next version, a promotion request, publishing, and deleting.
    await click(page, 'New skill')
    await page.getByLabel('SKILL.md').fill('---\nname: triage-notes\ndescription: Sort new issues\n---\n\nRead them.\n')
    await click(page, 'Create skill')
    await click(page, 'triage-notes')
    await page.getByRole('button', { name: /^More for/ }).click()
    await page.getByRole('menuitem', { name: /Copy SHA-256 ?[0-9a-f]{64}/ }).waitFor()
    await page.keyboard.press('Escape')
    await click(page, 'Edit')
    await page.getByLabel('SKILL.md').fill('---\nname: triage-notes\ndescription: Sort new issues by what they touch, who reported them and how old they are, then say which can wait, which need a person today, and which are the same problem told twice, with a short reason for each one of them\n---\n\nRead them twice.\n')
    await click(page, 'Save next version')
    await see(page, 'Version 2')
    await more(page, 'Add to the library…')
    await page.getByLabel('Optional note').fill('We use it daily.')
    await click(page, 'Send request')
    await see(page, 'Version 2')
    await more(page, 'Publish as setup…')
    await confirm(page, 'Publish')
    // A secret in the text stops the publish, and the dialog says why.
    await page.getByRole('button', { name: 'Your skills', exact: true }).click()
    await click(page, 'New skill')
    await page.getByLabel('SKILL.md').fill('---\nname: leaky\ndescription: Holds a key\n---\n\nUse ' + 'AKIA' + 'ABCDEFGHIJKLMNOP' + '.\n')
    await click(page, 'Create skill')
    await click(page, 'leaky')
    await more(page, 'Publish as setup…')
    await click(page.getByRole('dialog'), 'Publish')
    await see(page, /looks like it holds a secret value/)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Your skills', exact: true }).click()
    await click(page, 'triage-notes')
    await more(page, 'Delete…')
    await confirm(page, 'Delete every version')
    await page.getByRole('radio', { name: 'Acme' }).click()
    await page.getByRole('navigation', { name: 'Settings' }).getByRole('button', { name: 'Skills', exact: true }).click()
    await page.getByRole('tab', { name: 'Requests' }).click()
    await click(page, 'triage')
    await click(page, 'Reject…')
    await page.getByLabel('Reason').fill('It sends issue text elsewhere.')
    await click(page, 'Reject request')
    await see(page, 'Rejected')
  }) },
  catalog: write('catalog', async (page) => {
    await click(page, 'Review kit')
    await click(page, 'Add to Nexus')
    await see(page, 'Added to Nexus: 1 skill.')
  }),
  general: write('general', async (page) => {
    await page.getByRole('switch', { name: 'Allow personal plans' }).click()
    await confirm(page, 'Save')
    await page.getByLabel('Days to keep sessions with no project').fill('30')
    await click(page.getByRole('region', { name: 'History and agents' }), 'Save')
    await confirm(page, 'Save')
    // A second edit after the first: the version moved.
    await choose(page, 'Automated reviews', 'Comment only')
    await see(page.getByRole('dialog'), /After: Comment only/)
    await confirm(page, 'Save')
    await choose(page, 'Automated reviews', 'Approve and request changes')
    await confirm(page, 'Save')
    await page.getByRole('combobox', { name: 'Automated reviews' }).filter({ hasText: 'Approve' }).waitFor()
    await page.getByLabel('Allowed email domains', { exact: true }).fill('@Acme.com, partner.test')
    await click(page, 'Save: Allowed email domains')
    await confirm(page, 'Save')
    await page.getByLabel('Maximum expiry for public links, in days').fill('7')
    await click(page, 'Save: link expiry')
    await see(page.getByRole('dialog'), /Now: 30 days. After: 7 days/)
    await confirm(page, 'Save')
    await page.getByRole('switch', { name: 'Require an expiry for public links' }).click()
    await confirm(page, 'Save')
    await choose(page, 'Search model', 'Claude Sonnet 5.6')
    await see(page.getByRole('dialog'), /After: Claude Sonnet 5.6/)
    await confirm(page, 'Save')
    await page.getByRole('combobox', { name: 'Search model' }).filter({ hasText: 'Sonnet' }).waitFor()
    await page.getByRole('switch', { name: 'Web search' }).click()
    await confirm(page, 'Save')
    // Last: with no one outside, the rules for outside links go away.
    await choose(page, 'External access', 'No one outside')
    await confirm(page, 'Save')
    await page.getByLabel('Maximum expiry for public links, in days').waitFor({ state: 'hidden' })
  }),
  // What Privacy saves, Members reads back.
  presence: write('privacy', async (page) => {
    await page.getByRole('switch', { name: "Show when I'm online" }).click()
    await see(page, 'Saved')
    await page.getByRole('radio', { name: 'Acme' }).click()
    await page.getByRole('navigation', { name: 'Settings' }).getByRole('button', { name: 'People' }).click()
    await see(page, 'Hidden from teammates')
  }),
  members: write('members', async (page) => {
    await page.getByLabel('Emails, separated by commas').fill('lee@example.com')
    await click(page, 'Send invite')
    await see(page, 'Invitation sent')
    // No seat is left: a second invitation buys one first.
    await page.getByLabel('Emails, separated by commas').fill('noa@example.com')
    await click(page, 'Send invite')
    await confirm(page, 'Add seat and invite')
    await see(page, 'Added 1 seat.')
    await click(page, 'Resend the invitation to ravi@example.com')
    await see(page, 'Sent a new invitation link to ravi@example.com. The old link stops working.')
    await click(page, 'Revoke the invitation to jo@example.com')
    await confirm(page, 'Revoke')
    await page.getByRole('button', { name: 'Revoke the invitation to jo@example.com' }).waitFor({ state: 'hidden' })
    await click(page, 'Actions for Kim Park')
    await page.getByRole('menuitem', { name: 'Make an admin' }).click()
    await see(page, 'Kim Park is now an admin.')
    await click(page, 'Actions for Ana Lima')
    await page.getByRole('menuitem', { name: /Make owner/ }).click()
    await confirm(page, 'Make owner')
    await click(page, 'Actions for Kim Park')
    await page.getByRole('menuitem', { name: /Remove from organization/ }).click()
    await confirm(page, 'Remove from organization')
    await page.getByLabel('Domain', { exact: true }).fill('acme.test')
    await click(page, 'Add domain')
    await see(page, 'acme.test')
    await click(page.getByRole('region', { name: 'Email domains' }), 'Remove')
    await confirm(page, 'Remove')
  }),
  'usage-by-team': write('teams', async (page) => {
    await click(page, 'Platform')
    await click(page, 'Usage by person')
    await see(page, /Only the team/)
    await see(page, 'Ana Lima')
    await click(page, 'All teams')
    await page.getByText(/Only the team/).waitFor({ state: 'detached' })
  }),
  // The message box gets the artifact's source as a file and its reference under the text. Nothing is sent.
  'artifacts-add': {
    path: '/library?tab=org',
    run: async (page) => {
      await click(page, 'Actions for Launch plan')
      await page.getByRole('menuitem', { name: 'Add to a session…' }).click()
      await page.getByRole('option', { name: 'New session', exact: true }).first().click()
      await referred(page, 'Launch plan')
      await see(page, /^Launch plan \(.*\)\.md$/)
    },
  },
  'artifacts-add-session': {
    path: '/library',
    run: async (page) => {
      await click(page, 'Actions for Spend dashboard')
      await page.getByRole('menuitem', { name: 'Add to a session…' }).click()
      await page.getByLabel('Search sessions').fill('date library')
      await page.getByRole('option', { name: 'Pick a date library' }).click()
      await referred(page, 'Spend dashboard')
      await see(page, /^Spend dashboard \(.*\)\.txt$/)
    },
  },
  teams: write('teams', async (page) => {
    await click(page, 'Cancel invite of new@example.com')
    await confirm(page, 'Cancel in every team')
    await see(page, 'No one pending')
    await click(page, 'New team')
    await page.getByLabel('Name', { exact: true }).fill('Design')
    await click(page, 'Create team')
    // Someone who is here, then someone who has yet to join.
    await page.getByLabel('Email of the person').fill('sam@example.com')
    await click(page, 'Add to team')
    await click(page, 'Make my default')
    await see(page, 'Design is now your default team.')
    await page.getByLabel('Email of the person').fill('lee@example.com')
    await click(page, 'Add to team')
    await see(page, /when they sign up with that email/)
    await click(page, 'Cancel invite of lee@example.com')
    await confirm(page, 'Cancel invite')
    await click(page, 'Remove Sam Example')
    await confirm(page, 'Remove from team')
    // Kind, parent and short name, twice, so the version moved in between.
    await page.getByLabel('Kind').fill('guild')
    await choose(page, 'Parent team', 'Platform')
    await click(page, 'Save changes')
    await see(page, 'Saved')
    await page.getByLabel('Short name').fill('design-guild')
    await click(page, 'Save changes')
    // The page reads the team again under its new name: nothing is left to save.
    await page.locator('button:disabled', { hasText: 'Save changes' }).waitFor()
    await click(page, 'Delete team')
    await confirm(page, 'Delete team')
    // A team with a team under it goes with it.
    await click(page, 'Platform')
    await click(page, 'Delete team')
    await confirm(page, 'Delete platform and the teams under it')
    await see(page, 'No teams yet')
  }),
  policy: write('model-policy', async (page) => {
    const org = page.getByRole('region', { name: 'Organization' })
    await click(page, 'Edit the patterns of Organization')
    await page.getByLabel('Organization: block').fill('openai/gpt-4*, xai/*')
    await click(org, 'Review changes')
    await confirm(page, 'Apply changes')
    await see(page, /Saved\. 3 supported models allowed here/)
    // An agent's rule with chips, saved twice so the version moved.
    const codex = page.getByRole('region', { name: 'Codex' })
    await choose(page, 'Codex: which models', 'Only these…')
    await choose(page, 'Codex: add a model', 'GPT-5 Codex')
    await click(codex, 'Review changes')
    await confirm(page, 'Apply changes')
    await choose(page, 'Codex: default model', 'GPT-5 Codex')
    await click(codex, 'Review changes')
    await confirm(page, 'Apply changes')
    // A limit, then a pause that is ended.
    await click(page, 'Add control')
    await choose(page, 'Control', 'Limit')
    await page.getByLabel('Reason').fill('Spend is high.')
    await page.getByRole('switch', { name: 'Allow only Claude Sonnet 5.6' }).click()
    await click(page.getByRole('region', { name: 'Temporary controls' }), 'Limit')
    await see(page, 'Limited')
    await click(page, 'Add control')
    await page.getByLabel('Reason').fill('An incident.')
    await click(page.getByRole('region', { name: 'Temporary controls' }), 'Pause')
    await confirm(page, 'Pause now')
    await page.getByLabel('Model to test').fill('anthropic/claude-sonnet-5-6')
    await click(page, 'Test')
    await see(page, /An incident\. · From organization/)
    await page.getByRole('button', { name: 'End now' }).nth(1).click()
    await confirm(page, 'End control')
    // A team's own rule.
    await choose(page, 'Policy for', 'Team Core')
    await choose(page, 'Allowed models: which models', 'All except…')
    await choose(page, 'Allowed models: add a model', 'Grok 5')
    await click(page, 'Review changes')
    await confirm(page, 'Apply changes')
    await see(page, /Saved\./)
  }),
  providers: write('providers', async (page) => {
    await click(page, 'Add a Google key')
    await page.getByLabel('Google API key').fill('AIza-1234567890')
    await click(page, 'Save key')
    await see(page, 'Saved your Google key ending 7890.')
    await see(page, /^ending in ?7890$/)
    await click(page, 'Replace the Google key')
    await page.getByLabel('Google API key').fill('AIza-0000004321')
    await click(page, 'Save key')
    await see(page, /^ending in ?4321$/)
    await click(page, 'Remove the Google key')
    await confirm(page, 'Remove key')
    await page.getByRole('switch', { name: 'Google is on' }).click()
    await confirm(page, 'Turn off')
    await page.locator('[role=switch][aria-label="Google is on"][aria-checked=false]').waitFor()
    await see(page, 'Google is off. Calls no longer use it.')
    await page.getByRole('switch', { name: 'Google is on' }).click()
    await confirm(page, 'Turn on')
  }),
  // Somebody who has not connected GitHub yet.
  connections: { ...write('connections', async (page) => {
    await click(page.locator('[data-anchor=github]'), 'Connect your own')
    await see(page, /Approve it in your browser/)
    await click(page.locator('[data-anchor=jira]'), 'Connect')
    await page.getByLabel('Site', { exact: true }).fill('acme.atlassian.net')
    await page.getByLabel("Email").fill('sam@example.com')
    await page.locator('input[type=password]').fill('token-123')
    await page.locator('form').getByRole('button', { name: 'Connect' }).click()
    await see(page, 'Connected Jira.')
    await click(page.getByRole('dialog'), 'Close')
    await click(page, 'Linear')
    await click(page.getByRole('dialog'), 'Disconnect sam@example.com')
    // The question lies over the drawer, which is a dialog too.
    const asked = page.getByRole('dialog', { name: 'Disconnect your Linear account?' })
    await click(asked, 'Disconnect')
    await asked.waitFor({ state: 'hidden' })
    await click(page.getByRole('dialog'), 'Close')
    await page.evaluate(() => void (location.hash = '/settings?section=connector-rules'))
    await page.getByRole('switch', { name: 'Write access in sessions' }).click()
    await confirm(page, 'Allow')
    await click(page, 'GitHub')
    await click(page, 'Edit write permissions of GitHub')
    await page.getByRole('checkbox', { name: 'Review a pull request' }).click()
    await click(page.getByRole('dialog'), 'Review')
    await click(page.getByRole('dialog'), 'Save')
    await see(page, '1 allowed')
    // A question lies over the drawer, which is a dialog too, and goes when the change is taken.
    const change = async () => {
      const question = page.getByRole('dialog', { name: 'Change access to GitHub?' })
      await click(question, 'Change')
      await question.waitFor({ state: 'hidden' })
    }
    await page.getByRole('dialog', { name: 'GitHub' }).getByRole('combobox', { name: 'Access to GitHub' }).click()
    await page.getByRole('option', { name: 'Everyone', exact: true }).click()
    await change()
    // Teams narrow it, and the organization connects its own account.
    await page.getByRole('button', { name: /^Teams that can use GitHub/ }).click()
    await page.getByRole('option', { name: 'Core', exact: true }).click()
    await page.getByRole('option', { name: 'Platform', exact: true }).click()
    await page.keyboard.press('Escape')
    await click(page, 'Save the teams of GitHub')
    await change()
    await see(page, /^Only these teams can use it/)
    await click(page.getByRole('dialog'), 'Close')
    await click(page.getByRole('region', { name: 'Access', exact: true }), 'Slack')
    await click(page, "Connect Acme's Slack account")
    await click(page.getByRole('dialog'), 'Close')
    await page.evaluate(() => void (location.hash = '/settings?section=connections'))
    await click(page.locator('[data-anchor=github]'), 'GitHub')
    await see(page, 'Read a repository')
  }), world: 'cloud-needs-slow' },
  billing: write('billing', async (page) => {
    await click(page, /^Buy \$25/)
    await confirm(page, /^Buy \$25/)
    await page.getByRole('switch', { name: 'Auto top-up' }).click()
    await confirm(page, /Turn (on|off)/)
    await page.getByRole('switch', { name: 'Pay as you go' }).click()
    await confirm(page, /Turn (on|off)/)
    // The top-up is on now: its amounts can change.
    await page.getByRole('switch', { name: 'Auto top-up', checked: true }).waitFor()
    await page.getByLabel('Top-up amounts: Add').fill('40')
    await click(page.locator('[data-anchor=topup-amounts]'), 'Save')
    await confirm(page, 'Save')
    await see(page, /Adds \$40/)
    await page.getByLabel('Monthly limit, in US dollars').fill('300')
    await click(page.locator('[data-anchor=limit]'), 'Save')
    await confirm(page, 'Save')
    await page.locator('[data-anchor=limit]').getByRole('button', { name: 'Save' }).waitFor({ state: 'detached' })
    await click(page, 'Manage in Stripe')
    // A plan and seats change only after the priced preview is confirmed; a seat is given and taken back.
    await click(page, 'Switch to Teams Max')
    await see(page, /412\.50 today/)
    await confirm(page, 'Confirm')
    await page.getByRole('button', { name: 'Switch to Teams Pro' }).waitFor()
    await page.getByLabel('Number of seats').fill('4')
    await click(page, 'Review')
    await confirm(page, 'Confirm')
    await see(page, /2 of 4 in use/)
    await click(page, 'Give a seat to Kim Park')
    await see(page, /3 of 4 in use/)
    await click(page, 'Remove the seat of Kim Park')
    await see(page, /2 of 4 in use/)
    await click(page, 'Receipt')
    await click(page, 'More options')
    await page.getByLabel('Promo or partner code').fill('SPRING20')
    await click(page, 'Redeem')
    await page.getByRole('textbox', { name: 'Promo or partner code' }).and(page.locator('[value=""]')).waitFor()
  }),
  budgets: write('usage', async (page) => {
    await page.getByRole('tab', { name: 'Budgets' }).click()
    for (const [what, amount] of [['the organization budget', '800'], ['the default per person', '150'], ['the limit of Ana Lima', '90']] as const) {
      await click(page, `Change ${what}`)
      await page.getByLabel('Amount in US dollars').fill(amount)
      await click(page, 'Save')
      await confirm(page, 'Set')
    }
    await click(page, /^Set a budget for /)
    await page.getByRole('textbox', { name: /^Budget of .* in US dollars$/ }).fill('250')
    await click(page, 'Save')
    await confirm(page, 'Set')
    await see(page, /\$250\.00/)
    await click(page, 'Change the default per person')
    await click(page, 'Remove the default per person')
    await confirm(page, 'Remove')
    // A product's budget, set and taken away again.
    await click(page, 'Set a budget for Wiki')
    await page.getByRole('textbox', { name: 'Budget of Wiki in US dollars' }).fill('60')
    await click(page, 'Save')
    await confirm(page, 'Set')
    await see(page, /of \$60\.00 this month/)
    await click(page, 'Change the budget of Wiki')
    await click(page, 'Remove budget')
    await confirm(page, 'Remove')
    await page.getByRole('button', { name: 'Set a budget for Wiki' }).waitFor()
    // Calls name their people, and open in full; both lists save as CSV.
    await page.getByRole('tab', { name: 'Calls' }).click()
    await see(page, 'Ana Lima')
    await click(page, /^Details of the call/)
    await see(page, 'Own key')
    await click(page.getByRole('dialog'), 'Close')
    await click(page, 'Export')
    await page.getByRole('menuitem', { name: 'JSON Lines' }).click()
    await see(page, 'Saved.')
    // What was spent is by model, team or person, and against the days before. A model opens its calls.
    await page.getByRole('tab', { name: 'Usage' }).click()
    await choose(page, 'Group by', 'By person')
    await see(page, 'Kim Park')
    await see(page, 'Tokens in / out')
    await see(page, /^\+25% against \w/)
    await see(page, 'Biggest changes')
    await choose(page, 'Group by', 'By model')
    await click(page, 'Calls of claude-opus-5-6')
    await choose(page, 'Model', 'Any model')
    await choose(page, 'Person', 'Kim Park')
    await see(page, 'Kim Park')
    // The owner lets an admin change limits, and the list narrows to the people with their own.
    await page.getByRole('tab', { name: 'Budgets' }).click()
    await page.getByRole('switch', { name: 'Ana Lima can change limits' }).click()
    await page.locator('[role=switch][aria-checked=true]').waitFor()
    await click(page, /^Own limit 1/)
  }),
  keys: write('api-keys', async (page) => {
    await page.getByLabel('Key name').fill('Laptop script')
    await click(page, 'Create key')
    await see(page, /is ready/)
    await click(page, 'Revoke')
    await confirm(page, 'Revoke key')
    await click(page, 'Sign out “laptop”')
    await confirm(page, 'Sign out')
  }),
  notifications: write('notifications', async (page) => {
    const box = page.getByRole('checkbox', { name: 'Usage and billing: Push' })
    await box.click()
    await see(page, 'Saved')
    await box.click()
    await see(page, 'Saved')
    await page.getByRole('switch', { name: /usage report/i }).click()
    await see(page, 'Saved')
  }),
  agents: write('agents', async (page) => {
    await click(page, 'Claude Code')
    await page.getByText('Nexus', { exact: true }).click()
    await page.getByRole('radio', { name: /^Nexus/, checked: true }).waitFor()
    // Its row says so, and has the keyboard again.
    await page.getByRole('main').getByRole('button', { name: 'Agents and plans' }).click()
    await page.locator('[data-anchor=claude]').getByText('Nexus', { exact: true }).waitFor()
    await page.locator('[data-anchor=claude] button:focus').waitFor()
  }),
  cloud: { refused: '404', ...write('keep-awake', async (page) => {
    await choose(page, 'Sleep after', '2 hours')
    await see(page, 'Saved')
  }) },
  'local-history': write('local-sessions', async (page) => {
    const toggle = page.getByRole('switch', { name: 'Show Claude Code and Codex conversations' })
    const conversation = page.getByText('Why is the build slow?')
    await conversation.waitFor()
    await toggle.click()
    await conversation.waitFor({ state: 'detached' })
    assert.equal(await toggle.isChecked(), false)
    await toggle.press('Space')
    await conversation.waitFor()
    assert.equal(await toggle.isChecked(), true)
  }),
  'older-history': {
    world: 'engine-old',
    path: '/settings?section=privacy',
    run: async (page) => {
      await see(page, 'Show Claude Code')
      await see(page, 'Update Nexus on this computer')
    },
  },
  'older-servers': {
    world: 'engine-old',
    path: '/settings?section=mcp',
    run: async (page) => {
      await see(page, 'Update Nexus on this computer')
      await see(page, 'sentry')
    },
  },
  privacy: write('privacy', async (page) => {
    await page.getByRole('switch', { name: "Show when I'm online" }).click()
    await see(page, 'Saved')
  }),
  instructions: write('instructions', async (page) => {
    await page.getByRole('textbox', { name: 'Your instructions' }).fill('- Ship it.')
    await click(page, 'Save')
    await see(page, 'Saved')
    await page.getByRole('textbox', { name: 'Your instructions' }).fill('- Ship it. Twice.')
    await click(page, 'Save')
    await page.locator('button:disabled', { hasText: /^Save$/ }).waitFor()
  }),
  design: write('design-systems', async (page) => {
    await click(page, /default/i)
    await page.getByRole('dialog').waitFor({ timeout: 2000 }).then(() => confirm(page, /default|Save|Change/i), () => {})
  }),
  'artifacts-markdown': {
    path: '/library?tab=org',
    run: async (page: Page) => {
      await click(page, 'Actions for Why sign-up is slow')
      await page.getByRole('menuitem', { name: 'Download Markdown…' }).click()
      await see(page, 'Saved the Markdown.')
    },
  },
  artifacts: {
    path: '/library?tab=yours',
    run: async (page: Page) => {
      await page.getByRole('button', { name: /^Spend dashboard/ }).click()
      await click(page, 'Share')
      const sheet = page.getByRole('dialog')
      const add = async (who: string) => {
        await sheet.getByRole('textbox', { name: 'Add people, teams or emails' }).fill(who)
        await sheet.getByRole('textbox', { name: 'Add people, teams or emails' }).press('Enter')
      }
      const again = async () => {
        await page.keyboard.press('Escape')
        await sheet.waitFor({ state: 'hidden' })
        await click(page, 'Share')
      }
      // This organization has public links off: the choice says why and cannot be picked.
      await click(sheet, /^General access/)
      await page.getByRole('menuitemcheckbox', { name: /Anyone with the link/ }).filter({ hasText: 'Your organization has turned off public links for pages.' }).waitFor()
      // Its old public link could not be made again: it ends first.
      await page.getByRole('menuitemcheckbox', { name: 'Only people with access' }).click()
      await sheet.getByRole('button', { name: 'General access: Only people with access' }).waitFor()
      // A team that may edit, and the sheet shows the same when it is opened again.
      await add('Platform')
      await click(sheet, 'Viewer: what Platform can do')
      await page.getByRole('menuitemcheckbox', { name: /Editor/ }).click()
      await sheet.getByRole('button', { name: 'Editor: what Platform can do' }).waitFor()
      await again()
      await sheet.getByRole('button', { name: 'Editor: what Platform can do' }).waitFor()
      // Someone outside only reads, at the version that shows when it is held there.
      await add('jo@partner.test')
      await see(page, /^External/)
      await sheet.getByRole('switch', { name: 'Always show the latest version' }).click()
      await see(page, 'Viewers see version 4. Editors always see the latest.')
      await again()
      await see(page, 'Viewers see version 4. Editors always see the latest.')
      await add('nobody')
      await see(page, /No one at Acme is named “nobody”/)
      await click(sheet, 'Editor: what Platform can do')
      await page.getByRole('menuitem', { name: 'Remove access' }).click()
      await sheet.getByRole('button', { name: 'Editor: what Platform can do' }).waitFor({ state: 'hidden' })
      await page.keyboard.press('Escape')
      await sheet.waitFor({ state: 'hidden' })
      await click(page, /open comments?$/)
      await page.getByLabel('Comment on this page').fill('Ship it')
      await page.getByLabel('Comment on this page').press('Enter')
      await see(page, 'Ship it')
      const thread = page.getByRole('article').filter({ hasText: 'split this by team' })
      await click(thread, 'Reply')
      await thread.getByRole('textbox', { name: 'Reply' }).fill('Yes')
      await thread.getByRole('textbox', { name: 'Reply' }).press('Enter')
      await see(page, 'Yes')
      await click(thread, 'Resolve')
      await thread.waitFor({ state: 'hidden' })
      await click(page, 'Show resolved')
      await click(thread, 'Delete')
      await confirm(page, 'Delete thread')
      await thread.waitFor({ state: 'hidden' })
    },
  },
} satisfies Shots
