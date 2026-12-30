import { createContext } from 'react'
import type { Row } from '@/models/sessions'
import { folderOf } from '@/lib/agentFolder'
import { toolKind } from '@/lib/toolWords'

/** The folder that the steps drawn inside work in: a sub-agent's. Their paths are said from there (`shortInput`). */
export const Folder = createContext<string | undefined>(undefined)

/** Where a sub-agent's steps work: the folder its first command goes to with `cd`. */
export const agentFolder = (rows: readonly Row[]) =>
  folderOf(rows.flatMap((row) => (row.kind === 'tool' && toolKind(row.name) === 'command' && typeof row.input.command === 'string' ? [row.input.command] : [])))
