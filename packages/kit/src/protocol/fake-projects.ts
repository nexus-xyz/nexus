// A person's projects in the fake server, with the `projectSettings` operations and `listFolders`, as the Rust fake's
// (crates/nexus-protocol-fake/src/project_settings.rs and own_computer.rs).
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The one folder of the fake's computer. A scenario names it, and the fake needs no value for it. */
const FOLDER = "$var:folder";

interface Kept {
  project: JsonObject;
  pinned: boolean;
  archived: boolean;
  setup: string;
}

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);

export class FakeProjects {
  private all: Kept[];

  constructor(projects: JsonObject[]) {
    this.all = projects.map((project) => ({ project, pinned: false, archived: false, setup: "" }));
  }

  list(): JsonObject[] {
    return this.all.filter((kept) => !kept.archived).map((kept) => kept.project);
  }

  private kept(id: unknown): Kept {
    const kept = this.all.find(({ project }) => project.id === id);
    if (!kept) throw refused("There is no such project.", "project");
    return kept;
  }

  nameOf(id: string): string | undefined {
    const kept = this.all.find(({ project }) => project.id === id);
    return kept && String(kept.project.name);
  }

  /** The id of a project the server has. */
  named(id: unknown): string {
    return String(this.kept(id).project.id);
  }

  /** An archived project comes back, and a renamed one keeps its name. */
  add({ folder }: JsonObject): JsonObject {
    if (folder !== FOLDER) throw refused(`${String(folder)} is not a folder.`, "folder");
    const known = this.all.find(({ project }) => project.id === "pr_folder");
    const kept = known ?? { project: { id: "pr_folder", name: "folder", org: null }, pinned: false, archived: false, setup: "" };
    if (!known) this.all.push(kept);
    kept.archived = false;
    return { project: kept.project };
  }

  /** The computer's one folder is in the person's home folder, and has no folder in it. */
  folders({ path }: JsonObject): JsonObject {
    const added = this.all.some(({ project }) => project.id === "pr_folder") && { project: "pr_folder" };
    if (path === FOLDER) return { path, ...added, folders: [] };
    if (path === "" || path === "~") return { path: "/home/person", folders: [{ name: "folder", ...added }] };
    throw refused(`No folder at ${String(path)}.`, "path");
  }

  settings(id: unknown): JsonObject {
    const { project, pinned, archived, setup } = this.kept(id);
    return { project, pinned, archived, ...(setup && { setup }) };
  }

  update({ project: id, name, pinned, archived, setup }: JsonObject): JsonObject {
    const kept = this.kept(id);
    if (name !== undefined) {
      if (!String(name).trim()) throw refused("A project needs a name.", "name");
      kept.project = { ...kept.project, name: String(name).trim() };
    }
    if (pinned !== undefined) kept.pinned = pinned === true;
    if (archived !== undefined) kept.archived = archived === true;
    if (setup !== undefined) kept.setup = String(setup).trim();
    return this.settings(id);
  }

  remove({ project: id }: JsonObject): JsonObject {
    const kept = this.kept(id);
    this.all = this.all.filter((other) => other !== kept);
    return {};
  }
}
