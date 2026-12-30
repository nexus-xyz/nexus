/** A file that opens as a table, and that a sheet can be made from. */
export const isTable = (name: string) => /\.(csv|tsv|xlsx)$/i.test(name)
