import { useQuery } from '@tanstack/react-query'
import { AlertTriangle } from 'lucide-react'
import { useEffect } from 'react'
import { call } from '@/services/platform'
import { Button, EmptyState } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { noteOpened } from './opened'
import { Waiting } from './PageFrame'

/** A session that someone shared, to read. */
export function SharedSession({ id }: { id: string }) {
  const text = useQuery({ queryKey: ['library', 'markdown', id], queryFn: () => call('library.markdown', { id: id }) })
  const here = text.isSuccess
  useEffect(() => void (here && noteOpened(id)), [here, id])
  if (text.isPending) return <Waiting />
  if (text.error) return <EmptyState icon={AlertTriangle} title="This Artifact didn't load" description={text.error.message} action={<Button onClick={() => void text.refetch()}>Try again</Button>} />
  return (
    <div className="scroll-y h-full">
      <div className="mx-auto max-w-180 px-8 py-6">
        {/* Gateway puts a `---` metadata block before a chat: it is not for reading. */}
        <Markdown text={text.data.replace(/^---\n[\s\S]*?\n---\n/, '').trimStart()} />
      </div>
    </div>
  )
}
