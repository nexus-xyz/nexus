import { cloudSessionTitle } from "@nexus/kit/cloud-session-helpers";
import { Redirect, Stack, useIsFocused } from "expo-router";
import { useCore } from "@/auth";
import { CLOUD_OFF } from "@/cloud-off";
import { CLOUD_ON } from "@/cloud-on";
import { cloudStatus } from "@/cloud-sessions";
import { Empty, Footnote, Loading, Page, Row, Section } from "@/list";
import { useCloudSessions } from "@/use-cloud-sessions";

/** What a cloud session is, where the list has none yet. */
const EMPTY = "A cloud session is a coding agent that works on one of your GitHub repositories on a cloud machine. Start one with New Cloud session, or with Run on › Cloud in a new session. It appears here, and you follow, steer and approve it from the phone.";

/**
 * The person's cloud sessions. Where this person can't use them, the page says so (`cloud-off.ts`). A build without
 * cloud sessions opens the Inbox instead (`cloud-on.ts`).
 */
export default function CloudSessions() {
  const core = useCore();
  const focused = useIsFocused();
  const { result, loading, refresh } = useCloudSessions(core, focused && CLOUD_ON);
  if (!CLOUD_ON) return <Redirect href="/inbox" />;
  return <Page onRefresh={refresh} refreshing={loading && !!result}>
    <Stack.Screen options={{ title: "Cloud sessions" }} />
    {!result ? <Loading /> : null}
    {result?.state === "disabled" ? <Footnote>{CLOUD_OFF}</Footnote> : null}
    {result?.state === "error" ? <Section footer={result.error} footerTone="danger"><Row label="Retry" onPress={refresh} /></Section> : null}
    {result?.state === "ready" ? <>
      <Section><Row label="New Cloud session" icon="plus" tone="primary" href="/cloud-sessions/new" /></Section>
      <Section title="Recent">
        {result.sessions.map((session) => <Row key={session.id} label={cloudSessionTitle(session)} detail={session.repo}
          value={cloudStatus(session)} href={{ pathname: "/cloud-sessions/[id]", params: { id: session.id } }} />)}
      </Section>
      {!result.sessions.length ? <Empty>{EMPTY}</Empty> : null}
    </> : null}
  </Page>;
}
