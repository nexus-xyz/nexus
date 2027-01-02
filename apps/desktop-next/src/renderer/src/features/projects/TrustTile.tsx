import { navigate } from '@/models/navigation'
import { useFolders } from './folders'
import { Tile } from './Ready'

/** The Overview's word on trust: how many of the project's folders here agents may use without asking. */
export function TrustTile({ project }: { project: string }) {
  const folders = useFolders(project)
  const read = folders.filter(({ settings }) => settings)
  const trusted = read.filter(({ settings }) => settings?.trusted === true).length
  const open = () => navigate('project', { project, tab: 'trust' })
  if (!folders.length) return <Tile name="Trust on this computer" tone="quiet" value="No folders here" detail="Clone a repository to work on it here" onOpen={open} />
  const value = read.length < folders.length ? undefined : trusted === folders.length ? 'Trusted' : folders.length === 1 ? 'Not trusted' : `${trusted} of ${folders.length} folders trusted`
  return <Tile name="Trust on this computer" tone={trusted === folders.length ? 'good' : 'quiet'} value={value} detail={trusted === folders.length ? 'Agents run its hooks without asking' : 'Agents ask before they use its settings'} onOpen={open} />
}
