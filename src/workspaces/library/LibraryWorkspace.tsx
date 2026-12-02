import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useMemo, useState } from "react";
import { Button, Field, Notice, TextInput } from "../../components/ui";
import { api } from "../../services/api";
import { useSession } from "../../stores/session";
import { specimenLabel, type InspectReport } from "../../types";

export function LibraryWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const select = useSession((state) => state.select);
  const setWorkspace = useSession((state) => state.setWorkspace);
  const setMessage = useSession((state) => state.setMessage);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState("");
  const [report, setReport] = useState<InspectReport | null>(null);
  const [path, setPath] = useState("");
  const [taxon, setTaxon] = useState("");
  const [code, setCode] = useState("");
  const [type, setType] = useState("cranium");
  const [scale, setScale] = useState("1");
  const [unidentified, setUnidentified] = useState(false);
  const [repository, setRepository] = useState("");
  const [creator, setCreator] = useState("");
  const [sourceUrl, setSourceUrl] = useState("");
  const [reconstruction, setReconstruction] = useState("unspecified");
  const [duplicate, setDuplicate] = useState(false);

  useEffect(() => {
    const onDrop = (event: Event) => {
      const paths = (event as CustomEvent<string[]>).detail;
      const mesh = paths.find((item) => /\.(glb|gltf|stl|obj|drc)$/i.test(item));
      if (mesh) void inspect(mesh);
    };
    window.addEventListener("hominin-drop", onDrop);
    return () => window.removeEventListener("hominin-drop", onDrop);
  }, []);

  const visible = useMemo(() => {
    return (data?.specimens ?? []).filter((item) => {
      const haystack = `${item.taxon} ${item.specimenCode ?? ""} ${item.commonName ?? ""} ${item.tags.join(" ")}`.toLowerCase();
      if (query && !haystack.includes(query.toLowerCase())) return false;
      if (kind && item.specimenType !== kind) return false;
      return true;
    });
  }, [data, query, kind]);

  async function inspect(nextPath: string) {
    setPath(nextPath);
    setDuplicate(false);
    const result = await api.inspectMesh(nextPath);
    setReport(result);
    const sidecar = result.sidecar;
    if (sidecar && typeof sidecar.taxon === "string") setTaxon(sidecar.taxon);
    if (sidecar && typeof sidecar.specimen_code === "string") setCode(sidecar.specimen_code);
  }

  async function browse() {
    const picked = await open({
      multiple: false,
      filters: [{ name: "Specimen", extensions: ["glb", "gltf", "stl", "obj", "drc", "json"] }],
    });
    if (typeof picked === "string") {
      if (picked.endsWith(".json")) setMessage("JSON is metadata. Choose the mesh, and drop the JSON beside it.");
      else await inspect(picked);
    }
  }

  async function commit() {
    if (!path || !report || report.errors.length > 0) return;
    const outcome = await api.importSpecimen({
      sourcePath: path,
      taxon,
      specimenCode: code || null,
      specimenType: type,
      scaleMm: Number(scale),
      ageMinMa: null,
      ageMaxMa: null,
      ageBasis: "unknown",
      ageNotes: null,
      commonName: null,
      licenseName: null,
      attribution: null,
      sourceUrl: sourceUrl || null,
      repository: repository || null,
      originalCreator: creator || null,
      reconstructionStatus: reconstruction,
      redistributionAllowed: false,
      verificationStatus: "user_imported_unverified",
      morphologyJson: null,
      acknowledgeDuplicate: duplicate,
      unidentified,
    });
    if (outcome.status === "duplicate") {
      setDuplicate(true);
      setMessage("An identical file is already archived. Import again to keep a second copy. The original was not replaced.");
      return;
    }
    if (outcome.status === "invalid") {
      setReport(outcome.report);
      return;
    }
    await reload();
    if (outcome.specimenId) {
      await select(outcome.specimenId);
      setWorkspace("laboratory");
    }
    setMessage("Original file archived. It is available in the laboratory.");
    setReport(null);
    setPath("");
  }

  return (
    <div className="grid h-full grid-cols-[1fr_340px]">
      <div className="overflow-auto">
        <div className="flex gap-2 border-b border-line p-3">
          <TextInput value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search taxon, code, tag" />
          <select className="border border-line bg-canvas px-2" value={kind} onChange={(event) => setKind(event.target.value)}>
            <option value="">All types</option>
            <option value="cranium">Cranium</option>
            <option value="partial_skeleton">Partial skeleton</option>
            <option value="mandible">Mandible</option>
          </select>
        </div>
        {visible.map((item) => (
          <article key={item.id} className="border-b border-line px-3 py-2">
            <button className="block text-left" onClick={() => void select(item.id).then(() => setWorkspace("laboratory"))}>
              <span className="taxon">{item.taxon}</span>
              <span className="block text-muted">{specimenLabel(item)} · {item.specimenType}</span>
            </button>
            <div className="mt-1 flex flex-wrap items-center gap-1">
              <Button onClick={() => void api.setFavorite(item.id, !item.favorite).then(() => reload())}>{item.favorite ? "Unfavorite" : "Favorite"}</Button>
              {item.tags.map((tag) => <span key={tag} className="border border-line px-1 text-muted">{tag}</span>)}
              <Button onClick={() => {
                const tag = window.prompt("Tag");
                if (!tag) return;
                void api.setTags(item.id, [...item.tags, tag]).then(() => reload());
              }}>Add tag</Button>
              {item.meshes.length > 1 ? (
                <select className="border border-line bg-canvas px-1" value={item.meshes.find((mesh) => mesh.active)?.id ?? ""} onChange={(event) => void api.setActiveMesh(item.id, event.target.value).then(() => reload())}>
                  {item.meshes.map((mesh) => <option key={mesh.id} value={mesh.id}>{mesh.label} · {mesh.role}</option>)}
                </select>
              ) : <span className="text-muted">{item.meshes[0]?.role ?? "no mesh"}</span>}
              {item.bundled ? <span className="text-muted">Catalog record</span> : (
                <Button variant="danger" onClick={() => {
                  if (window.confirm("Remove this imported specimen and its archived copy from the library?")) {
                    void api.deleteSpecimen(item.id).then(() => reload());
                  }
                }}>Delete import</Button>
              )}
            </div>
          </article>
        ))}
      </div>
      <aside className="space-y-3 overflow-auto border-l border-line p-3">
        <Button onClick={() => void browse()}>Open specimen…</Button>
        <p className="text-muted">Or drop a mesh onto the window. A sidecar JSON with the same purpose can be read during inspection.</p>
        {report ? (
          <div className="space-y-2 border border-line p-2">
            <p>{report.format} · {report.vertexCount} vertices · {report.faceCount} faces</p>
            {report.errors.map((item) => <p key={item} className="text-danger">{item}</p>)}
            {report.warnings.map((item) => <p key={item} className="text-warn">{item}</p>)}
            <Field label="Taxon"><TextInput value={taxon} onChange={(event) => setTaxon(event.target.value)} /></Field>
            <Field label="Specimen code"><TextInput value={code} onChange={(event) => setCode(event.target.value)} /></Field>
            <Field label="Type"><TextInput value={type} onChange={(event) => setType(event.target.value)} /></Field>
            <Field label="Units to millimeters"><TextInput value={scale} onChange={(event) => setScale(event.target.value)} /></Field>
            <Field label="Repository"><TextInput value={repository} onChange={(event) => setRepository(event.target.value)} placeholder="MorphoSource, museum, or leave blank" /></Field>
            <Field label="Creator or institution"><TextInput value={creator} onChange={(event) => setCreator(event.target.value)} /></Field>
            <Field label="Source URL"><TextInput value={sourceUrl} onChange={(event) => setSourceUrl(event.target.value)} /></Field>
            <Field label="What this file is">
              <select className="w-full border border-line bg-canvas px-2 py-1" value={reconstruction} onChange={(event) => setReconstruction(event.target.value)}>
                <option value="unspecified">Not declared</option>
                <option value="original_scan">Original scan, as declared by the importer</option>
                <option value="repaired_scan">Digitally repaired scan</option>
                <option value="mirrored_reconstruction">Mirrored reconstruction</option>
                <option value="composite_reconstruction">Composite reconstruction</option>
                <option value="reference_model">Reference model</option>
                <option value="schematic_illustration">Illustration, not a scan</option>
              </select>
            </Field>
            <label className="flex gap-2"><input type="checkbox" checked={unidentified} onChange={(event) => setUnidentified(event.target.checked)} /> Save as unidentified</label>
            <Button onClick={() => void commit()} disabled={report.errors.length > 0}>{duplicate ? "Import duplicate copy" : "Archive original and register"}</Button>
          </div>
        ) : <Notice>Import copies the file into the application data directory. It does not modify the source.</Notice>}
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Import history</h3>
        {data?.imports.map((item) => (
          <p key={item.id} className="text-muted">{item.status}: {item.sourceName} {item.message ?? ""}</p>
        ))}
      </aside>
    </div>
  );
}
