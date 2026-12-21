import { Redirect, useLocalSearchParams } from "expo-router";
import { clientIdentity } from "@/connection-intent";
import { useCore } from "@/auth";
import ChatConversation from "@/chat-conversation";

export default function Conversation() {
  const { id, source } = useLocalSearchParams<{ id?: string; source?: string }>();
  const account = clientIdentity(useCore());
  // A link an earlier build made to a session on a computer: the phone has no screen for it, so a new chat opens.
  if (source === "synced" && id && id !== "new") return <Redirect href="/session/new" />;
  return <ChatConversation key={`${account}:${id ?? "new"}`} />;
}
