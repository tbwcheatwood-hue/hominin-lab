import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { Button, Field, Notice, SelectInput, TextInput } from "../../components/ui";
import { api } from "../../services/api";
import { useSession } from "../../stores/session";
import { specimenLabel } from "../../types";

function errText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function parseOptionalInt(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (!/^-?\d+$/.test(trimmed)) return Number.NaN;
  return Number.parseInt(trimmed, 10);
}

export function ResearchWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const setMessage = useSession((state) => state.setMessage);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<string[] | null>(null);
  const [refTitle, setRefTitle] = useState("");
  const [refType, setRefType] = useState("journal_article");
  const [authors, setAuthors] = useState("");
  const [year, setYear] = useState("");
  const [venue, setVenue] = useState("");
  const [doi, setDoi] = useState("");
  const [noteTitle, setNoteTitle] = useState("");
  const [body, setBody] = useState("");
  const [specimenId, setSpecimenId] = useState(data?.specimens[0]?.id ?? "");

  useEffect(() => {
    const specimens = data?.specimens ?? [];
    if (specimens.length > 0 && !specimens.some((s) => s.id === specimenId)) {
      setSpecimenId(specimens[0].id);
    }
  }, [data?.specimens, specimenId]);

  const docs = data?.references.filter((item) => results == null || results.includes(item.id)) ?? [];

  async function search() {
    try {
      const found = await api.searchReferences(query);
      setResults(found.map((item) => item.id));
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function addReference() {
    if (!refTitle.trim()) {
      setMessage("Enter a title for the bibliographic record.");
      return;
    }
    const parsedYear = parseOptionalInt(year);
    if (parsedYear != null && !Number.isFinite(parsedYear)) {
      setMessage("Year must be a whole number or left blank.");
      return;
    }
    try {
      const id = await api.saveReference({
        docType: refType,
        title: refTitle.trim(),
        authors: authors.trim() || null,
        year: parsedYear,
        venue: venue.trim() || null,
        doi: doi.trim() || null,
        url: null,
        citation: null,
        reliabilityNotes: "Entered locally as a bibliographic record. Full text is not stored unless a PDF is imported.",
      });
      if (specimenId) {
        await api.linkReference(id, specimenId);
      }
      setRefTitle("");
      setVenue("");
      setDoi("");
      await reload();
      setMessage("Bibliographic record saved locally (metadata-only).");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function addNote() {
    if (!specimenId || !body.trim()) return;
    try {
      await api.saveAnnotation({
        specimenId,
        kind: "observation",
        title: noteTitle.trim() || "Research note",
        body: body.trim(),
      });
      setBody("");
      setNoteTitle("");
      await reload();
      setMessage("Note stored locally.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function removeNote(id: string) {
    try {
      await api.deleteAnnotation(id);
      await reload();
      setMessage("Note removed.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function importPdf() {
    const parsedYear = parseOptionalInt(year);
    if (parsedYear != null && !Number.isFinite(parsedYear)) {
      setMessage("Year must be a whole number or left blank before importing a PDF.");
      return;
    }
    try {
      const picked = await open({ filters: [{ name: "PDF", extensions: ["pdf"] }] });
      if (typeof picked !== "string") return;
      const entered = window.prompt(
        "Document title. The file name is not a citation unless you keep it.",
        refTitle.trim() || "Untitled local PDF",
      );
      if (!entered?.trim()) return;
      await api.importPdf({
        sourcePath: picked,
        title: entered.trim(),
        authors: authors.trim() || null,
        year: parsedYear,
        venue: venue.trim() || null,
        doi: doi.trim() || null,
        specimenId: specimenId || null,
      });
      await reload();
      setMessage(
        "PDF copied into the research folder. Check whether text extraction succeeded before searching the body.",
      );
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function exportCsv() {
    try {
      const path = await save({
        title: "Export references CSV",
        filters: [{ name: "CSV", extensions: ["csv"] }],
      });
      if (!path) return;
      const written = await api.exportReferencesCsv(path);
      setMessage(`Wrote references CSV to ${written}.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  return (
    <div className="grid h-full grid-cols-[1fr_340px]">
      <div className="overflow-auto p-4">
        <div className="mb-3 flex gap-2">
          <TextInput
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void search();
            }}
            placeholder="Search titles and extracted text"
          />
          <Button onClick={() => void search()}>Search</Button>
          <Button
            onClick={() => {
              setQuery("");
              setResults(null);
            }}
          >
            All
          </Button>
          <Button onClick={() => void exportCsv()}>Export CSV</Button>
        </div>
        {docs.length === 0 ? <p className="text-muted">No references matched.</p> : null}
        {docs.map((doc) => (
          <article key={doc.id} className="border-b border-line py-3">
            <h2>{doc.title}</h2>
            <p className="text-muted">{[doc.authors, doc.year, doc.venue].filter(Boolean).join(" · ")}</p>
            {doc.citation ? <p className="mt-1">{doc.citation}</p> : null}
            <p className="text-muted">{doc.reliabilityNotes}</p>
            <p className="text-[11px] uppercase tracking-wide text-muted">
              Text: {doc.textStatus.replace(/_/g, " ")}
              {doc.hasFullText ? "" : " · full text not stored"}
            </p>
          </article>
        ))}
      </div>
      <aside className="space-y-3 overflow-auto border-l border-line p-3">
        <Notice>A bibliographic record is not the paper. Metadata-only entries say so.</Notice>
        <Field label="Specimen link">
          <SelectInput value={specimenId} onChange={(event) => setSpecimenId(event.target.value)}>
            {data?.specimens.map((item) => (
              <option key={item.id} value={item.id}>
                {specimenLabel(item)}
              </option>
            ))}
          </SelectInput>
        </Field>
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Bibliographic record / PDF</h3>
        <Field label="Type">
          <SelectInput value={refType} onChange={(event) => setRefType(event.target.value)}>
            <option value="journal_article">Journal article</option>
            <option value="book">Book</option>
            <option value="dataset">Dataset</option>
            <option value="museum_record">Museum record</option>
            <option value="repository">Repository</option>
            <option value="other">Other</option>
          </SelectInput>
        </Field>
        <Field label="Title">
          <TextInput value={refTitle} onChange={(event) => setRefTitle(event.target.value)} />
        </Field>
        <Field label="Authors">
          <TextInput value={authors} onChange={(event) => setAuthors(event.target.value)} />
        </Field>
        <div className="grid grid-cols-2 gap-1">
          <Field label="Year">
            <TextInput value={year} onChange={(event) => setYear(event.target.value)} />
          </Field>
          <Field label="DOI">
            <TextInput value={doi} onChange={(event) => setDoi(event.target.value)} />
          </Field>
        </div>
        <Field label="Venue">
          <TextInput value={venue} onChange={(event) => setVenue(event.target.value)} />
        </Field>
        <div className="flex flex-wrap gap-1">
          <Button onClick={() => void addReference()}>Save metadata record</Button>
          <Button onClick={() => void importPdf()}>Import PDF</Button>
        </div>
        <h3 className="border-t border-line pt-2 text-[11px] uppercase tracking-wide text-muted">Observation</h3>
        <TextInput value={noteTitle} onChange={(event) => setNoteTitle(event.target.value)} placeholder="Note title" />
        <textarea
          className="h-24 w-full border border-line bg-canvas p-2"
          value={body}
          onChange={(event) => setBody(event.target.value)}
          placeholder="Observation text"
        />
        <Button onClick={() => void addNote()} disabled={!body.trim()}>
          Save note
        </Button>
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Notes</h3>
        {data?.specimens.flatMap((specimen) =>
          specimen.annotations.map((note) => (
            <div key={note.id} className="flex items-start justify-between gap-2 border-b border-line pb-1">
              <p className="min-w-0 break-words">
                <span className="text-muted">{specimenLabel(specimen)}: </span>
                {note.title} — {note.body}
              </p>
              <Button onClick={() => void removeNote(note.id)}>×</Button>
            </div>
          )),
        )}
      </aside>
    </div>
  );
}
