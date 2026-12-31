import type { RestApi } from '@shared/rest/api'
import { call } from '@/services/platform'

type Want = RestApi['library.frame']['params']

/** The address of an artifact's frame. The window may load it, and only it: nothing else from the web (main/artifactNet.ts). */
export async function frameAddress(want: Want) {
  const answer = await call('library.frame', want)
  await call('app.desktop.allowFrame', { url: answer.url })
  return answer
}
