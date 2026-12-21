/** What a person does in a coding session from another device. */
export type CodeAction =
  | { kind: "send"; text: string }
  | { kind: "stop" }
  | { kind: "approve"; requestId: string; decision: "allow" | "allowSession" | "deny"; message: string | null; answers: Record<string, string | string[]> | null };
