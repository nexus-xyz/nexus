import type { Api } from '@shared/contract'

// The dev page's folder of a project that has no session yet.

const FILES: Record<string, string> = {
  'src/auth/login.ts': "import { session } from './session'\n\nexport async function login(request: Request) {\n  const user = await verify(request)\n  await session.create(user)\n  return Response.redirect('/')\n}\n",
  'src/auth/session.ts': 'export const session = new Sessions()\n',
  'src/index.ts': "export * from './auth/login'\n",
  'README.md': '# Website\n\nThe site and its sign-in.\n',
  'package.json': '{\n  "name": "website"\n}\n',
}
const base64 = (text: string) => btoa(String.fromCharCode(...new TextEncoder().encode(text)))

export const files = () => ({ files: Object.keys(FILES), more: false })
export function read(path: string): Api['project.read']['result'] {
  const text = FILES[path]
  if (text === undefined) throw new Error("This file isn't there any more.")
  return { content: base64(text), size: text.length, version: path, next: null }
}
