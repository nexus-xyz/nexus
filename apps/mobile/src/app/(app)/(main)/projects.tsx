import { Redirect } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { useAuth, useCore } from "@/auth";
import { Blank, Empty, Footnote, LargeTitle, Loading, Page, Row, Section } from "@/list";
import { PROJECT_MEMORY } from "@/project-memory-flag";
import { readProjects } from "@/project-memory-projects";
import { loadProjects, type MemoryAccount, type ProjectEntry } from "@/project-memory-store";

/**
 * The organization's projects, each opening its shared memory. Behind the project memory build switch. Without a
 * network it shows the last good list, so cached notes still open. Only a whole list read now forgets this phone's
 * copies of projects no longer in it. The list belongs to one sign-in and organization: another one starts afresh.
 */
export default function Projects() {
  const { memoryAccount } = useAuth();
  if (!PROJECT_MEMORY) return <Redirect href="/settings" />;
  const scope = memoryAccount ? [memoryAccount.gateway, memoryAccount.user, memoryAccount.tenant].join("\n") : "";
  return <ProjectList key={scope} account={memoryAccount} />;
}

function ProjectList({ account }: { account: MemoryAccount | undefined }) {
  const core = useCore();
  const [projects, setProjects] = useState<ProjectEntry[] | undefined>(() => (account ? loadProjects(account) : undefined));
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    setError(null);
    readProjects(() => core.request<unknown>("GET", "/v1/projects"), account).then(
      (read) => {
        if (read.kind === "invalid") setError("Projects did not read as a list.");
        else if (read.kind === "list") setProjects(read.projects);
      },
      (e: Error) => setError(e.message),
    );
  }, [core, account]);
  useEffect(load, [load]);

  if (!projects) return error ? <Blank title="Projects did not load" body={error} tone="danger" /> : <Loading alone />;
  return (
    <Page onRefresh={load}>
      <LargeTitle>Projects</LargeTitle>
      {error ? <Footnote>This is the last list this phone read. {error}</Footnote> : null}
      <Section footer="Each project's memory is shared with everyone in the project.">
        {projects.length === 0 ? <Empty>No projects yet. Create one in Nexus for desktop.</Empty> : null}
        {projects.map((project) => (
          <Row key={project.id} label={project.name} href={{ pathname: "/project/[id]/memory", params: { id: project.id } }} />
        ))}
      </Section>
    </Page>
  );
}
