import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'
import { useAccess } from './access'

/**
 * Whether the person may change billing: an owner, or an admin that an owner allowed. The permissions name only owners.
 * For an admin the answer of billing itself says it, and until it is here they may not.
 */
export function useBills(): boolean {
  const access = useAccess()
  const owner = access.can('org.billing')
  const asked = useQuery({ queryKey: ['billing'], queryFn: () => call('billing.summary'), enabled: !owner && access.role === 'admin', retry: false })
  return owner || asked.data?.manages === true
}

/**
 * The phone app from the App Store opened this browser: Apple allows no way to buy there. The website keeps it in a cookie
 * until the browser closes, for each of its pages.
 */
export const nothingToBuy = (cookies = document.cookie) => cookies.split(';').some((one) => one.trim() === 'nexus.app-client=ios')
