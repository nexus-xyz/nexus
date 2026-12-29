import { useQuery } from '@tanstack/react-query'
import { Row, SHARED, useFailure, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Select } from '@/ui'

const ASK = 'ask'

/** Which computer runs the sessions that a cloud session starts outside the cloud (today's app: "Runs local subsessions"). Without the choice (an older Gateway) it
 * shows nothing. */
export function LocalRunner() {
  const choice = useQuery({ queryKey: ['computers', 'local'], queryFn: () => call('computers.local') })
  const save = useSave(['computers'])
  const failure = useFailure(choice.isError && !choice.data ? choice.error.message : undefined, () => choice.refetch())
  const label = 'Your computer for cloud sessions'
  if (choice.isError && !choice.data && !failure.said)
    return (
      <Row anchor="local-runner" label={failure.shared ? SHARED : label} hint={failure.shared ? choice.error.message : `Couldn't load your computers. ${choice.error.message}`}>
        <Button size="sm" loading={choice.isFetching} onClick={failure.retryAll}>
          Try again
        </Button>
      </Row>
    )
  if (!choice.data) return null
  const { computers, picked } = choice.data
  if (computers.length < 2) return <Row anchor="local-runner" label={label} hint={computers[0] ? `An agent in the cloud can also start sessions on ${computers[0].name}.` : 'An agent in the cloud can also start sessions on a computer of yours. Sign in to Nexus there first.'} />
  return (
    <Row anchor="local-runner" label={label} hint="An agent in the cloud can also start sessions on a computer of yours. Pick which one.">
      {save.status}
      <Select
        label={label}
        value={picked && computers.some((c) => c.id === picked) ? picked : ASK}
        onValueChange={(id) => void save.save(() => call('computers.pick', { id: id === ASK ? null : id }))}
        options={[{ value: ASK, label: 'Ask each time' }, ...computers.map((c) => ({ value: c.id, label: c.name }))]}
      />
    </Row>
  )
}
