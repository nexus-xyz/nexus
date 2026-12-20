import { Redirect } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { useAuth, useCore } from "@/auth";
import { Blank, Empty, Footnote, LargeTitle, Loading, Page, Row, Section } from "@/list";
import { PROJECT_MEMORY } from "@/project-memory-flag";
import { clearProjectScope } from "@/project-memory-scope";
import { forgetMissingProjects, loadProjects, parseProjects, saveProjects, type ProjectEntry } from "@/project-memory-store";

/**
 * The organization's projects, each opening its shared memory. Behind the project memory build switch. Without a
 * network it shows the last good list, so cached notes still open. Only a whole list read now forgets this phone's
 * copies of projects no longer in it.
 */
export default function Projects() {
  if (!PROJECT_MEMORY) return <Redirect href="/settings" />;
  return <ProjectList />;
}

function ProjectList() {
  const core = useCore();
  const { memoryAccount } = useAuth();
  const [projects, setProjects] = useState<ProjectEntry[] | undefined>(() => (memoryAccount ? loadProjects(memoryAccount) : undefined));
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    setError(null);
    core.request<unknown>("GET", "/v1/projects").then(
      (answer) => {
        const live = parseProjects(answer);
        if (!live) return setError("Projects did not read as a list.");
        setProjects(live);
        if (!memoryAccount) return;
        saveProjects(memoryAccount, live);
        forgetMissingProjects(memoryAccount, live.map((project) => project.id), clearProjectScope);
      },
      (e: Error) => setError(e.message),
    );
  }, [core, memoryAccount]);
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
