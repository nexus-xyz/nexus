import { openOverlay } from '@/models/overlay'
import { Button } from '@/ui'
import { PageQuestion } from '../calls/Question'
import { useQueries } from './api'

/** The page has no rows until its owner looks at the query that an agent wrote. */
export function DataQuestion({ page, title }: { page: string; title: string }) {
  const { data } = useQueries(page)
  const waiting = data?.owner ? data.queries.filter(({ waits }) => waits).length : 0
  if (!waiting) return null
  return (
    <PageQuestion
      label="Approve the data of this artifact?"
      actions={
        <Button size="sm" variant="primary" onClick={() => openOverlay('page-data', { id: page, title })}>
          Review
        </Button>
      }
    >
      {waiting === 1 ? '1 query of this artifact needs your approval.' : `${waiting} queries of this artifact need your approval.`}
    </PageQuestion>
  )
}
