import { Redirect } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { useAuth, useCore } from "@/auth";
import { Blank, Empty, LargeTitle, Loading, Page, Row, Section } from "@/list";
import { PROJECT_MEMORY } from "@/project-memory-flag";
import { forgetMissingProjects } from "@/project-memory-store";

type Project = { id: string; name: string; archivedAt?: string | null };

/**
 * The organization's projects, each opening its shared memory. Behind the project memory build switch. Reading the list
 * also forgets this phone's copies of projects no longer in it.
 */
export default function Projects() {
  if (!PROJECT_MEMORY) return <Redirect href="/settings" />;
  return <ProjectList />;
}

function ProjectList() {
  const core = useCore();
  const { memoryAccount } = useAuth();
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    setError(null);
    core.request<{ data: Project[] }>("GET", "/v1/projects").then(
      (answer) => {
        setProjects(answer.data);
        if (memoryAccount) forgetMissingProjects(memoryAccount, answer.data.map((project) => project.id));
      },
      (e: Error) => setError(e.message),
    );
  }, [core, memoryAccount]);
  useEffect(load, [load]);

  if (!projects) return error ? <Blank title="Projects did not load" body={error} tone="danger" /> : <Loading alone />;
  const live = projects.filter((project) => !project.archivedAt);
  return (
    <Page onRefresh={load}>
      <LargeTitle>Projects</LargeTitle>
      <Section footer="Each project's memory is shared with everyone in the project.">
        {live.length === 0 ? <Empty>No projects yet. Create one in Nexus for desktop.</Empty> : null}
        {live.map((project) => (
          <Row key={project.id} label={project.name} detail="Memory" href={{ pathname: "/project/[id]/memory", params: { id: project.id } }} />
        ))}
      </Section>
    </Page>
  );
}
