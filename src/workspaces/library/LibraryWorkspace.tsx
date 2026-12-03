import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useState } from "react";
import { Button, Field, Notice, SelectInput, TextInput } from "../../components/ui";
import { api } from "../../services/api";
import { useSession } from "../../stores/session";
import { specimenLabel, type InspectReport } from "../../types";

function errText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function LibraryWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const select = useSession((state) => state.select);
  const setWorkspace = useSession((state) => state.setWorkspace);
  const setMessage = useSession((state) => state.setMessage);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState("");
  const [collectionFilter, setCollectionFilter] = useState("");
  const [report, setReport] = useState<InspectReport | null>(null);
  const [path, setPath] = useState("");
  const [sidecarPath, setSidecarPath] = useState<string | null>(null);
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

  const inspect = useCallback(
    async (nextPath: string, nextSidecar?: string) => {
      try {
        setPath(nextPath);
        setSidecarPath(nextSidecar ?? null);
        setDuplicate(false);
        const result = await api.inspectMesh(nextPath, nextSidecar);
        setReport(result);
        setTaxon("");
        setCode("");
        setType("cranium");
        setScale("1");
        setUnidentified(false);
        setRepository("");
        setCreator("");
        setSourceUrl("");
        setReconstruction("unspecified");
        const sidecar = result.sidecar;
        if (sidecar) {
          if (typeof sidecar.taxon === "string") setTaxon(sidecar.taxon);
          if (typeof sidecar.specimen_code === "string") setCode(sidecar.specimen_code);
          if (typeof sidecar.specimen_type === "string") setType(sidecar.specimen_type);
          if (typeof sidecar.scale_mm === "number" && Number.isFinite(sidecar.scale_mm)) {
            setScale(String(sidecar.scale_mm));
          }
          if (typeof sidecar.repository === "string") setRepository(sidecar.repository);
          if (typeof sidecar.original_creator === "string") setCreator(sidecar.original_creator);
          if (typeof sidecar.source_url === "string") setSourceUrl(sidecar.source_url);
        }
      } catch (error) {
        setReport(null);
        setMessage(errText(error));
      }
    },
    [setMessage],
  );

  useEffect(() => {
    const onDrop = (event: Event) => {
      const paths = (event as CustomEvent<string[]>).detail;
      const mesh = paths.find((item) => /\.(glb|gltf|stl|obj|drc)$/i.test(item));
      const json = paths.find((item) => /\.json$/i.test(item));
      if (mesh) void inspect(mesh, json);
      else if (json && path) void inspect(path, json);
      else if (json) setMessage("JSON is sidecar metadata. Drop a mesh file together with the JSON, or open a mesh first.");
    };
    window.addEventListener("hominin-drop", onDrop);
    return () => window.removeEventListener("hominin-drop", onDrop);
  }, [inspect, path, setMessage]);

  const activeCollection = data?.collections.find((c) => c.id === collectionFilter) ?? null;

  const visible = useMemo(() => {
    return (data?.specimens ?? []).filter((item) => {
      const haystack = `${item.taxon} ${item.specimenCode ?? ""} ${item.commonName ?? ""} ${item.tags.join(" ")}`.toLowerCase();
      if (query && !haystack.includes(query.toLowerCase())) return false;
      if (kind && item.specimenType !== kind) return false;
      if (activeCollection && !activeCollection.specimenIds.includes(item.id)) return false;
      return true;
    });
  }, [data, query, kind, activeCollection]);

  async function browse() {
    try {
      const picked = await open({
        multiple: false,
        filters: [{ name: "Specimen", extensions: ["glb", "gltf", "stl", "obj", "drc", "json"] }],
      });
      if (typeof picked === "string") {
        if (picked.toLowerCase().endsWith(".json")) {
          if (path) await inspect(path, picked);
          else setMessage("JSON is metadata. Choose the mesh first, then attach the sidecar JSON.");
        } else {
          await inspect(picked);
        }
      }
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function attachSidecar() {
    if (!path) return;
    try {
      const picked = await open({
        multiple: false,
        filters: [{ name: "Sidecar JSON", extensions: ["json"] }],
      });
      if (typeof picked === "string") {
        await inspect(path, picked);
        setMessage("Loaded sidecar JSON metadata.");
      }
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function commit() {
    if (!path || !report || report.errors.length > 0) return;
    const parsedScale = Number(scale);
    if (!Number.isFinite(parsedScale) || parsedScale <= 0) {
      setMessage("Units to millimeters must be a positive number.");
      return;
    }
    try {
      const outcome = await api.importSpecimen({
        sourcePath: path,
        taxon,
        specimenCode: code || null,
        specimenType: type,
        scaleMm: parsedScale,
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
        setMessage(
          "An identical file is already archived. Import again to keep a second copy. The original was not replaced.",
        );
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
      setSidecarPath(null);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function createCollection() {
    const colName = window.prompt("New collection name");
    if (!colName?.trim()) return;
    try {
      await api.saveCollection(colName.trim());
      await reload();
      setMessage(`Created collection "${colName.trim()}".`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  return (
    <div className="grid h-full grid-cols-[1fr_340px]">
      <div className="overflow-auto">
        <div className="flex flex-wrap gap-2 border-b border-line p-3">
          <TextInput
            className="min-w-44 flex-1"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search taxon, code, tag"
          />
          <select
            className="border border-line bg-canvas px-2 py-1"
            value={kind}
            onChange={(event) => setKind(event.target.value)}
          >
            <option value="">All types</option>
            <option value="cranium">Cranium</option>
            <option value="partial_skeleton">Partial skeleton</option>
            <option value="mandible">Mandible</option>
          </select>
          <select
            className="border border-line bg-canvas px-2 py-1"
            value={collectionFilter}
            onChange={(event) => setCollectionFilter(event.target.value)}
          >
            <option value="">All collections</option>
            {data?.collections.map((col) => (
              <option key={col.id} value={col.id}>
                {col.name} ({col.specimenIds.length})
              </option>
            ))}
          </select>
          <Button onClick={() => void createCollection()}>New collection</Button>
        </div>
        {visible.map((item) => (
          <article key={item.id} className="border-b border-line px-3 py-2">
            <button
              className="block text-left"
              onClick={() => void select(item.id).then(() => setWorkspace("laboratory"))}
            >
              <span className="taxon">{item.taxon}</span>
              <span className="block text-muted">
                {specimenLabel(item)} · {item.specimenType}
              </span>
            </button>
            <div className="mt-1 flex flex-wrap items-center gap-1">
              <Button
                onClick={() =>
                  void api
                    .setFavorite(item.id, !item.favorite)
                    .then(() => reload())
                    .catch((error: unknown) => setMessage(errText(error)))
                }
              >
                {item.favorite ? "Unfavorite" : "Favorite"}
              </Button>
              {item.tags.map((tag) => (
                <button
                  key={tag}
                  title="Remove tag"
                  className="border border-line px-1 text-muted hover:text-ink"
                  onClick={() =>
                    void api
                      .setTags(
                        item.id,
                        item.tags.filter((t) => t !== tag),
                      )
                      .then(() => reload())
                      .catch((error: unknown) => setMessage(errText(error)))
                  }
                >
                  {tag} ×
                </button>
              ))}
              <Button
                onClick={() => {
                  const tag = window.prompt("Tag");
                  if (!tag?.trim()) return;
                  void api
                    .setTags(item.id, [...item.tags, tag.trim()])
                    .then(() => reload())
                    .catch((error: unknown) => setMessage(errText(error)));
                }}
              >
                Add tag
              </Button>
              {(data?.collections ?? []).length > 0 ? (
                <select
                  className="border border-line bg-canvas px-1 py-0.5 text-muted"
                  value=""
                  onChange={(event) => {
                    const colId = event.target.value;
                    if (!colId) return;
                    const col = data?.collections.find((c) => c.id === colId);
                    const member = col?.specimenIds.includes(item.id) ?? false;
                    void api
                      .setCollectionMember(colId, item.id, !member)
                      .then(() => reload())
                      .catch((error: unknown) => setMessage(errText(error)));
                  }}
                >
                  <option value="">Collections…</option>
                  {data?.collections.map((col) => (
                    <option key={col.id} value={col.id}>
                      {col.specimenIds.includes(item.id) ? "✓ " : "+ "}
                      {col.name}
                    </option>
                  ))}
                </select>
              ) : null}
              {item.meshes.length > 1 ? (
                <select
                  className="border border-line bg-canvas px-1"
                  value={item.meshes.find((mesh) => mesh.active)?.id ?? ""}
                  onChange={(event) =>
                    void api
                      .setActiveMesh(item.id, event.target.value)
                      .then(() => reload())
                      .catch((error: unknown) => setMessage(errText(error)))
                  }
                >
                  {item.meshes.map((mesh) => (
                    <option key={mesh.id} value={mesh.id}>
                      {mesh.label} · {mesh.role}
                    </option>
                  ))}
                </select>
              ) : (
                <span className="text-muted">
                  {item.meshes[0]?.role ?? "no mesh"}
                  {item.meshes[0]?.reconstructionStatus &&
                  item.meshes[0].reconstructionStatus !== item.meshes[0].role
                    ? ` · ${item.meshes[0].reconstructionStatus.replace(/_/g, " ")}`
                    : ""}
                </span>
              )}
              {item.bundled ? (
                <span className="text-muted">Catalog record</span>
              ) : (
                <Button
                  variant="danger"
                  onClick={() => {
                    if (window.confirm("Remove this imported specimen and its archived copy from the library?")) {
                      void api
                        .deleteSpecimen(item.id)
                        .then(() => reload())
                        .catch((error: unknown) => setMessage(errText(error)));
                    }
                  }}
                >
                  Delete import
                </Button>
              )}
            </div>
          </article>
        ))}
      </div>
      <aside className="space-y-3 overflow-auto border-l border-line p-3">
        <Button onClick={() => void browse()}>Open specimen…</Button>
        <p className="text-muted">
          Or drop a mesh onto the window. A sidecar JSON can be dropped with the mesh or attached during inspection.
        </p>
        {report ? (
          <div className="space-y-2 border border-line p-2">
            <div className="flex items-center justify-between gap-2">
              <p>
                {report.format} · {report.vertexCount} vertices · {report.faceCount} faces
              </p>
              <Button
                onClick={() => {
                  setReport(null);
                  setPath("");
                  setSidecarPath(null);
                  setDuplicate(false);
                }}
              >
                Cancel
              </Button>
            </div>
            <div className="flex items-center gap-2">
              <Button onClick={() => void attachSidecar()}>
                {sidecarPath ? "Replace sidecar JSON" : "Attach sidecar JSON"}
              </Button>
              {sidecarPath ? <span className="truncate text-muted">Sidecar loaded</span> : null}
            </div>
            {report.errors.map((item) => (
              <p key={item} className="text-danger">
                {item}
              </p>
            ))}
            {report.warnings.map((item) => (
              <p key={item} className="text-warn">
                {item}
              </p>
            ))}
            <Field label="Taxon">
              <TextInput value={taxon} onChange={(event) => setTaxon(event.target.value)} />
            </Field>
            <Field label="Specimen code">
              <TextInput value={code} onChange={(event) => setCode(event.target.value)} />
            </Field>
            <Field label="Type">
              <TextInput value={type} onChange={(event) => setType(event.target.value)} />
            </Field>
            <Field label="Units to millimeters">
              <TextInput value={scale} onChange={(event) => setScale(event.target.value)} />
            </Field>
            <Field label="Repository">
              <TextInput
                value={repository}
                onChange={(event) => setRepository(event.target.value)}
                placeholder="MorphoSource, museum, or leave blank"
              />
            </Field>
            <Field label="Creator or institution">
              <TextInput value={creator} onChange={(event) => setCreator(event.target.value)} />
            </Field>
            <Field label="Source URL">
              <TextInput value={sourceUrl} onChange={(event) => setSourceUrl(event.target.value)} />
            </Field>
            <Field label="What this file is">
              <SelectInput value={reconstruction} onChange={(event) => setReconstruction(event.target.value)}>
                <option value="unspecified">Not declared</option>
                <option value="original_scan">Original scan, as declared by the importer</option>
                <option value="repaired_scan">Digitally repaired scan</option>
                <option value="mirrored_reconstruction">Mirrored reconstruction</option>
                <option value="composite_reconstruction">Composite reconstruction</option>
                <option value="reference_model">Reference model</option>
                <option value="schematic_illustration">Illustration, not a scan</option>
              </SelectInput>
            </Field>
            <label className="flex gap-2">
              <input
                type="checkbox"
                checked={unidentified}
                onChange={(event) => setUnidentified(event.target.checked)}
              />
              Save as unidentified
            </label>
            <Button onClick={() => void commit()} disabled={report.errors.length > 0}>
              {duplicate ? "Import duplicate copy" : "Archive original and register"}
            </Button>
          </div>
        ) : (
          <Notice>Import copies the file into the application data directory. It does not modify the source.</Notice>
        )}
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Import history</h3>
        {data?.imports.map((item) => (
          <p key={item.id} className="text-muted">
            {item.status}: {item.sourceName} {item.message ?? ""}
          </p>
        ))}
      </aside>
    </div>
  );
}
