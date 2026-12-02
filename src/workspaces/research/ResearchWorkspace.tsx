import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Button, Field, Notice, TextInput } from "../../components/ui";
import { api } from "../../services/api";
import { useSession } from "../../stores/session";

export function ResearchWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const setMessage = useSession((state) => state.setMessage);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<string[] | null>(null);
  const [title, setTitle] = useState("");
  const [authors, setAuthors] = useState("");
  const [year, setYear] = useState("");
  const [body, setBody] = useState("");
  const [specimenId, setSpecimenId] = useState(data?.specimens[0]?.id ?? "");
  const docs = data?.references.filter((item) => results == null || results.includes(item.id)) ?? [];

  async function search() {
    const found = await api.searchReferences(query);
    setResults(found.map((item) => item.id));
  }

  async function addNote() {
    if (!specimenId || !body.trim()) return;
    await api.saveAnnotation({ specimenId, kind: "observation", title: title || "Research note", body });
    setBody("");
    await reload();
    setMessage("Note stored locally.");
  }

  async function importPdf() {
    const picked = await open({ filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (typeof picked !== "string") return;
    const entered = window.prompt("Document title. The file name is not a citation unless you keep it.", title || "Untitled local PDF");
    if (!entered) return;
    await api.importPdf({
      sourcePath: picked,
      title: entered,
      authors: authors || null,
      year: year ? Number(year) : null,
      specimenId: specimenId || null,
    });
    await reload();
    setMessage("PDF copied into the research folder. Check whether text extraction succeeded before searching the body.");
  }

  return (
    <div className="grid h-full grid-cols-[1fr_320px]">
      <div className="overflow-auto p-4">
        <div className="mb-3 flex gap-2">
          <TextInput value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search titles and extracted text" />
          <Button onClick={() => void search()}>Search</Button>
          <Button onClick={() => setResults(null)}>All</Button>
        </div>
        {docs.map((doc) => (
          <article key={doc.id} className="border-b border-line py-3">
            <h2>{doc.title}</h2>
            <p className="text-muted">{[doc.authors, doc.year, doc.venue].filter(Boolean).join(" · ")}</p>
            <p className="mt-1">{doc.citation}</p>
            <p className="text-muted">{doc.reliabilityNotes}</p>
            <p className="text-[11px] uppercase tracking-wide text-muted">Text: {doc.textStatus.replace(/_/g, " ")}{doc.hasFullText ? "" : " · full text not stored"}</p>
          </article>
        ))}
      </div>
      <aside className="space-y-3 overflow-auto border-l border-line p-3">
        <Notice>A bibliographic record is not the paper. Metadata-only entries say so.</Notice>
        <Button onClick={() => void importPdf()}>Import PDF</Button>
        <Field label="Authors"><TextInput value={authors} onChange={(event) => setAuthors(event.target.value)} /></Field>
        <Field label="Year"><TextInput value={year} onChange={(event) => setYear(event.target.value)} /></Field>
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Observation</h3>
        <select className="w-full border border-line bg-canvas px-2 py-1" value={specimenId} onChange={(event) => setSpecimenId(event.target.value)}>
          {data?.specimens.map((item) => <option key={item.id} value={item.id}>{item.specimenCode ?? item.taxon}</option>)}
        </select>
        <TextInput value={title} onChange={(event) => setTitle(event.target.value)} placeholder="Title" />
        <textarea className="h-28 w-full border border-line bg-canvas p-2" value={body} onChange={(event) => setBody(event.target.value)} />
        <Button onClick={() => void addNote()}>Save note</Button>
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Notes</h3>
        {data?.specimens.flatMap((specimen) => specimen.annotations.map((note) => (
          <p key={note.id}><span className="text-muted">{specimen.specimenCode}: </span>{note.title} — {note.body}</p>
        )))}
      </aside>
    </div>
  );
}
