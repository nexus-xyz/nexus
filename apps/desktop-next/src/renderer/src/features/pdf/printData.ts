export const MAX_PRINT_BYTES = 192 * 1024 ** 2

export const MAX_PRINT_PAGES = 10_000
export const MAX_SHEET_BYTES = 64 * 1024 ** 2
export const MAX_JOB_BYTES = 512 * 1024 ** 2

export interface Sheet {
  width: number
  height: number
  data: Uint8Array
}

export class PrintPageError extends Error {
  constructor(readonly page: number, cause: unknown) {
    super(`Could not print page ${page}`, { cause })
  }
}
