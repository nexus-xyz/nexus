import type { Activity } from '../activity'
import type { ClientError } from '../clientError'
import type { ErrorSeen } from '../errorReport'
import { defineLater } from './api'

declare module './api' {
  interface RestApi {
    /** Of the desktop app, at most 20. `errorReport.ts` says what is in one. */
    'errors.send': { params: { errors: ErrorSeen[]; version: string; system: string }; result: void }
    /** Of a browser, at most 20: the website's own call, in fixed words (`clientError.ts`). */
    'errors.tell': { params: { errors: ClientError[] }; result: void }
    /** Of a browser: the person used the app in the last minute (`activity.ts`). */
    'errors.active': { params: Activity; result: void }
  }
}

export default defineLater<'errors'>({ 'errors.send': true, 'errors.tell': true, 'errors.active': true }, async () => (await import('./errors/calls')).default)
