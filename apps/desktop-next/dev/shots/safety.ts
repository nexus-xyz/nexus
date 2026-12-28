import { strict as assert } from 'node:assert'
import { instead } from './often'
import type { Shots } from './shots'

export default {
  notice: { world: 'notices', run: (page) => page.getByRole('region', { name: 'Cloud sessions are slow today' }).waitFor() },
  revoked: { world: 'revoked', refused: '426', size: [900, 640], run: (page) => page.getByRole('region', { name: 'This version of Nexus is no longer supported' }).waitFor() },
  offline: {
    refused: 'ERR_INTERNET_DISCONNECTED',
    run: async (page) => {
      await page.getByRole('button', { name: /website/ }).first().waitFor()
      // In the browser the rest of the app's files come over the network once it is idle. The desktop app has them all.
      await page.waitForLoadState('networkidle')
      await page.context().setOffline(true)
      await page.getByText("You're offline.").waitFor()
    },
  },
  // A Gateway that offers no live cloud sessions: they are listed, read, and closed.
  'cloud-reads': {
    world: 'cloud-reads',
    search: '&reads=server',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByText('It is now four steps.').waitFor()
      await page.getByText('Cloud sessions are read-only here for now.').waitFor()
      assert.equal(await page.locator('main textarea:not([inert] *)').count(), 0)
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menuitem', { name: 'Select' }).waitFor()
      assert.equal(await page.getByRole('menuitem', { name: /Rename|Archive|Delete|Fork/ }).count(), 0)
      assert.equal(await page.getByText('send a message to wake it').count(), 0)
    },
  },
  // Gateway deletes it with everything: asked once more for work that only its machine has, and then it is gone.
  'cloud-reads-delete': {
    world: 'cloud-reads-delete',
    refused: '409',
    search: '&reads=server',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByText('It is now four steps.').waitFor()
      await page.getByRole('button', { name: 'Session options' }).click()
      assert.equal(await page.getByRole('menuitem', { name: /Rename|Archive|Fork/ }).count(), 0)
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByText('Its history, its machine and everything on it are deleted too.').waitFor()
      await page.getByRole('button', { name: 'Delete', exact: true }).click()
      await page.getByText("It may have work that isn't on GitHub.").waitFor()
    },
  },
  'cloud-reads-deleted': {
    world: 'cloud-reads-delete',
    refused: '409',
    search: '&reads=server',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByText('It is now four steps.').waitFor()
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByRole('button', { name: 'Delete', exact: true }).click()
      await page.getByRole('button', { name: 'Delete anyway' }).click()
      await page.getByRole('dialog').waitFor({ state: 'detached' })
      await page.locator('main textarea[data-composer]').waitFor()
      await page.getByRole('button', { name: /Rewrite the quick start/ }).first().waitFor({ state: 'detached' })
    },
  },
  // Several at once: the one with work that is only on its machine stays, and is named.
  'cloud-reads-stayed': {
    world: 'cloud-reads-delete',
    search: '&reads=server',
    refused: '409',
    run: async (page) => {
      for (const name of [/Rewrite the quick start/, /Rename the guides/]) await page.getByRole('button', { name }).first().click({ modifiers: ['ControlOrMeta'] })
      await page.getByRole('button', { name: 'More actions' }).click()
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByText('Their history is deleted.').waitFor()
      await page.getByRole('button', { name: 'Delete', exact: true }).click()
      await page.getByText("“Rewrite the quick start” wasn't deleted").waitFor()
      await page.getByRole('button', { name: /Rename the guides/ }).waitFor({ state: 'detached' })
    },
  },
  'cloud-reads-chat': { world: 'cloud-reads', search: '&reads=server', path: '/session/chs_zones', run: (page) => page.getByText('keeps the wall clock').waitFor() },
  'cloud-reads-gone': { world: 'cloud-reads', search: '&reads=server', path: '/session/cs_old', run: (page) => page.getByText('The messages of this session were deleted with its machine.').waitFor() },
  'cloud-reads-start': {
    world: 'cloud-reads',
    search: '&reads=server',
    path: '/?project=pr_docs',
    run: (page) => page.getByText("You can't start cloud sessions here yet.").waitFor(),
  },
  // Sessions of the installed app, in worktrees that are not this app's to remove (src/host/carry).
  'carried-reads': {
    world: 'worktrees',
    path: '/session/cs_folder_there',
    run: async (page) => {
      await page.getByText("You can only read this session here. Its folder isn't available to this app.").waitFor()
      assert.equal(await page.locator('main textarea:not([inert] *)').count(), 0)
    },
  },
  'carried-delete': {
    world: 'worktrees',
    path: '/session/cs_borrowed',
    run: async (page) => {
      await page.locator('main textarea:not([inert] *)').waitFor()
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menuitem', { name: 'Delete…' }).waitFor()
      assert.equal(await page.getByRole('menuitem', { name: 'Remove worktree…' }).count(), 0)
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByText('The folder stays, as the other Nexus app uses it.').waitFor()
    },
  },
  // That app removed the folder: said before the person types, and what is still in the box goes to a new session.
  'carried-gone': {
    world: 'worktrees',
    path: '/session/cs_folder_gone',
    run: async (page) => {
      await page.getByText("This session's folder is gone. You can still read the conversation.").waitFor()
      await page.getByRole('log').getByText('Done.').waitFor()
      assert.equal(await page.locator('main textarea:not([inert] *)').count(), 0)
      assert.equal(await page.getByText('Trust this folder?').count(), 0)
      await page.locator('main').getByRole('button', { name: 'New session' }).waitFor()
    },
  },
  // It went while the session was open, so only the engine's answer says it.
  'carried-refused': {
    world: 'worktrees',
    path: '/session/cs_borrowed',
    run: async (page) => {
      const why = "Another app made this session's folder, and /home/ada/nexus-worktrees/website/corners is not there any more, so it can't run any more."
      await instead(page, 'sendSessionMessage', why)
      const box = page.locator('main textarea:not([inert] *)')
      await box.fill('Now the header')
      await box.press('Enter')
      const alert = page.getByRole('log').getByRole('alert')
      await alert.getByText(`Not sent. ${why}`).waitFor()
      await page.screenshot({ path: 'out/shots/safety/carried-refused-first.png' })
      await alert.getByRole('button', { name: 'Edit' }).click()
      assert.equal(await box.inputValue(), 'Now the header')
    },
  },
  unreachable: {
    refused: 'WebSocket',
    run: async (page) => {
      await page.routeWebSocket(/\/v1\/core$/, (socket) => void socket.close())
      await page.reload()
      await page.getByText("Can't reach Nexus.").waitFor({ timeout: 30_000 })
    },
  },
} satisfies Shots
