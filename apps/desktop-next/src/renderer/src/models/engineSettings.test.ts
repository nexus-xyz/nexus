import { expect, it } from 'vitest'
import { foldersOf, withFolders } from './engineSettings'

const usual = { worktrees: '/home/sam/nexus-electron/worktrees', reviews: '/home/sam/nexus-electron/reviews' }
const nobodyChose = { folder: { path: '/home/sam/nexus-worktrees', chosen: false }, reviews: { path: '/home/sam/nexus-reviews', chosen: false } }

it("shows this app's folders where the person chose none, not the engine's usual ones", () => {
  expect(foldersOf(nobodyChose, usual)).toEqual({ folder: { path: usual.worktrees, chosen: false }, reviews: { path: usual.reviews, chosen: false } })
  expect(foldersOf({ ...nobodyChose, folder: { path: '/work', chosen: true }, reviews: { path: usual.reviews, chosen: true } }, usual)).toEqual({ folder: { path: '/work', chosen: true }, reviews: { path: usual.reviews, chosen: false } })
})

it('keeps the folders with any other change of the worktrees', () => {
  expect(withFolders({ worktrees: { branchPrefix: 'sam/' } }, nobodyChose, usual)).toEqual({ worktrees: { branchPrefix: 'sam/', folder: usual.worktrees, reviews: usual.reviews } })
  const chose = { ...nobodyChose, folder: { path: '/work', chosen: true } }
  expect(withFolders({ worktrees: { reviews: '/pulls' } }, chose, usual).worktrees).toEqual({ folder: '/work', reviews: '/pulls' })
  expect(withFolders({ worktrees: { folder: usual.worktrees } }, chose, usual).worktrees).toEqual({ folder: usual.worktrees, reviews: usual.reviews })
})

it('sends nothing about worktrees with other changes', () => {
  expect(withFolders({ localHistory: true }, nobodyChose, usual)).toEqual({ localHistory: true })
})
