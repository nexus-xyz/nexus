import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const paths = {
  profile: '**/v1/profile',
  installed: '**/v1/profile/installs',
  review: '**/v1/robustness/review/status?*',
}

function failure(section: keyof typeof paths, retry = false) {
  return {
    path: section === 'review' ? '/settings?section=repositories' : '/settings?section=appearance',
    refused: '503',
    run: async (page: Page) => {
      let down = true
      await page.route(paths[section], (route) => {
        if (down) return route.fulfill({ status: 503, json: { error: { message: 'The server is busy. Try again later.' } } })
        if (section !== 'review') return route.continue()
        const repo = new URL(route.request().url()).searchParams.get('repo')
        return route.fulfill({ json: { contract: 1, repository: { repo, connected: true } } })
      })
      if (section === 'review') await page.getByRole('button', { name: 'Review settings' }).first().click()
      else await page.evaluate((section) => (location.hash = '#/settings?section=' + section), section)
      const again = page.getByRole('alert').getByRole('button', { name: 'Try again' })
      await again.waitFor()
      if (!retry) return
      down = false
      await again.click()
      if (section === 'installed') await page.getByText('Nothing installed yet').waitFor()
      else await page.getByRole('switch', { name: section === 'profile' ? 'Public profile' : 'Automatic reviews' }).waitFor()
    },
  }
}

export default {
  profile: failure('profile'),
  installed: failure('installed'),
  review: failure('review'),
  'profile-recovered': failure('profile', true),
  'installed-recovered': failure('installed', true),
  'review-recovered': failure('review', true),
} satisfies Shots
