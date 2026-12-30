import { mergeOnce } from '../once'
import type { RestHandlers } from './api'

// `Words`, `Rules` and `Consent` files have no calls. Their pages bring them along.
const files = import.meta.glob<{ default: RestHandlers }>(['./*.ts', '!./api.ts', '!./first.ts', '!./index.ts', '!./*.test.ts', '!./*{Words,Rules,Consent}.ts'], { eager: true })

/** Every REST call of the app, by its name. */
export const restHandlers: RestHandlers = mergeOnce(Object.values(files).map((file) => file.default))
