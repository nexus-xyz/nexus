import { running, session, text, tool, turn } from '../data'
import { bookOf, pdfOf } from '../pdf'
import { WORKBOOK } from '../workbook'
import { start, type World } from '../world'

// The side pane's tools: a repository with every kind of change, shells, and shared commands.

const lines = (n: number, make: (i: number) => string) => Array.from({ length: n }, (_, i) => make(i)).join('\n') + '\n'

const LOGIN_WAS = `import { session } from './session'
import { verify } from './verify'

export async function login(request: Request) {
  const url = new URL(request.url)
  const user = await verify(request)
  const next = url.searchParams.get('next')
  await session.create(user)
  return Response.redirect(next ?? '/')
}
`
const LOGIN = `import { session } from './session'
import { verify } from './verify'
import { safeNext } from './next'

export async function login(request: Request) {
  const url = new URL(request.url)
  const next = safeNext(url.searchParams.get('next'))
  const user = await verify(request)
  await session.create(user, { next })
  return Response.redirect(new URL(next, url))
}
`

/** Long enough that a card of it scrolls: line 12 is the one an answer names. */
const LONG_LOGIN = `import { session } from './session'
import { verify } from './verify'
import { safeNext } from './next'

const HOME = '/'

export async function login(request: Request) {
  const url = new URL(request.url)
  const user = await verify(request)
  if (!user) return refuse(url)
  // Only a path of this site.
  const next = safeNext(url.searchParams.get('next') ?? HOME)
  await session.create(user, { next })
  return Response.redirect(new URL(next, url))
}

function refuse(url: URL) {
  const back = new URL('/login', url)
  back.searchParams.set('error', 'refused')
  return Response.redirect(back)
}

export async function logout(request: Request) {
  await session.end(request)
  return Response.redirect(new URL(HOME, request.url))
}
`

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAGAAAABgCAIAAABt+uBvAAABKElEQVR42u3cuw3DMBBEwS3H1blsJwaUOXcHsj4kZR0HuAomlLgv7+XjVi4IAAECBAgQIECAxt7j+dp79YEOoFyOlXu5jJfKfWnGMOXuNL2ZUoOmH1OK6TQ3Sj2dtkapR9OWKYV1mhilts55o5TXOWmUGXTOGGUSncNGmUfnmBGg1kC31jlglNl09hplQp1dRoAaARXT2W4EqAVQSZ2NRoBOAxXW2WIECFBXoPI6P40AAQJ0GdAkOutGgAABAgQIECBAgAABAgQIECBAgAD5oggIEKA/AfJnFRCg3kDeBwHyRtEjzuuBvJMGZKvRe6th7WMvBmgMkM2q1bPdvPJCEx3tDvUX/aB+NApUGmYqeF1pdBSVOLVc1YCvQdGTBgQIECBAgAC55fMFpv8hrIQS6+oAAAAASUVORK5CYII='

/** Two seconds: a box that goes over a page. */
const FILM = 'GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQJChYECGFOAZwEAAAAAAAQbEU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHWTbuMU6uEElTDZ1OsggEdTbuMU6uEHFO7a1OsggQF7AEAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmsCrXsYMPQkBNgIxMYXZmNjEuMS4xMDBXQYxMYXZmNjEuMS4xMDBEiYhAn0AAAAAAABZUrmvCrgEAAAAAAAA514EBc8WIVmyZnw2DJpecgQAitZyDdW5kiIEAhoVWX1ZQOYOBASPjg4QF9eEA4IqwggFAuoHImoECElTDZ/5zc59jwIBnyJlFo4dFTkNPREVSRIeMTGF2ZjYxLjEuMTAwc3PZY8CLY8WIVmyZnw2DJpdnyKRFo4dFTkNPREVSRIeXTGF2YzYxLjMuMTAwIGxpYnZweC12cDlnyKFFo4hEVVJBVElPTkSHkzAwOjAwOjAyLjAwMDAwMDAwMAAfQ7Z1Ql/ngQCj04EAAICCSYNCABPwDHYIOCQcGIQAAHBzLGACnmAAee3ap//qV/l6lHL3/wAFmNd4lKqbIW13kCQoW38fuuE1MmgfWupilNnRGavmW93q/CYEtsAAo5iBAGQAhgBAkpwQUIAABCasAABY6uI0FACjl4EAyACGAECSnBBYAAADIAAAWOriNBQAo5eBASwAhgBAkpwQUEAAAyAAAFjq4jQUAKOXgQGQAIYAQJKcEE5gAAMgAABY6uI0FACjl4EB9ACGAECSnBBNoAADIAAAWOriNBQAo5eBAlgAhgBAkpwQTOAAAyAAAFjq4jQUAKOXgQK8AIYAQJKcEExAAAMgAABY6uI0FACjl4EDIACGAECSnBBLQAADIAAAWOriNBQAo5eBA4QAhgBAkpwQSiAAAyAAAFjq4jQUAKOXgQPoAIYAwJKcEEWAAAMgAABY6uI0FACjl4EETACGAECSnBBJAAADIAAAWOriNBQAo5eBBLAAhgBAkpwQR8AAAyAAAFjq4jQUAKOXgQUUAIYAQJKcEEcgAAMgAABY6uI0FACjl4EFeACGAECSnBBGgAADIAAAWOriNBQAo5eBBdwAhgBAkpwQRgAAAyAAAFjq4jQUAKOXgQZAAIYAQJKcEEWAAAMgAABY6uI0FACjl4EGpACGAECSnBBFAAADIAAAWOriNBQAo5eBBwgAhgBAkpwQRKAAAyAAAFjq4jQUAKPCgQdsAIYAQJKcEEQgAANwAABhEpq8Y7pdBXVOtMFDRDRHzY4HbRDkzcTU5sd0ugrqnWmChohoj5scmDoxUFSYms6AHFO7a5G7j7OBALeK94EB8YIBoPCBAw=='

export default {
  remotes: {
    cs_bench: {
      upstream: { ahead: 2, behind: 0 },
      base: 'main',
      pulls: [
        {
          number: 12,
          title: 'Keep where the person came from',
          state: 'open',
          rules: { methods: ['squash', 'merge'], required: ['test'] },
          threads: [
            { id: 'PRRT_next', path: 'src/auth.ts', line: 14, comments: [{ author: 'sam', body: 'A `//host` path leaves the site.', at: '2026-12-01T10:00:00Z' }] },
            { id: 'PRRT_name', path: 'src/auth.ts', line: 3, resolved: true, outdated: true, comments: [{ author: 'maya', body: 'Name this `next`.', at: '2026-11-30T09:00:00Z' }] },
          ],
          body: 'The redirect after sign-in goes back to the page you were on.\n\n- Only paths of this site.',
          view: {
            headRefName: 'keep-next',
            statusCheckRollup: [
              { name: 'test', status: 'COMPLETED', conclusion: 'SUCCESS', detailsUrl: 'https://github.com/acme/website/actions/1' },
              { name: 'lint', status: 'COMPLETED', conclusion: 'FAILURE', detailsUrl: 'https://github.com/acme/website/actions/2' },
              { name: 'deploy preview', status: 'IN_PROGRESS' },
            ],
            reviews: [{ author: { login: 'sam' }, authorAssociation: 'MEMBER', state: 'CHANGES_REQUESTED', body: 'Refuse `//host` paths too.', submittedAt: '2026-12-01T10:00:00Z' }],
            comments: [{ author: { login: 'maya' }, body: 'Tried it, works for me.', createdAt: '2026-12-01T11:00:00Z' }],
          },
        },
      ],
    },
    cs_busy: {
      upstream: { ahead: 0, behind: 3 },
      base: 'main',
      pulls: [
        {
          number: 15,
          title: 'Retry the upload',
          state: 'open',
          rules: { methods: ['squash', 'rebase'], auto: true, required: ['test'] },
          view: { mergeStateStatus: 'BLOCKED', statusCheckRollup: [{ name: 'test', status: 'IN_PROGRESS' }] },
        },
      ],
    },
    cs_nopr: { upstream: { ahead: 1, behind: 0 }, base: 'release', pulls: [] },
  },
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }], start: start([]) },
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [
      session(
        'cs_bench',
        'Fix the login redirect',
        { project: 'pr_app', minutes: 6 },
        turn(
          'People land on the home page after they sign in. Fix it.',
          tool('Edit', { file_path: 'src/auth/login.ts', old_string: 'a', new_string: 'b' }, 'The file was updated.'),
          tool('Bash', { command: 'npm test -- auth' }, '48 passed'),
          text('Done. The redirect keeps where you came from, and the tests pass.'),
        ),
        {
          workspace: {
            files: {
              'src/auth/login.ts': { text: LOGIN, was: LOGIN_WAS },
              'src/auth/next.ts': { text: "/** Only paths of this site. */\nexport function safeNext(next: string | null): string {\n  return next?.startsWith('/') && !next.startsWith('//') ? next : '/'\n}\n", git: 'untracked' },
              'src/auth/old-redirect.ts': { was: 'export const redirect = (to: string) => Response.redirect(to)\n' },
              'src/routes/index.ts': { text: lines(60, (i) => (i === 40 ? "  route('/login', login, { public: true }) // keeps the query" : `  route('/page-${i}', page${i})`)), was: lines(60, (i) => (i === 40 ? "  route('/login', login)" : `  route('/page-${i}', page${i})`)) },
              'README.md': { text: '# Website\n\nRun `npm run dev`, then open [the notes](docs/notes.md).\n\n| Part | Where |\n| --- | --- |\n| Sign in | `src/auth` |\n' },
              'docs/notes.md': { text: '# Notes\n\n- The redirect must stay on the site.\n- Tests live beside the code.\n' },
              'docs/page.html': { text: '<!doctype html><style>body{font:16px sans-serif;padding:24px;background:#fff;color:#222}h1{color:#06c}</style><h1>Release notes</h1><p>Sign-in returns you where you were.</p>\n' },
              'docs/handbook.pdf': { base64: pdfOf(240, { 87: 'Feed the sourdough.', 203: 'Sourdough again.' }) },
              'docs/small-steps.pdf': { base64: bookOf(Number(process.env.FAKE_BOOK_PAGES ?? 64)) },
              'docs/marked.pdf': { base64: bookOf(24, true) },
              'docs/guide.pdf': { base64: 'JVBERi0xLjQKMSAwIG9iago8PCAvVHlwZSAvQ2F0YWxvZyAvUGFnZXMgMiAwIFIgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL1R5cGUgL1BhZ2VzIC9LaWRzIFszIDAgUiA0IDAgUl0gL0NvdW50IDIgPj4KZW5kb2JqCjMgMCBvYmoKPDwgL1R5cGUgL1BhZ2UgL1BhcmVudCAyIDAgUiAvTWVkaWFCb3ggWzAgMCAzMDAgMjAwXSAvQ29udGVudHMgNSAwIFIgL1Jlc291cmNlcyA8PCAvRm9udCA8PCAvRjEgNyAwIFIgPj4gPj4gPj4KZW5kb2JqCjQgMCBvYmoKPDwgL1R5cGUgL1BhZ2UgL1BhcmVudCAyIDAgUiAvTWVkaWFCb3ggWzAgMCAzMDAgMjAwXSAvQ29udGVudHMgNiAwIFIgL1Jlc291cmNlcyA8PCAvRm9udCA8PCAvRjEgNyAwIFIgPj4gPj4gPj4KZW5kb2JqCjUgMCBvYmoKPDwgL0xlbmd0aCA1NCA+PgpzdHJlYW0KQlQgL0YxIDE4IFRmIDMwIDEyMCBUZCAoU2lnbi1pbiBndWlkZSwgcGFnZSBvbmUpIFRqIEVUCmVuZHN0cmVhbQplbmRvYmoKNiAwIG9iago8PCAvTGVuZ3RoIDU0ID4+CnN0cmVhbQpCVCAvRjEgMTggVGYgMzAgMTIwIFRkIChTaWduLWluIGd1aWRlLCBwYWdlIHR3bykgVGogRVQKZW5kc3RyZWFtCmVuZG9iago3IDAgb2JqCjw8IC9UeXBlIC9Gb250IC9TdWJ0eXBlIC9UeXBlMSAvQmFzZUZvbnQgL0hlbHZldGljYSA+PgplbmRvYmoKeHJlZgowIDgKMDAwMDAwMDAwMCA2NTUzNSBmIAowMDAwMDAwMDA5IDAwMDAwIG4gCjAwMDAwMDAwNTggMDAwMDAgbiAKMDAwMDAwMDEyMSAwMDAwMCBuIAowMDAwMDAwMjQ3IDAwMDAwIG4gCjAwMDAwMDAzNzMgMDAwMDAgbiAKMDAwMDAwMDQ3NyAwMDAwMCBuIAowMDAwMDAwNTgxIDAwMDAwIG4gCnRyYWlsZXIKPDwgL1NpemUgOCAvUm9vdCAxIDAgUiA+PgpzdGFydHhyZWYKNjUxCiUlRU9GCg==' },
              'public/logo.png': { base64: PNG },
              'public/demo.webm': { base64: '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' },
              'docs/costs.csv': { text: 'Team,People,Per month,Looked at\nProduct,9,"$48,200",2026-11-02\nDesign,4,"$21,500",2026-11-03\nSupport,6,"$19,800",2026-11-03\nTotal,=SUM(B2:B4),=SUM(C2:C4),\n' },
              'docs/budget.xlsx': { base64: WORKBOOK },
              'server.toml': { text: '# The dev server.\n[server]\nport = 3000\nhost = "localhost"\n' },
              'package.json': { text: '{\n  "name": "website",\n  "scripts": { "dev": "vite", "test": "vitest run" }\n}\n' },
              '.env.local': { text: 'API=http://localhost:3000\n', git: 'ignored' },
            },
          },
          terminals: [
            { id: 'tm_sh', kind: 'shell', output: '\u001b[32m~/code/website\u001b[0m $ git status --short\r\n M src/auth/login.ts\r\n?? src/auth/next.ts\r\n\u001b[32m~/code/website\u001b[0m $ ' },
            { id: 'tm_dev', kind: 'command', command: 'npm run dev', agentInputs: ['r', 'q\n'], output: '\r\n  VITE ready in 312 ms\r\n\r\n  Local: http://localhost:5173/\r\n' },
            { id: 'tm_test', kind: 'command', command: 'npm test -- auth', state: 'completed', output: ' \u001b[32m✓\u001b[0m auth/login.test.ts (48)\r\n\r\n Tests  48 passed (48)\r\n' },
            { id: 'tm_ask', kind: 'command', command: 'npm publish --access public', state: 'awaitingUser' },
          ],
        },
      ),
      session('cs_asks', 'Ship the release', { project: 'pr_app', minutes: 30 }, turn('Ship it', text('Three commands wait for you.')), {
        terminals: [
          { id: 'tm_tag', kind: 'command', command: 'git tag v2.1.0', state: 'awaitingUser' },
          { id: 'tm_push', kind: 'command', command: 'git push origin v2.1.0', state: 'awaitingUser' },
          { id: 'tm_clean', kind: 'command', command: 'set -e\nrm -rf dist\nnpm run build', state: 'awaitingUser' },
        ],
      }),
      session('cs_nopr', 'Tidy the routes', { project: 'pr_app', minutes: 45 }, turn('Tidy them', text('Done.')), { workspace: { files: { 'src/routes.ts': { text: 'export const routes = []\n', git: 'untracked' } } } }),
      session(
        'cs_book',
        'Read Small Steps',
        { project: 'pr_app', minutes: 100 },
        turn(
          '> work is large at the start of the training and small at its end.\n\nFrom Ada Example and Sam Sample, Small Steps, p. 2 (file 4).\nPDF: docs/small-steps.pdf\n\nCite the book as [p.N: "exact words"] with N the printed page; mark your own claims as yours.\n\nWhy does it get smaller?',
          text(
            'The steps get smaller because the loss does [p.2: "large at the start of the training and small at its end"]. The book gives the length of a step its own part [p.3: "work is large at the start of the training and small at its end"].\n\nIn practice a schedule does this for you.\n\nIt also claims that depth helps [p.4: "every deep network needs exactly seven hidden layers"].',
          ),
        ),
        { workspace: { files: { 'docs/small-steps.pdf': { base64: bookOf(64) } } } },
      ),
      session('cs_names', 'Where is the redirect?', { project: 'pr_app', minutes: 95 }, turn('Where is the redirect decided?', text('In `login.ts:12`, which asks `src/auth/next.ts` for a safe path. The sign on the page is `public/logo.png`, and [the demo](public/demo.webm) shows it. `src/auth/gone.ts` is no longer used, and `src/auth/login.ts:90` moved.')), {
        workspace: { files: { 'src/auth/login.ts': { text: LONG_LOGIN }, 'src/auth/next.ts': { text: 'export const safeNext = (next: string) => next\n' }, 'public/logo.png': { base64: PNG }, 'public/demo.webm': { base64: '' } } },
      }),
      // An agent that filmed what it did: two videos, one of them gone, and a picture.
      session('cs_filmed', 'Film the sign-in', { project: 'pr_app', minutes: 92 }, [
        ...turn('Film the sign-in', text('Here is [the first try](.nexus/artifacts/first-try.webm) and ![the page](.nexus/artifacts/sign-in.png).')),
        ...turn('Slower, please', text('Done: [the sign-in](.nexus/artifacts/sign-in.webm).')),
      ], { workspace: { files: { '.nexus/artifacts/sign-in.webm': { base64: FILM }, '.nexus/artifacts/sign-in.png': { base64: PNG } } } }),
      session('cs_clean', 'Read the logs', { project: 'pr_app', minutes: 90 }, turn('What do the logs say?', text('Nothing unusual.')), { workspace: { files: { 'README.md': { text: '# Website\n' } } } }),
      session('cs_nogit', 'Sketch a page', { project: 'pr_app', minutes: 200 }, turn('Sketch it', text('Here.')), { workspace: { repository: false, files: { 'index.html': { text: '<h1>Hi</h1>\n' } } } }),
      session('cs_busy', 'Add a dark theme', { project: 'pr_app', minutes: 1 }, running('Add a dark theme', tool('Bash', { command: 'npm run build' })), { workspace: { files: { 'src/theme.css': { text: ':root { color-scheme: light dark }\n', git: 'untracked' } } } }),
    ],
  },
} satisfies World

