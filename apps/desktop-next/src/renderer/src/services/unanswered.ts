import { CallError } from '@shared/nexus-kit/protocol/client/errors'

/** No answer came, so the server may have done it. That is neither "done" nor "failed", and the person hears so. */
export const unanswered = (error: unknown) => error instanceof CallError && error.kind !== 'refused' && error.kind !== 'tooLarge'
