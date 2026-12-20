import { searchNotes, seenOf, type MemoryConflictChoice, type MemorySeen, type ProjectNoteDraft } from "@nexus/kit";
import { Redirect, useLocalSearchParams } from "expo-router";
import { useEffect, useState } from "react";
import { Alert } from "react-native";
import { Blank, Empty, Field, Footnote, LargeTitle, Page, Row, Section } from "@/list";
import { PROJECT_MEMORY } from "@/project-memory-flag";
import { NoteEditor, NoteReader, ReviewSheet } from "@/project-memory-sheets";
import { useProjectMemory } from "@/project-memory-state";
import { reviewSeen } from "@/project-memory-view";
import { conflictLabel } from "@/project-memory-words";

/** A project's shared memory: its notes, a search, and the person's changes, which wait on the phone until they go. */
export default function ProjectMemory() {
  const { id } = useLocalSearchParams<{ id: string }>();
  if (!PROJECT_MEMORY || !id) return <Redirect href="/settings" />;
  return <MemoryPage projectId={id} />;
}

/** An open editor: the note it edits and what the person saw when it opened (none for a new note), and the words. */
type Editing = { noteId?: string; seen?: MemorySeen; original: ProjectNoteDraft; draft: ProjectNoteDraft; notice?: string };
const sameDraft = (a: ProjectNoteDraft, b: ProjectNoteDraft) => a.title === b.title && a.body === b.body && a.tags.join("\n") === b.tags.join("\n");
const REFUSED = "This change could not be kept now. Your words stay here.";

function MemoryPage({ projectId }: { projectId: string }) {
  const memory = useProjectMemory(projectId);
  const [query, setQuery] = useState("");
  // Sheets hold IDs, never a copy of a note: they show the live row, and close when it is gone.
  const [reading, setReading] = useState<{ id: string; seen: MemorySeen }>();
  const [editing, setEditing] = useState<Editing>();
  const [reviewing, setReviewing] = useState<string>();
  const { state, rows } = memory;
  const readRow = reading ? rows.find((row) => row.id === reading.id) : undefined;
  const conflict = reviewing ? state.conflicts.find((entry) => entry.id === reviewing) : undefined;

  // The note under an open sheet went (deleted, purged, access lost, another account): the reader closes, and the
  // editor's unsaved words go to review, never back on screen after a reset.
  useEffect(() => {
    if (reading && (!readRow || state.held)) setReading(undefined);
    if (reviewing && (!conflict || state.held)) setReviewing(undefined);
    if (!editing?.noteId || editing.notice) return;
    const gone = state.held || editing.seen?.generation !== state.generation || !rows.some((row) => row.id === editing.noteId);
    if (!gone) return;
    if (sameDraft(editing.draft, editing.original) || (editing.seen && memory.edit(editing.noteId, editing.draft, editing.seen) !== "refused")) setEditing(undefined);
    else setEditing({ ...editing, notice: "This note is no longer here. Copy your words before you close." });
  }, [reading, readRow, reviewing, conflict, editing, rows, state.held, state.generation, memory]);

  if (memory.status === "off") return <Blank title="Project memory is not on here" body="This Gateway does not offer project memory yet." />;
  // A purge forgets the generation too (`forgetPurged`); lost access keeps it (`forgetNotes`).
  if (state.held && state.generation === null)
    return <Blank title="This project's memory was cleared" body="Your waiting changes are kept for review." action={{ label: "Load it again", onPress: memory.refresh }} />;
  if (memory.status === "forgotten" || state.held) return <Blank title="You cannot read this project's memory" body="Your changes stay on this phone until your access comes back." />;

  const shown = searchNotes(rows, query);
  const startEdit = () => {
    if (!readRow || !reading) return;
    const words = { title: readRow.title, body: readRow.body, tags: readRow.tags };
    setEditing({ noteId: readRow.id, seen: reading.seen, original: words, draft: words });
  };
  const save = () => {
    if (!editing) return;
    const outcome = editing.noteId && editing.seen ? memory.edit(editing.noteId, editing.draft, editing.seen) : memory.create(editing.draft);
    if (outcome === "refused") setEditing({ ...editing, notice: REFUSED });
    else if (outcome !== "failed") {
      setEditing(undefined);
      setReading(undefined);
    }
  };
  const confirmDelete = () => {
    const target = reading;
    if (!target) return;
    Alert.alert("Delete this note?", "It goes for everyone in the project.", [
      { text: "Cancel", style: "cancel" },
      {
        text: "Delete",
        style: "destructive",
        onPress: () => {
          const outcome = memory.remove(target.id, target.seen);
          if (outcome === "refused") Alert.alert("Not deleted", "This change could not be kept now.");
          else if (outcome !== "failed") setReading(undefined);
        },
      },
    ]);
  };
  const choose = (choice: MemoryConflictChoice) => {
    if (!conflict) return;
    if (memory.resolve(conflict, choice, reviewSeen(state, conflict, rows)) !== "refused") setReviewing(undefined);
  };

  return (
    <Page onRefresh={memory.refresh}>
      <LargeTitle>Memory</LargeTitle>
      {memory.status === "paused" ? <Footnote>Memory is off for this project. Your changes wait on this phone.</Footnote> : null}
      {state.conflicts.length ? (
        <Section title="To review">
          {state.conflicts.map((entry) => (
            <Row key={entry.id} label={entry.draft?.title || entry.current?.title || "A change"} detail={conflictLabel(entry)} onPress={() => setReviewing(entry.id)} />
          ))}
        </Section>
      ) : null}
      <Section>
        <Field value={query} onChangeText={setQuery} placeholder="Search notes" accessibilityLabel="Search notes" autoCorrect={false} />
      </Section>
      <Section>
        {memory.canWrite ? <Row label="New note" tone="primary" onPress={() => setEditing({ original: { title: "", body: "", tags: [] }, draft: { title: "", body: "", tags: [] } })} /> : null}
        {shown.length === 0 ? <Empty>{query ? "No note holds these words." : "This project keeps no notes yet."}</Empty> : null}
        {shown.map((row) => (
          <Row key={row.id} label={row.title} detail={row.body.split("\n").find((line) => line.trim()) ?? ""} value={row.pending ? "Waiting" : undefined} onPress={() => setReading({ id: row.id, seen: seenOf(state, row) })} />
        ))}
      </Section>
      <NoteReader row={editing ? undefined : readRow} canWrite={memory.canWrite} onEdit={startEdit} onDelete={confirmDelete} onClose={() => setReading(undefined)} />
      <NoteEditor
        heading={editing?.noteId ? "Edit note" : "New note"}
        draft={editing?.draft}
        notice={editing?.notice}
        onDraft={(draft) => setEditing((now) => (now ? { ...now, draft } : now))}
        onSave={save}
        onClose={() => setEditing(undefined)}
      />
      <ReviewSheet conflict={conflict} choices={conflict ? memory.choices(conflict) : []} onChoose={choose} onClose={() => setReviewing(undefined)} />
    </Page>
  );
}
