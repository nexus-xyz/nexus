// `searchProjectFiles` over the folders of `setup.projectFolders`, as the Rust fake's
// (crates/nexus-protocol-fake/src/project_files.rs).
import type { JsonObject, SetupWorkspace } from "./conformance";
import { Refusal } from "./fake-refusal";
import { page } from "./fake-workspace";

/** `path` without the folder `folder` in front. The empty folder holds every path. */
const within = (path: string, folder: string): string | undefined => (folder === "" ? path : path.startsWith(`${folder}/`) ? path.slice(folder.length + 1) : undefined);

/** Each repository's folder on a cloud machine: its name, with its owner in front when two share a name. */
function cloudFolders(sources: string[]): string[] {
  const name = (source: string) => (source.split("/").pop() ?? source).toLowerCase();
  return sources.map((source) => {
    const shared = sources.filter((other) => name(other) === name(source)).length > 1;
    const [owner, repo] = source.split("/");
    return repo === undefined ? source : shared ? `${owner}-${repo}` : repo;
  });
}

/** The folders to search, each with its folder on a cloud machine: the whole folder with no `sources`, else each repository's clone. */
function parts(folder: SetupWorkspace, sources: string[]): [string, string | undefined][] {
  if (!sources.length) return [["", undefined]];
  const found: [string, string][] = [];
  const clouds = cloudFolders(sources);
  sources.forEach((source, at) => {
    const clone = Object.entries(folder.origins ?? {})
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
      .find(([local, origin]) => (local === "" || (folder.repositories ?? []).includes(local)) && !found.some(([taken]) => taken === local) && origin.toLowerCase() === source.toLowerCase());
    if (clone) found.push([clone[0], clouds[at]!]);
  });
  return found;
}

export function searchProjectFiles(folder: SetupWorkspace, args: JsonObject, most: number): JsonObject {
  if (args.by !== "name") throw new Refusal("invalid_request", "A project's files are searched by name.", "by");
  const query = String(args.query).toLowerCase();
  const sources = Array.isArray(args.repositories) ? args.repositories.map(String) : [];
  const inRepository = (path: string) => (folder.repository ?? true) || (folder.repositories ?? []).some((name) => within(path, name) !== undefined);
  const found: JsonObject[] = [];
  for (const [local, cloud] of parts(folder, sources)) {
    for (const [path, file] of Object.entries(folder.files ?? {})) {
      const inside = within(path, local);
      if (inside === undefined || (file.text === undefined && file.base64 === undefined) || path.split("/").includes(".git")) continue;
      const cloudPath = cloud === undefined ? undefined : `${cloud}/${inside}`;
      if (![path, cloudPath].some((shown) => shown?.toLowerCase().includes(query))) continue;
      const git = file.git ?? "tracked";
      found.push({ path, ...(cloudPath !== undefined && { cloudPath }), ...(git === "tracked" && inRepository(path) && { tracked: true }), ...(git === "ignored" && { ignored: true }) });
    }
  }
  found.sort((a, b) => (String(a.path) < String(b.path) ? -1 : 1));
  const { items, next } = page(found, args, most);
  return { matches: items, ...next };
}
