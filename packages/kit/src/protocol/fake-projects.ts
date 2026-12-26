// A person's projects in the fake server, with the `projectSettings` operations and `listFolders`, as the Rust fake's
// (crates/nexus-protocol-fake/src/project_settings.rs and own_computer.rs).
import type { JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The one folder of the fake's computer. A scenario names it, and the fake needs no value for it. */
export const FOLDER = "$var:folder";
/** The one project of the organization that the fake's person is in. */
const CLOUD_PROJECT = "prj_website";

interface Kept {
  project: JsonObject;
  pinned: boolean;
  archived: boolean;
  setup: string;
  sharedMemory: string;
}

/** What a watch on the projects sent last, each by its id. */
export interface Told {
  projects: Map<string, JsonObject>;
  clones: Map<string, JsonObject>;
}

/** GitHub's `owner/name`, the only source that the fake can clone. */
const GITHUB = /^[\w.-]+\/([\w.-]+)$/;

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);

export class FakeProjects {
  private all: Kept[];
  private clones = new Map<string, JsonObject>();

  constructor(projects: JsonObject[]) {
    this.all = projects.map(({ pinned, archived, ...project }) => ({
      project,
      pinned: pinned === true,
      archived: archived === true,
      setup: "",
      sharedMemory: "shared",
    }));
  }

  /** A project with what the person set of it. */
  private told({ project, pinned, archived }: Kept): JsonObject {
    return { ...project, ...(pinned && { pinned }), ...(archived && { archived }) };
  }

  list({ org, archived }: JsonObject): JsonObject[] {
    const listed = this.all.filter((kept) => kept.archived === (archived === true));
    return listed.filter(({ project }) => org === undefined || project.org === org).map((kept) => this.told(kept));
  }

  /** `cloneProject` answers when the clone starts. The clone ends after the answer. */
  clone({ source }: JsonObject): JsonObject {
    if (!GITHUB.test(String(source))) throw refused(`${String(source)} is no repository.`, "source");
    return this.cloneStarts({ source: String(source) });
  }

  private cloneStarts(of: JsonObject): JsonObject {
    const clone = { id: `cl_${this.clones.size + 1}`, ...of, state: "running", stage: "Connecting" };
    this.clones.set(clone.id, clone);
    return { clone };
  }

  /** `cloneCloudProject`: the fake's organization has one project, with two repositories. */
  cloneCloud({ cloud }: JsonObject): JsonObject {
    if (cloud !== CLOUD_PROJECT) throw refused("You are in no such project of your organization.", "cloud");
    const repositories = ["acme/site", "acme/api"].map((source) => ({ source, state: "waiting" }));
    return this.cloneStarts({ source: "Website", cloud, repositories });
  }

  /** The same project again gets the folder it has. */
  private cloudCloneEnds(id: string, clone: JsonObject): void {
    const { source = "", cloud = "" } = clone;
    if (!this.all.some((kept) => kept.project.id === "pr_website")) {
      this.all.push({ project: { id: "pr_website", name: source, org: null, git: false, cloud }, pinned: false, archived: false, setup: "", sharedMemory: "shared" });
    }
    const repositories = (clone.repositories as JsonObject[]).map((repository) => ({ ...repository, state: "done" }));
    this.clones.set(id, { id, source, cloud, repositories, state: "done", project: "pr_website" });
  }

  /** A clone of a repository that is a project already fails: its folder is there. */
  cloneEnds(id: string): void {
    const clone = this.clones.get(id) as JsonObject;
    if (clone.cloud) return this.cloudCloneEnds(id, clone);
    const source = String(clone.source);
    const name = GITHUB.exec(source)?.[1] ?? "";
    const project = `pr_${name}`;
    if (this.all.some((kept) => kept.project.id === project)) {
      const error = new Refusal("clone_failed", `There is a folder ${name} already.`).object() as unknown as JsonObject;
      this.clones.set(id, { id, source, state: "failed", error });
      return;
    }
    const repositories = [`github.com/${source.toLowerCase()}`];
    this.all.push({ project: { id: project, name, org: null, git: true, repositories }, pinned: false, archived: false, setup: "", sharedMemory: "shared" });
    this.clones.set(id, { id, source, state: "done", project });
  }

  /** What a watch must know now. Only a Nexus app of the owner hears of a clone. */
  now(nexusApp: boolean): Told {
    const projects = new Map(this.all.map((kept) => [String(kept.project.id), this.told(kept)]));
    return { projects, clones: new Map(nexusApp ? this.clones : []) };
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
    const kept = known ?? { project: { id: "pr_folder", name: "folder", org: null, git: false }, pinned: false, archived: false, setup: "", sharedMemory: "shared" };
    if (!known) this.all.push(kept);
    kept.archived = false;
    return { project: this.told(kept) };
  }

  /** The computer's one folder is in the person's home folder, and has no folder in it. */
  folders({ path }: JsonObject): JsonObject {
    const added = this.all.some(({ project }) => project.id === "pr_folder") && { project: "pr_folder" };
    if (path === FOLDER) return { path, ...added, folders: [] };
    if (path === "" || path === "~") return { path: "/home/person", folders: [{ name: "folder", ...added }] };
    throw refused(`No folder at ${String(path)}.`, "path");
  }

  settings(id: unknown): JsonObject {
    const kept = this.kept(id);
    const { pinned, archived, setup, sharedMemory } = kept;
    return { project: this.told(kept), pinned, archived, ...(setup && { setup }), sharedMemory, ...(kept.project.cloud !== undefined && { missingSecrets: ["DATABASE_URL"] }) };
  }

  update({ project: id, name, pinned, archived, setup, sharedMemory, cloud }: JsonObject): JsonObject {
    const kept = this.kept(id);
    if (name !== undefined && !String(name).trim()) throw refused("A project needs a name.", "name");
    if (sharedMemory != null) {
      if (!["shared", "repository", "off"].includes(String(sharedMemory))) throw refused("There is no such choice.", "sharedMemory");
      kept.sharedMemory = String(sharedMemory);
    }
    if (cloud !== undefined) {
      const named = String(cloud).trim();
      if (named && named !== CLOUD_PROJECT) throw refused("You are in no such project of your organization.", "cloud");
      const { cloud: _, ...project } = kept.project;
      kept.project = { ...project, ...(named && { cloud: named }) };
    }
    if (name !== undefined) {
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

/** The next push of a watch on the projects, or none when nothing changed. */
export function projectsChange(before: Told, now: Told, reset: boolean): JsonObject | undefined {
  const changed = (old: Map<string, JsonObject>, all: Map<string, JsonObject>) =>
    [...all].filter(([id, value]) => JSON.stringify(old.get(id)) !== JSON.stringify(value)).map(([, value]) => value);
  const projects = changed(before.projects, now.projects);
  const clones = changed(before.clones, now.clones);
  const removed = [...before.projects.keys()].filter((id) => !now.projects.has(id));
  if (!reset && projects.length + clones.length + removed.length === 0) return undefined;
  return { reset, more: false, projects, removed, ...(clones.length > 0 && { clones }) };
}
