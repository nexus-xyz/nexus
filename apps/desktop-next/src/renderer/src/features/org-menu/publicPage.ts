import { call } from '@/services/platform'

/** Asked when the menu shows it, or the pointer is on the way there: the app's start asks nothing. */
export const publicPage = { queryKey: ['company-page'], queryFn: () => call('company.page'), retry: false }
