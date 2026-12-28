// A command as it is typed into a shell of the person's (models/workbench/run.ts).

/** Printed before the command's own output: what comes before it is the shell's greeting and the typed line. */
export const BEGIN = 'nexus-begin'

/** `exec`: the shell ends with the command, and keeps no history of it. */
export const typedLine = (command: string) => ` exec sh -c 'printf "nexus-%s\\n" begin; ${command.replaceAll("'", `'\\''`)}'\r`
