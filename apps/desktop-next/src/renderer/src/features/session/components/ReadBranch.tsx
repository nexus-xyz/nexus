import { useGit } from '@/models/workbench/changes'
import { Branch } from './Branch'

/** The branch of the folder that a session on this computer works in, read from the folder. */
export const ReadBranch = ({ session }: { session: string }) => <Branch session={session} name={useGit(session).data?.branch} />
