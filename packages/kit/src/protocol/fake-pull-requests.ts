// The `pullRequests` operations of the fake server, as the Rust fake's (crates/nexus-protocol-fake/src/pull_requests.rs).
// Its code host has every pull request that is linked to a session: an open one with a check that passed and one review
// thread, which a squash merges.
import type { Json, JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

const HEAD = "c0ffee1";
const THREAD = "th_1";

interface OnHost {
  comments: string[];
  replies: string[];
  resolved: boolean;
  merged: boolean;
}

/** The person's words. The host takes no empty ones. */
function words(body: Json | undefined): string {
  const text = String(body ?? "").trim();
  if (!text) throw new Refusal("invalid_request", "Write something first.", "change");
  return text;
}

const comments = (author: string, prefix: string, bodies: string[]): JsonObject[] =>
  bodies.map((body, at) => ({ id: `${prefix}_${at + 1}`, author, body }));

export class FakeCodeHost {
  private readonly pulls = new Map<string, OnHost>();

  page({ pullRequests }: { pullRequests: string[] }, url: Json | undefined): JsonObject {
    const named = this.linked(pullRequests, url ?? pullRequests.at(-1));
    const { merged, resolved, replies, comments: said } = this.of(named);
    const number = Number(/\d+$/.exec(named)?.[0] ?? 1);
    return {
      pullRequest: {
        url: named,
        codeHost: "github",
        number,
        title: `Pull request ${number}`,
        state: merged ? "merged" : "open",
        branch: "feat",
        base: "main",
        conflicts: false,
        checks: [{ name: "tests", state: "passed", required: true }],
        reviews: [],
      },
      head: HEAD,
      comments: comments("you", "co", said),
      threads: [
        {
          id: THREAD,
          path: "a.txt",
          line: 1,
          resolved,
          outdated: false,
          canReply: true,
          canResolve: true,
          comments: [{ id: "re_0", author: "reviewer", body: "Why?" }, ...comments("you", "re", replies)],
        },
      ],
      merge: { ...(!merged && { how: "now" }), blocked: [], methods: ["squash"], method: "squash" },
    };
  }

  change({ pullRequests }: { pullRequests: string[] }, { url, change }: JsonObject): JsonObject {
    const now = this.of(this.linked(pullRequests, url));
    const { kind, body, thread } = change as JsonObject;
    const known = () => {
      if (thread === THREAD) return;
      throw new Refusal("code_host_failed", "The code host has no such thread.", undefined, { reason: "refused" });
    };
    switch (kind) {
      case "comment":
        now.comments.push(words(body));
        break;
      case "reply": {
        const text = words(body);
        known();
        now.replies.push(text);
        break;
      }
      case "resolve":
      case "reopen":
        known();
        now.resolved = kind === "resolve";
        break;
      case "stopAutomaticMerge":
        break;
      default:
        throw new Refusal("invalid_request", `There is no change ${String(kind)}.`);
    }
    return {};
  }

  merge({ pullRequests }: { pullRequests: string[] }, { url, head, how, method }: JsonObject): JsonObject {
    const now = this.of(this.linked(pullRequests, url));
    if (!["now", "automatic", "queue"].includes(String(how))) {
      throw new Refusal("invalid_request", `This server does not know ${String(how)}.`, "how");
    }
    if (now.merged || head !== HEAD || how !== "now") {
      throw new Refusal("pull_request_changed", "The pull request changed after you confirmed.");
    }
    if (method !== "squash") throw new Refusal("merge_blocked", "The repository allows only squash.");
    now.merged = true;
    return {};
  }

  private linked(pullRequests: string[], url: Json | undefined): string {
    const named = pullRequests.find((linked) => linked === url);
    if (named) return named;
    throw new Refusal("pull_request_not_found", "The session has no such pull request linked.", "url");
  }

  private of(url: string): OnHost {
    const now = this.pulls.get(url) ?? { comments: [], replies: [], resolved: false, merged: false };
    this.pulls.set(url, now);
    return now;
  }
}
