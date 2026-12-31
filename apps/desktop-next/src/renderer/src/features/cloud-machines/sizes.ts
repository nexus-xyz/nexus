import { useQuery } from '@tanstack/react-query'
import type { MachineSize } from '@shared/rest/cloud'
import { call } from '@/services/platform'

// The sizes of cloud machines, and how long the person's machines ran this month. Null: an older server knows neither.

export const SIZES = ['cloud-machine-settings']
export const useMachineSettings = () => useQuery({ queryKey: SIZES, queryFn: () => call('cloud.machineSettings'), retry: false, refetchInterval: ({ state }) => (state.data === null ? false : 60_000) })

const NAMES: Record<string, string> = { auto: 'Auto', small: 'Small', default: 'Medium', large: 'Large', xlarge: 'Extra large' }
export const sizeName = (id: string) => NAMES[id] ?? id
export const shapeOf = ({ cpus, memoryGb }: Pick<MachineSize, 'cpus' | 'memoryGb'>) => `${cpus} CPU · ${memoryGb} GB`
