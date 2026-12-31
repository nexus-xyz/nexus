// How the engine words its line about a project's own agent settings (crates/nexus-workbench/src/claude_trust.rs, and
// muse/trust.rs for Muse Code). Pure, so the transcript tells the line apart without loading the note that draws it.

/** The line of a project whose settings stay off: the agent, "settings" or "config", and what they would turn on. */
export const SAID = /^This project's own (Claude|OpenCode|Muse Code) (settings|config) (?:are|is) off(?: \(([^)]*)\))?/

/** Any line about a project's own settings, also one this app words no other way. */
export const TRUST_NOTE = /^This project's own (Claude|OpenCode|Muse Code) /
