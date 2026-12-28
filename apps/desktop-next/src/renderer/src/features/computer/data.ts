import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'

export const useDesktopData = () => useQuery({ queryKey: ['desktop-data'], queryFn: () => call('local.desktopData') })
