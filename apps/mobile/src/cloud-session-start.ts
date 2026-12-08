import { agentConfiguredProvider, newIdempotencyKey, routeOf, type AgentAccessEntry, type AgentProject, type CreateSession, type ProviderKeySummary, type SessionPayer } from "@nexus/kit";
import { normalizeRepoInput, type CloudSessionAgent } from "@nexus/kit/cloud-session-helpers";
import { agentSetupAvailable } from "./agent-steps";

export type CloudStartTarget =
  | { kind: "repository"; repo: string; manual: boolean }
  | { kind: "project"; projectId: string };

export type CloudStartSource = CloudStartTarget["kind"];

export function cloudSessionBody({ target, agent, model, prompt, title, payer }: {
  target: CloudStartTarget;
  agent: CloudSessionAgent;
  model: string;
  prompt: string;
  title: string;
  payer: SessionPayer;
}): CreateSession {
  const trimmed = title.trim();
  const details = { agent, model, prompt: prompt.trim(), ...(trimmed ? { title: trimmed } : {}), payer };
  switch (target.kind) {
    case "repository": return { repo: target.manual ? normalizeRepoInput(target.repo) : target.repo, ...details };
    case "project": return { projectId: target.projectId, ...details };
  }
}

export type CloudStartAttempt = { signature: string; id: string };

export function cloudStartAttempt(body: CreateSession, last: CloudStartAttempt | null): CloudStartAttempt {
  const signature = JSON.stringify(body);
  return last?.signature === signature ? last : { signature, id: newIdempotencyKey() };
}

export type CloudProject = { id: string; name: string };

export function cloudProjectChoices(projects: readonly AgentProject[]): CloudProject[] {
  // A Cloud project needs a Gateway id and a repository to clone.
  return projects.flatMap(({ id, name, repos }) => id && repos.length ? [{ id, name }] : []);
}

export function cloudPayers({ agent, entry, subscriptions, personalKey, picked }: {
  agent: CloudSessionAgent;
  entry?: AgentAccessEntry;
  subscriptions: boolean;
  personalKey?: ProviderKeySummary;
  picked?: SessionPayer;
}): { choices: SessionPayer[]; payer: SessionPayer | undefined } {
  const gateway = entry && routeOf(entry, "gateway");
  const choices: SessionPayer[] = [];
  // OpenCode's configured provider is Nexus on Cloud, even though it has no Gateway route in agent access.
  if (agentConfiguredProvider(agent) || gateway?.available !== false) choices.push("nexus");
  // Desktop Cloud cannot use Codex or OpenCode on a subscription.
  if (agent === "claude" && entry && agentSetupAvailable(entry, "subscription", subscriptions)) choices.push("plan");
  if (personalKey?.scope === "user" && personalKey.provider === gateway?.provider && !personalKey.unused &&
      (personalKey.state === undefined || personalKey.state === "valid")) choices.push("key");

  const preferred = entry?.route === "subscription" && choices.includes("plan") ? "plan" : choices[0];
  return { choices, payer: picked && choices.includes(picked) ? picked : preferred };
}
