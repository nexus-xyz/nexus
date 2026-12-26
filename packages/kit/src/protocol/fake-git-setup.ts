// The `gitSetup` operations of the fake server, as the Rust fake's (crates/nexus-protocol-fake/src/git_setup.rs). Its git
// knows no name until the person gives one, and its model always writes the same words.
import type { Json, JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The name and email that `setGitIdentity` saves. */
export function gitIdentity(args: JsonObject): JsonObject {
  const [name, email] = [String(args.name).trim(), String(args.email).trim()];
  if (!name) throw new Refusal("invalid_request", "Enter your name.");
  if (!email.includes("@")) throw new Refusal("invalid_request", "Enter an email address, like you@example.com.");
  return { name, email };
}

export function draftText(kind: Json | undefined): JsonObject {
  switch (kind) {
    case "commit":
      return { title: "Update the files" };
    case "pullRequest":
      return { title: "Update the files", body: "What changed, and why." };
    default:
      throw new Refusal("invalid_request", `There is no draft of ${String(kind)}.`, "kind");
  }
}
