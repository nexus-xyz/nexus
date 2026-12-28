import { part, Refused, type Routes } from '../routes'

export default {
  // A message with "fail" in it does not arrive.
  'POST /v1/diagnostics/feedback': ({ world, body }) => {
    const sent = body as { message: string }
    if (sent.message.includes('fail')) throw new Refused(500, 'internal', 'Something broke.')
    part<unknown[]>(world, 'feedback', () => []).push(sent)
    return {}
  },
  'POST /v1/diagnostics/reports': ({ world, body }) => {
    part<unknown[]>(world, 'reports', () => []).push(...(body as { reports: unknown[] }).reports)
    return { accepted: 1 }
  },
  // Gateway's own patterns: one value that does not fit refuses all.
  'POST /v1/diagnostics/errors': ({ world, body }) => {
    const { errors } = body as { errors: Record<string, string>[] }
    const fits = ({ app, appVersion, os, osVersion = '1', kind, component, code }: Record<string, string>) =>
      app === 'web' && /^[0-9A-Za-z.+-]{1,32}$/.test(appVersion!) && /^(macos|windows|linux|ios|android|other)$/.test(os!) && /^[0-9A-Za-z._-]{1,32}$/.test(osVersion) && /^(crash|render|network|sign_in|update|agent|storage|other)$/.test(kind!) && [component!, code!].every((one) => /^[a-z0-9_.-]{1,64}$/.test(one))
    if (!errors.length || errors.length > 20 || !errors.every(fits)) throw new Refused(400, 'invalid_client_error', 'One of the errors does not fit.')
    part<unknown[]>(world, 'reports', () => []).push(...errors)
    return { recorded: errors.length }
  },
  // Gateway's own lists.
  'POST /v1/diagnostics/heartbeat': ({ world, body }) => {
    const { surface, app, appVersion, os, osVersion, browser, browserVersion, ...more } = body as Record<string, string>
    const fits = /^(code|chat|wiki|review|pages|other)$/.test(surface!) && app === 'web' && /^[0-9A-Za-z.+-]{1,32}$/.test(appVersion!) && /^(macos|windows|linux|ios|android|other)$/.test(os!) && /^[0-9A-Za-z._-]{1,32}$/.test(osVersion ?? '1') && /^(chrome|safari|firefox|edge|other)$/.test(browser!) && /^\d{1,4}$/.test(browserVersion ?? '1') && Object.keys(more).length === 0
    if (!fits) throw new Refused(400, 'invalid_heartbeat', 'It does not fit.')
    part<unknown[]>(world, 'active', () => []).push(body)
    return {}
  },
  'GET /test/active': ({ world }) => part<unknown[]>(world, 'active', () => []),
  'GET /test/reports': ({ world }) => part<unknown[]>(world, 'reports', () => []),
  'GET /test/feedback': ({ world }) => part<unknown[]>(world, 'feedback', () => []),
} satisfies Routes
