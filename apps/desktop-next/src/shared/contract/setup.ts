import type { McpServerInput } from '../nexus-kit/protocol/types'

/** One thing of Claude Code, Cursor or Codex found on this computer (GPUI's `nexus_importers::Found`). */
export interface SetupFound {
  /** The file, and the server's name for an MCP server. */
  key: string
  source: 'Claude Code' | 'Cursor' | 'Codex'
  project: boolean
  kind: 'skill' | 'instructions' | 'mcp'
  name: string
  /** Where it was found, with the home folder written `~`. */
  origin: string
  /** A skill's SKILL.md, or text for the instructions. */
  content: string
  /** An MCP server as Nexus would add it: what it runs, and the names of the values it needs. Never a value. */
  server?: McpServerInput
  /** Something in its command or address looked like a key and was left out. */
  cut?: boolean
  /** Why it can't be imported. */
  why?: string
  notes: string[]
  /** Picked when the list opens. */
  picked: boolean
}
