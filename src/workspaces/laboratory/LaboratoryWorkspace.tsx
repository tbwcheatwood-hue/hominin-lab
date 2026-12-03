import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { FactList } from "../../components/facts";
import { Button, Field, Notice, SelectInput, TextInput } from "../../components/ui";
import { SpecimenCanvas, type ViewerHandle } from "../../components/viewer/SpecimenCanvas";
import { resolveDpr } from "../../engine/gpu";
import { NAMED_MEASUREMENTS, availableNamed } from "../../engine/measurements";
import { bytesToBase64 } from "../../engine/meshio";
import { api, assetUrl } from "../../services/api";
import { useSession, useSpecimen } from "../../stores/session";
import { activeMesh, specimenLabel, type RenderMode, type Specimen } from "../../types";

const MODES: RenderMode[] = ["surface", "bone", "original", "wireframe", "xray", "solid", "normals", "vertex", "section"];

function errText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function LaboratoryWorkspace() {
  const data = useSession((state) => state.data);
  const specimen = useSpecimen();
  const replaceSpecimen = useSession((state) => state.replaceSpecimen);
  const reload = useSession((state) => state.reload);
  const select = useSession((state) => state.select);
  const setMessage = useSession((state) => state.setMessage);
  const viewer = useRef<ViewerHandle>(null);
  const [mode, setMode] = useState<RenderMode>("bone");
  const [view, setView] = useState("oblique");
  const [viewSeq, setViewSeq] = useState(0);
  const [lighting, setLighting] = useState<"studio" | "raking" | "neutral">("studio");
  const [color, setColor] = useState("#cbbfaa");
  const [opacity, setOpacity] = useState(1);
  const [roughness, setRoughness] = useState(0.82);
  const [exposure, setExposure] = useState(1);
  const [clipAxis, setClipAxis] = useState<"x" | "y" | "z">("x");
  const [clip, setClip] = useState(0);
  const [clipRange, setClipRange] = useState<[number, number]>([-140, 140]);
  const [showLandmarks, setShowLandmarks] = useState(true);
  const [showLabels, setShowLabels] = useState(true);
  const [tool, setTool] = useState<"none" | "distance" | "angle" | "polyline" | "landmark" | "note">("none");
  const [points, setPoints] = useState<[number, number, number][]>([]);
  const [landmarkName, setLandmarkName] = useState("glabella");
  const [side, setSide] = useState("midline");
  const [decimateCell, setDecimateCell] = useState("2");
  const [editingMeta, setEditingMeta] = useState(false);

  const mesh = activeMesh(specimen);
  const dpr = resolveDpr(data?.settings);
  const definition = data?.landmarkDefinitions.find((item) => item.name === landmarkName);

  useEffect(() => {
    setPoints([]);
    setEditingMeta(false);
  }, [specimen?.id]);

  function chooseView(next: string) {
    setView(next);
    setViewSeq((v) => v + 1);
  }

  function updateClipRangeFromBounds(bounds: { min: [number, number, number]; max: [number, number, number] } | null, axis = clipAxis) {
    if (!bounds) return;
    const idx = axis === "x" ? 0 : axis === "y" ? 1 : 2;
    const lo = Math.floor(Math.min(-Math.abs(bounds.max[idx]), -Math.abs(bounds.min[idx])) - 5);
    const hi = Math.ceil(Math.max(Math.abs(bounds.max[idx]), Math.abs(bounds.min[idx])) + 5);
    if (Number.isFinite(lo) && Number.isFinite(hi) && hi > lo) {
      setClipRange([lo, hi]);
      setClip((current) => Math.max(lo, Math.min(hi, current)));
    }
  }

  async function onPick(point: [number, number, number]) {
    if (!specimen || !mesh) return;
    try {
      if (tool === "note") {
        const body = window.prompt("Observation at this surface point");
        if (!body?.trim()) return;
        await api.saveAnnotation({
          specimenId: specimen.id,
          kind: "surface",
          title: "Surface note",
          body: body.trim(),
          position: point,
        });
        replaceSpecimen(await api.getSpecimen(specimen.id));
        setMessage("Surface note saved. It is a user observation, not a measurement.");
        return;
      }
      if (tool === "landmark") {
        const updated = await api.upsertLandmark({
          specimenId: specimen.id,
          meshId: mesh.id,
          name: landmarkName,
          side: definition?.bilateral ? side : "midline",
          x: point[0],
          y: point[1],
          z: point[2],
          confidence: "unspecified",
          referenceNote: "Placed manually in the laboratory.",
        });
        replaceSpecimen(updated);
        setMessage(`Placed ${landmarkName}. The coordinate is a manual placement, not an automatic landmark.`);
        return;
      }
      const next = [...points, point];
      const needed = tool === "distance" ? 2 : tool === "angle" ? 3 : tool === "polyline" ? 0 : 99;
      if (tool === "polyline") {
        setPoints(next);
        setMessage(`Polyline: ${next.length} point(s) picked.`);
        return;
      }
      if (next.length < needed) {
        setPoints(next);
        setMessage(`${tool === "distance" ? "Distance" : "Angle"}: ${next.length}/${needed} points picked.`);
        return;
      }
      const saved = await api.createMeasurement({
        specimenId: specimen.id,
        kind: tool === "distance" ? "linear" : "angle",
        name: tool === "distance" ? "Point-to-point distance" : "Three-point angle",
        unit: tool === "distance" ? "mm" : "deg",
        points: next,
        basis: "direct_3d",
        notes: "Computed from picked surface points in the current view coordinates.",
      });
      const updated = await api.getSpecimen(specimen.id);
      replaceSpecimen(updated);
      setPoints([]);
      setMessage(`${saved.name}: ${saved.value?.toFixed(2)} ${saved.unit}`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function saveNamed(id: string) {
    if (!specimen) return;
    const def = NAMED_MEASUREMENTS.find((item) => item.id === id);
    if (!def) return;
    const from = specimen.landmarks.find((item) => item.name === def.from[0] && item.side === def.from[1]);
    const to = specimen.landmarks.find((item) => item.name === def.to[0] && item.side === def.to[1]);
    if (from?.x == null || from.y == null || from.z == null || to?.x == null || to.y == null || to.z == null) return;
    try {
      await api.createMeasurement({
        specimenId: specimen.id,
        kind: "named",
        name: def.name,
        unit: "mm",
        points: [
          [from.x, from.y, from.z],
          [to.x, to.y, to.z],
        ],
        basis: "named_chord",
        notes: def.note,
      });
      replaceSpecimen(await api.getSpecimen(specimen.id));
      setMessage(`Saved named chord: ${def.name}.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function finishPolyline() {
    if (!specimen || points.length < 2) return;
    try {
      const saved = await api.createMeasurement({
        specimenId: specimen.id,
        kind: "polyline",
        name: "Surface polyline",
        unit: "mm",
        points,
        basis: "polyline_not_geodesic",
        notes: "Sum of straight segments on picked points. This is not a geodesic.",
      });
      replaceSpecimen(await api.getSpecimen(specimen.id));
      setPoints([]);
      setMessage(`Saved surface polyline: ${saved.value?.toFixed(2)} mm.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function exportStl() {
    if (!mesh || !viewer.current) return;
    try {
      const bytes = viewer.current.exportStl(mesh.id);
      if (!bytes) {
        setMessage("Wait for the mesh to finish loading before exporting.");
        return;
      }
      const path = await save({ title: "Export STL", filters: [{ name: "STL", extensions: ["stl"] }] });
      if (!path) return;
      const modified = mesh.scaleMm !== 1;
      if (modified && !window.confirm("This STL includes the specimen scale. It is not the archived original. Continue?")) {
        return;
      }
      await api.writeExportBytes({
        path,
        bytesBase64: bytesToBase64(bytes),
        modified,
        confirmed: true,
      });
      setMessage(modified ? "Exported a scaled STL. The archived file was not overwritten." : "Exported an STL copy.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function exportArchivedCopy() {
    if (!mesh) return;
    try {
      const ext = mesh.format || "glb";
      const path = await save({
        title: "Export archived original copy",
        filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
      });
      if (!path) return;
      const written = await api.exportMeshCopy(mesh.id, path);
      setMessage(`Exported unmodified archived copy to ${written}.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function saveDecimatedCopy() {
    if (!specimen || !mesh || !viewer.current) return;
    const cell = Number(decimateCell);
    if (!Number.isFinite(cell) || cell <= 0) {
      setMessage("Decimation cell size must be a positive number in millimeters.");
      return;
    }
    try {
      const result = viewer.current.decimateStl(mesh.id, cell);
      if (!result) {
        setMessage("Decimation cell is too large or mesh is still loading.");
        return;
      }
      await api.saveProcessedMesh({
        specimenId: specimen.id,
        format: "stl",
        label: `Cluster decimated (${cell} mm · ${result.faces} faces)`,
        bytesBase64: bytesToBase64(result.bytes),
        makeActive: false,
        scaleMm: 1,
      });
      replaceSpecimen(await api.getSpecimen(specimen.id));
      setMessage(`Saved decimated working copy (${result.vertices} verts, ${result.faces} faces). Original archived mesh was not modified.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function exportTable(kind: "measurements" | "landmarks" | "json" | "pdf") {
    if (!specimen) return;
    try {
      const extension = kind === "json" ? "json" : kind === "pdf" ? "pdf" : "csv";
      const path = await save({
        title: "Export",
        filters: [{ name: extension.toUpperCase(), extensions: [extension] }],
      });
      if (!path) return;
      if (kind === "measurements") await api.exportMeasurementsCsv(specimen.id, path);
      if (kind === "landmarks") await api.exportLandmarksCsv(specimen.id, path);
      if (kind === "json") await api.exportSpecimenJson(specimen.id, path);
      if (kind === "pdf") await api.exportReportPdf(specimen.id, path);
      setMessage(`Wrote ${path}. Original specimen files were not changed.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function thumbnail() {
    if (!specimen || !viewer.current) return;
    try {
      const url = viewer.current.snapshot();
      if (!url) return;
      await api.saveThumbnail(specimen.id, url.split(",")[1] ?? "");
      replaceSpecimen(await api.getSpecimen(specimen.id));
      setMessage("Thumbnail saved from the current view.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function removeLandmark(landmarkId: string) {
    if (!specimen) return;
    try {
      const updated = await api.deleteLandmark(landmarkId, specimen.id);
      replaceSpecimen(updated);
      setMessage("Removed landmark.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function removeMeasurement(measurementId: string) {
    if (!specimen) return;
    try {
      await api.deleteMeasurement(measurementId);
      replaceSpecimen(await api.getSpecimen(specimen.id));
      setMessage("Removed measurement.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function removeNote(noteId: string) {
    if (!specimen) return;
    try {
      await api.deleteAnnotation(noteId);
      replaceSpecimen(await api.getSpecimen(specimen.id));
      setMessage("Removed note.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function switchMeshVersion(meshId: string) {
    if (!specimen) return;
    try {
      await api.setActiveMesh(specimen.id, meshId);
      replaceSpecimen(await api.getSpecimen(specimen.id));
      setMessage("Switched active mesh version. Archived original remains intact.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  const placedLandmarks = (specimen?.landmarks ?? []).filter(
    (item) => item.x != null && item.y != null && item.z != null,
  );

  return (
    <div className="grid h-full grid-cols-[240px_1fr_320px]">
      <aside className="space-y-3 overflow-auto border-r border-line p-3">
        <Field label="Specimen">
          <SelectInput value={specimen?.id ?? ""} onChange={(event) => void select(event.target.value)}>
            {data?.specimens.map((item) => (
              <option key={item.id} value={item.id}>
                {specimenLabel(item)}
              </option>
            ))}
          </SelectInput>
        </Field>
        {specimen && specimen.meshes.length > 1 ? (
          <Field label="Mesh version">
            <SelectInput value={mesh?.id ?? ""} onChange={(event) => void switchMeshVersion(event.target.value)}>
              {specimen.meshes.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.label} ({item.role})
                </option>
              ))}
            </SelectInput>
          </Field>
        ) : null}
        <Field label="Render">
          <SelectInput value={mode} onChange={(event) => setMode(event.target.value as RenderMode)}>
            {MODES.map((item) => (
              <option key={item}>{item}</option>
            ))}
          </SelectInput>
        </Field>
        <Field label="Light">
          <SelectInput value={lighting} onChange={(event) => setLighting(event.target.value as typeof lighting)}>
            <option value="studio">Studio</option>
            <option value="raking">Raking</option>
            <option value="neutral">Neutral</option>
          </SelectInput>
        </Field>
        <Field label="Color">
          <input type="color" value={color} onChange={(event) => setColor(event.target.value)} />
        </Field>
        <Field label={`Opacity (${opacity.toFixed(2)})`}>
          <input
            type="range"
            min="0.15"
            max="1"
            step="0.01"
            value={opacity}
            onChange={(event) => setOpacity(Number(event.target.value))}
          />
        </Field>
        <Field label={`Roughness (${roughness.toFixed(2)})`}>
          <input
            type="range"
            min="0.05"
            max="1"
            step="0.01"
            value={roughness}
            onChange={(event) => setRoughness(Number(event.target.value))}
          />
        </Field>
        <Field label={`Exposure (${exposure.toFixed(2)})`}>
          <input
            type="range"
            min="0.4"
            max="2"
            step="0.01"
            value={exposure}
            onChange={(event) => setExposure(Number(event.target.value))}
          />
        </Field>
        {mode === "section" ? (
          <>
            <Field label="Section plane">
              <SelectInput
                value={clipAxis}
                onChange={(event) => {
                  const nextAxis = event.target.value as "x" | "y" | "z";
                  setClipAxis(nextAxis);
                  if (mesh && viewer.current) {
                    updateClipRangeFromBounds(viewer.current.bounds(mesh.id), nextAxis);
                  }
                }}
              >
                <option value="x">Sagittal (X)</option>
                <option value="y">Transverse (Y)</option>
                <option value="z">Coronal (Z)</option>
              </SelectInput>
            </Field>
            <Field label={`Section offset (${clip} mm)`}>
              <input
                type="range"
                min={clipRange[0]}
                max={clipRange[1]}
                step="1"
                value={clip}
                onChange={(event) => setClip(Number(event.target.value))}
              />
            </Field>
          </>
        ) : null}
        <div className="flex flex-wrap gap-1">
          {["front", "rear", "left", "right", "superior", "inferior", "oblique"].map((item) => (
            <Button key={item} variant={view === item ? "solid" : "ghost"} onClick={() => chooseView(item)}>
              {item}
            </Button>
          ))}
        </div>
        {mesh ? (
          <div className="space-y-1 border-t border-line pt-2">
            <Field label="Working-copy cell (mm)">
              <TextInput value={decimateCell} onChange={(event) => setDecimateCell(event.target.value)} />
            </Field>
            <Button onClick={() => void saveDecimatedCopy()}>Save decimated working copy</Button>
          </div>
        ) : null}
        <div className="flex flex-col gap-1 border-t border-line pt-2">
          <Button onClick={() => void exportArchivedCopy()} disabled={!mesh}>Export archived copy</Button>
          <Button onClick={() => void exportStl()} disabled={!mesh}>Export current STL</Button>
          <Button onClick={() => void exportTable("measurements")} disabled={!specimen}>Measurements CSV</Button>
          <Button onClick={() => void exportTable("landmarks")} disabled={!specimen}>Landmarks CSV</Button>
          <Button onClick={() => void exportTable("json")} disabled={!specimen}>Metadata JSON</Button>
          <Button onClick={() => void exportTable("pdf")} disabled={!specimen}>Report PDF</Button>
          <Button onClick={() => void thumbnail()} disabled={!mesh}>Save thumbnail</Button>
        </div>
      </aside>
      <div className="relative min-w-0">
        {mesh ? (
          <SpecimenCanvas
            ref={viewer}
            meshes={[
              {
                key: mesh.id,
                url: assetUrl(mesh.absolutePath),
                format: mesh.format,
                scaleMm: mesh.scaleMm,
                color,
                opacity,
                mode,
                visible: true,
                matrix: null,
                roughness,
                metalness: 0,
              },
            ]}
            landmarks={[
              ...(showLandmarks
                ? placedLandmarks.map((item) => ({
                    id: item.id,
                    name: `${item.name} ${item.side}`,
                    position: [item.x as number, item.y as number, item.z as number] as [number, number, number],
                  }))
                : []),
              ...points.map((pt, i) => ({
                id: `pending-${i}`,
                name: `p${i + 1}`,
                position: pt,
              })),
            ]}
            showLandmarks={showLandmarks || points.length > 0}
            showLabels={showLabels || points.length > 0}
            background="#14171b"
            exposure={exposure}
            lighting={lighting}
            dpr={dpr}
            view={view}
            viewSeq={viewSeq}
            clipping={{ axis: clipAxis, offset: clip }}
            picking={tool !== "none"}
            onPick={(point) => void onPick(point)}
            onMeshLoaded={(_key, bounds) => updateClipRangeFromBounds(bounds)}
          />
        ) : (
          <div className="flex h-full items-center px-8 text-muted">
            This record has no mesh. Import a scan in the library to measure it.
          </div>
        )}
        {mesh ? (
          <p className="pointer-events-none absolute left-3 top-3 max-w-md bg-canvas/80 px-2 py-1 text-muted">
            {mesh.role === "schematic_illustration"
              ? "Schematic illustration. Measurements are of this model, not of the fossil."
              : mesh.orientationNotes}
          </p>
        ) : null}
      </div>
      <aside className="space-y-3 overflow-auto border-l border-line p-3">
        {specimen ? (
          <>
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] uppercase tracking-wide text-muted">Specimen record</span>
              <Button onClick={() => setEditingMeta((v) => !v)}>{editingMeta ? "Close editor" : "Edit metadata"}</Button>
            </div>
            {editingMeta ? (
              <MetadataEditor
                specimen={specimen}
                onSaved={async (updated) => {
                  replaceSpecimen(updated);
                  await reload();
                  setEditingMeta(false);
                  setMessage("Specimen metadata updated.");
                }}
                onError={(msg) => setMessage(msg)}
              />
            ) : (
              <FactList specimen={specimen} />
            )}
          </>
        ) : null}
        <Field label="Tool">
          <SelectInput
            value={tool}
            onChange={(event) => {
              setTool(event.target.value as typeof tool);
              setPoints([]);
            }}
          >
            <option value="none">Inspect</option>
            <option value="distance">Distance (2 pts)</option>
            <option value="angle">Angle (3 pts)</option>
            <option value="polyline">Surface polyline</option>
            <option value="landmark">Place landmark</option>
            <option value="note">Surface note</option>
          </SelectInput>
        </Field>
        {tool === "landmark" ? (
          <>
            <SelectInput
              value={landmarkName}
              onChange={(event) => {
                const name = event.target.value;
                setLandmarkName(name);
                const bilateral = data?.landmarkDefinitions.find((item) => item.name === name)?.bilateral;
                setSide(bilateral ? "left" : "midline");
              }}
            >
              {data?.landmarkDefinitions.map((item) => (
                <option key={item.name} value={item.name}>
                  {item.name}
                </option>
              ))}
            </SelectInput>
            {definition?.bilateral ? (
              <SelectInput value={side} onChange={(event) => setSide(event.target.value)}>
                <option value="left">left</option>
                <option value="right">right</option>
              </SelectInput>
            ) : null}
            <p className="text-muted">{definition?.description}</p>
          </>
        ) : null}
        {points.length > 0 && (tool === "distance" || tool === "angle") ? (
          <div className="flex items-center justify-between gap-2 text-muted">
            <span>Picked {points.length}/{tool === "distance" ? 2 : 3} points</span>
            <Button onClick={() => setPoints([])}>Clear</Button>
          </div>
        ) : null}
        {tool === "polyline" ? (
          <div className="flex gap-1">
            <Button onClick={() => void finishPolyline()} disabled={points.length < 2}>
              Save polyline ({points.length})
            </Button>
            {points.length > 0 ? <Button onClick={() => setPoints([])}>Clear</Button> : null}
          </div>
        ) : null}
        <label className="flex gap-2">
          <input type="checkbox" checked={showLandmarks} onChange={(event) => setShowLandmarks(event.target.checked)} />
          Landmarks
        </label>
        <label className="flex gap-2">
          <input type="checkbox" checked={showLabels} onChange={(event) => setShowLabels(event.target.checked)} />
          Labels
        </label>
        <Notice>
          Named chords appear only after both landmarks are placed. Orbital and nasal diameters are not invented from a single orbitale or nasion point.
        </Notice>
        {specimen
          ? availableNamed(specimen.landmarks).map((item) => (
              <div key={item.definition.id} className="space-y-1 border border-line p-2">
                <p>
                  {item.definition.name}: {item.millimeters.toFixed(1)} mm
                </p>
                <p className="text-muted">{item.definition.note}</p>
                <Button onClick={() => void saveNamed(item.definition.id)}>Save</Button>
              </div>
            ))
          : null}
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Placed landmarks ({placedLandmarks.length})</h3>
        {placedLandmarks.length === 0 ? (
          <p className="text-muted">No landmarks placed.</p>
        ) : (
          placedLandmarks.map((item) => (
            <div key={item.id} className="flex items-center justify-between gap-2">
              <span className="truncate">
                {item.name} ({item.side})
                <span className="text-muted"> · {item.landmarkClass.replace(/_/g, " ")}</span>
              </span>
              <Button onClick={() => void removeLandmark(item.id)}>Remove</Button>
            </div>
          ))
        )}
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Saved measurements</h3>
        {(specimen?.measurements ?? []).length === 0 ? (
          <p className="text-muted">No measurements saved.</p>
        ) : (
          specimen?.measurements.map((item) => (
            <div key={item.id} className="flex items-center justify-between gap-2">
              <span className="truncate">
                {item.name}: {item.value?.toFixed(2)} {item.unit}
              </span>
              <Button onClick={() => void removeMeasurement(item.id)}>Remove</Button>
            </div>
          ))
        )}
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Notes</h3>
        {(specimen?.annotations ?? []).length === 0 ? (
          <p className="text-muted">No notes stored for this specimen.</p>
        ) : (
          specimen?.annotations.map((note) => (
            <div key={note.id} className="flex items-start justify-between gap-2 border-b border-line pb-1">
              <div className="min-w-0">
                <p className="text-muted">{note.title ?? note.kind}</p>
                <p className="break-words">{note.body}</p>
              </div>
              <Button onClick={() => void removeNote(note.id)}>Remove</Button>
            </div>
          ))
        )}
      </aside>
    </div>
  );
}

function parseOptionalNumber(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const value = Number(trimmed);
  return Number.isFinite(value) ? value : Number.NaN;
}

function MetadataEditor({
  specimen,
  onSaved,
  onError,
}: {
  specimen: Specimen;
  onSaved: (updated: Specimen) => Promise<void>;
  onError: (message: string) => void;
}) {
  const [taxon, setTaxon] = useState(specimen.taxon);
  const [commonName, setCommonName] = useState(specimen.commonName ?? "");
  const [code, setCode] = useState(specimen.specimenCode ?? "");
  const [ageMin, setAgeMin] = useState(specimen.ageMinMa != null ? String(specimen.ageMinMa) : "");
  const [ageMax, setAgeMax] = useState(specimen.ageMaxMa != null ? String(specimen.ageMaxMa) : "");
  const [ageBasis, setAgeBasis] = useState(specimen.ageBasis);
  const [ageNotes, setAgeNotes] = useState(specimen.ageNotes ?? "");
  const [capSpec, setCapSpec] = useState(
    specimen.cranialCapacitySpecimen != null ? String(specimen.cranialCapacitySpecimen) : "",
  );
  const [capMin, setCapMin] = useState(specimen.cranialCapacityMin != null ? String(specimen.cranialCapacityMin) : "");
  const [capMax, setCapMax] = useState(specimen.cranialCapacityMax != null ? String(specimen.cranialCapacityMax) : "");
  const [capBasis, setCapBasis] = useState(specimen.cranialCapacityBasis);
  const [capNotes, setCapNotes] = useState(specimen.cranialCapacityNotes ?? "");
  const [certainty, setCertainty] = useState(specimen.certaintyNotes ?? "");

  async function submit() {
    const parsedAgeMin = parseOptionalNumber(ageMin);
    const parsedAgeMax = parseOptionalNumber(ageMax);
    const parsedCapSpec = parseOptionalNumber(capSpec);
    const parsedCapMin = parseOptionalNumber(capMin);
    const parsedCapMax = parseOptionalNumber(capMax);
    if (
      [parsedAgeMin, parsedAgeMax, parsedCapSpec, parsedCapMin, parsedCapMax].some(
        (v) => v != null && !Number.isFinite(v),
      )
    ) {
      onError("Numeric age and cranial capacity fields must contain valid numbers or be blank.");
      return;
    }
    try {
      const updated = await api.updateSpecimen(specimen.id, {
        taxon,
        commonName: commonName || null,
        specimenCode: code || null,
        specimenType: specimen.specimenType,
        ageMinMa: parsedAgeMin,
        ageMaxMa: parsedAgeMax,
        ageBasis,
        ageNotes: ageNotes || null,
        cranialCapacityMin: parsedCapMin,
        cranialCapacityMax: parsedCapMax,
        cranialCapacitySpecimen: parsedCapSpec,
        cranialCapacityBasis: capBasis,
        cranialCapacityNotes: capNotes || null,
        discoveryLocation: specimen.discovery.location,
        discoveryRegion: specimen.discovery.region,
        discoveryCountry: specimen.discovery.country,
        discoveryYear: specimen.discovery.year,
        discoverer: specimen.discovery.discoverer,
        certaintyNotes: certainty || null,
        morphologyJson: JSON.stringify(specimen.morphology ?? {}),
      });
      await onSaved(updated);
    } catch (error) {
      onError(errText(error));
    }
  }

  return (
    <div className="space-y-2 border border-line p-2">
      <Field label="Taxon"><TextInput value={taxon} onChange={(e) => setTaxon(e.target.value)} /></Field>
      <Field label="Common name"><TextInput value={commonName} onChange={(e) => setCommonName(e.target.value)} /></Field>
      <Field label="Specimen code"><TextInput value={code} onChange={(e) => setCode(e.target.value)} /></Field>
      <div className="grid grid-cols-2 gap-1">
        <Field label="Younger Ma"><TextInput value={ageMin} onChange={(e) => setAgeMin(e.target.value)} /></Field>
        <Field label="Older Ma"><TextInput value={ageMax} onChange={(e) => setAgeMax(e.target.value)} /></Field>
      </div>
      <Field label="Age basis">
        <SelectInput value={ageBasis} onChange={(e) => setAgeBasis(e.target.value)}>
          <option value="published_range">published range</option>
          <option value="measured">measured</option>
          <option value="estimated">estimated</option>
          <option value="user_entered">user entered</option>
          <option value="unknown">unknown</option>
        </SelectInput>
      </Field>
      <Field label="Age notes"><TextInput value={ageNotes} onChange={(e) => setAgeNotes(e.target.value)} /></Field>
      <div className="grid grid-cols-3 gap-1">
        <Field label="Cap (cm³)"><TextInput value={capSpec} onChange={(e) => setCapSpec(e.target.value)} /></Field>
        <Field label="Min"><TextInput value={capMin} onChange={(e) => setCapMin(e.target.value)} /></Field>
        <Field label="Max"><TextInput value={capMax} onChange={(e) => setCapMax(e.target.value)} /></Field>
      </div>
      <Field label="Capacity basis">
        <SelectInput value={capBasis} onChange={(e) => setCapBasis(e.target.value)}>
          <option value="published_estimate">published estimate</option>
          <option value="published">published</option>
          <option value="measured">measured</option>
          <option value="estimated">estimated</option>
          <option value="taxonomic_average">taxonomic average</option>
          <option value="user_entered">user entered</option>
          <option value="unknown">unknown</option>
        </SelectInput>
      </Field>
      <Field label="Capacity notes"><TextInput value={capNotes} onChange={(e) => setCapNotes(e.target.value)} /></Field>
      <Field label="Certainty notes">
        <textarea
          className="h-16 w-full border border-line bg-canvas p-1.5"
          value={certainty}
          onChange={(e) => setCertainty(e.target.value)}
        />
      </Field>
      <Button variant="solid" onClick={() => void submit()}>Save metadata</Button>
    </div>
  );
}
