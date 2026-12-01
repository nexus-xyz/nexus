import { isPageId } from "@nexus/kit";
import { Redirect, useLocalSearchParams, type Href } from "expo-router";
import { useEffect, useState } from "react";
import { useAuth } from "@/auth";
import SignIn from "@/app/sign-in";

/**
 * A shared link: `https://<Nexus UI>/a/<key>` tapped in Slack, Mail or Messages, or `nexus://a/<key>` from
 * the viewer's "Open in the app". Outside the sign-in guard, so a link opened signed out signs in here first and then
 * opens. The artifact screen reads the key: an artifact's id, or a public link's token. A page's id opens the page
 * for its owner, or the share of it the reader may read.
 */
export default function SharedLink() {
  const { key } = useLocalSearchParams<{ key: string }>();
  const { core } = useAuth();
  if (!core) return <SignIn />;
  if (key && isPageId(key)) return <PageLink id={key} />;
  return <Redirect href={{ pathname: "/artifact/[id]", params: { id: key } }} />;
}

/**
 * Gateway says where `/a/<page id>` goes. A refusal or an error (an older Gateway answers 404) goes to the artifact
 * screen, which says the link doesn't open.
 */
function PageLink({ id }: { id: string }) {
  const { artifacts } = useAuth();
  const [to, setTo] = useState<Href | null>(null);
  useEffect(() => {
    const refused: Href = { pathname: "/artifact/[id]", params: { id } };
    if (!artifacts) {
      setTo(refused);
      return;
    }
    let live = true;
    artifacts.pageLink(id).then(
      (link) => {
        if (!live) return;
        if (link.artifactId) setTo({ pathname: "/artifact/[id]", params: { id: link.artifactId } });
        else if (link.org) setTo({ pathname: "/page/[id]", params: { id } });
        else setTo(refused);
      },
      () => {
        if (live) setTo(refused);
      },
    );
    return () => {
      live = false;
    };
  }, [artifacts, id]);
  return to ? <Redirect href={to} /> : null;
}
