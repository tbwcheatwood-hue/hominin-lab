import { useRef, useState } from "react";
import { FactList } from "../../components/facts";
import { Button, Field, Notice, SelectInput } from "../../components/ui";
import { SpecimenCanvas, type ViewerHandle } from "../../components/viewer/SpecimenCanvas";
import { NAMED_MEASUREMENTS, availableNamed } from "../../engine/measurements";
import { bytesToBase64 } from "../../engine/meshio";
import { presetDpr, type GraphicsPreset } from "../../engine/gpu";
import { api, assetUrl } from "../../services/api";
import { useSession, useSpecimen } from "../../stores/session";
import { activeMesh, type RenderMode } from "../../types";
import { save } from "@tauri-apps/plugin-dialog";

const MODES: RenderMode[] = ["surface", "bone", "original", "wireframe", "xray", "solid", "normals", "vertex", "section"];

export function LaboratoryWorkspace() {
  const data = useSession((state) => state.data);
  const specimen = useSpecimen();
  const replaceSpecimen = useSession((state) => state.replaceSpecimen);
  const select = useSession((state) => state.select);
  const setMessage = useSession((state) => state.setMessage);
  const viewer = useRef<ViewerHandle>(null);
  const [mode, setMode] = useState<RenderMode>("bone");
  const [view, setView] = useState("oblique");
  const [lighting, setLighting] = useState<"studio" | "raking" | "neutral">("studio");
  const [color, setColor] = useState("#cbbfaa");
  const [opacity, setOpacity] = useState(1);
  const [roughness, setRoughness] = useState(0.82);
  const [exposure, setExposure] = useState(1);
  const [clip, setClip] = useState(0);
  const [showLandmarks, setShowLandmarks] = useState(true);
  const [showLabels, setShowLabels] = useState(true);
  const [tool, setTool] = useState<"none" | "distance" | "angle" | "polyline" | "landmark" | "note">("none");
  const [points, setPoints] = useState<[number, number, number][]>([]);
  const [landmarkName, setLandmarkName] = useState("glabella");
  const [side, setSide] = useState("midline");
  const mesh = activeMesh(specimen);
  const rawPreset = data?.settings.graphics;
  const preset: GraphicsPreset = rawPreset === "low" || rawPreset === "high" || rawPreset === "ultra" || rawPreset === "balanced" ? rawPreset : "balanced";
  const dpr = presetDpr(preset);
  const definition = data?.landmarkDefinitions.find((item) => item.name === landmarkName);

  async function onPick(point: [number, number, number]) {
    if (!specimen || !mesh) return;
    if (tool === "note") {
      const body = window.prompt("Observation at this surface point");
      if (!body) return;
      await api.saveAnnotation({
        specimenId: specimen.id,
        kind: "surface",
        title: "Surface note",
        body,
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
      return;
    }
    if (next.length < needed) {
      setPoints(next);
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
  }

  async function saveNamed(id: string) {
    if (!specimen) return;
    const definition = NAMED_MEASUREMENTS.find((item) => item.id === id);
    if (!definition) return;
    const from = specimen.landmarks.find((item) => item.name === definition.from[0] && item.side === definition.from[1]);
    const to = specimen.landmarks.find((item) => item.name === definition.to[0] && item.side === definition.to[1]);
    if (from?.x == null || from.y == null || from.z == null || to?.x == null || to.y == null || to.z == null) return;
    await api.createMeasurement({
      specimenId: specimen.id,
      kind: "named",
      name: definition.name,
      unit: "mm",
      points: [[from.x, from.y, from.z], [to.x, to.y, to.z]],
      basis: "named_chord",
      notes: definition.note,
    });
    replaceSpecimen(await api.getSpecimen(specimen.id));
  }

  async function finishPolyline() {
    if (!specimen || points.length < 2) return;
    await api.createMeasurement({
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
  }

  async function exportStl() {
    if (!mesh || !viewer.current) return;
    const bytes = viewer.current.exportStl(mesh.id);
    if (!bytes) return;
    const path = await save({ title: "Export STL", filters: [{ name: "STL", extensions: ["stl"] }] });
    if (!path) return;
    const modified = mesh.scaleMm !== 1;
    if (modified && !window.confirm("This STL includes the specimen scale. It is not the archived original. Continue?")) return;
    await api.writeExportBytes({
      path,
      bytesBase64: bytesToBase64(bytes),
      modified,
      confirmed: true,
    });
    setMessage(modified ? "Exported a scaled STL. The archived file was not overwritten." : "Exported an STL copy.");
  }

  async function exportTable(kind: "measurements" | "landmarks" | "json" | "pdf") {
    if (!specimen) return;
    const extension = kind === "json" ? "json" : kind === "pdf" ? "pdf" : "csv";
    const path = await save({ title: "Export", filters: [{ name: extension.toUpperCase(), extensions: [extension] }] });
    if (!path) return;
    if (kind === "measurements") await api.exportMeasurementsCsv(specimen.id, path);
    if (kind === "landmarks") await api.exportLandmarksCsv(specimen.id, path);
    if (kind === "json") await api.exportSpecimenJson(specimen.id, path);
    if (kind === "pdf") await api.exportReportPdf(specimen.id, path);
    setMessage(`Wrote ${path}. Original specimen files were not changed.`);
  }

  async function thumbnail() {
    if (!specimen || !viewer.current) return;
    const url = viewer.current.snapshot();
    if (!url) return;
    await api.saveThumbnail(specimen.id, url.split(",")[1] ?? "");
    setMessage("Thumbnail saved from the current view.");
  }

  return (
    <div className="grid h-full grid-cols-[240px_1fr_300px]">
      <aside className="space-y-3 overflow-auto border-r border-line p-3">
        <Field label="Specimen">
          <SelectInput value={specimen?.id ?? ""} onChange={(event) => void select(event.target.value)}>
            {data?.specimens.map((item) => (
              <option key={item.id} value={item.id}>{item.specimenCode ?? item.taxon}</option>
            ))}
          </SelectInput>
        </Field>
        <Field label="Render">
          <SelectInput value={mode} onChange={(event) => setMode(event.target.value as RenderMode)}>
            {MODES.map((item) => <option key={item}>{item}</option>)}
          </SelectInput>
        </Field>
        <Field label="Light">
          <SelectInput value={lighting} onChange={(event) => setLighting(event.target.value as typeof lighting)}>
            <option value="studio">Studio</option>
            <option value="raking">Raking</option>
            <option value="neutral">Neutral</option>
          </SelectInput>
        </Field>
        <Field label="Color"><input type="color" value={color} onChange={(event) => setColor(event.target.value)} /></Field>
        <Field label="Opacity"><input type="range" min="0.15" max="1" step="0.01" value={opacity} onChange={(event) => setOpacity(Number(event.target.value))} /></Field>
        <Field label="Roughness"><input type="range" min="0.05" max="1" step="0.01" value={roughness} onChange={(event) => setRoughness(Number(event.target.value))} /></Field>
        <Field label="Exposure"><input type="range" min="0.4" max="2" step="0.01" value={exposure} onChange={(event) => setExposure(Number(event.target.value))} /></Field>
        {mode === "section" ? (
          <Field label="Section offset"><input type="range" min="-80" max="80" value={clip} onChange={(event) => setClip(Number(event.target.value))} /></Field>
        ) : null}
        <div className="flex flex-wrap gap-1">
          {["front", "rear", "left", "right", "superior", "inferior", "oblique"].map((item) => (
            <Button key={item} onClick={() => setView(item)}>{item}</Button>
          ))}
        </div>
        <Button onClick={() => void exportStl()}>Export current STL</Button>
        <Button onClick={() => void exportTable("measurements")}>Measurements CSV</Button>
        <Button onClick={() => void exportTable("landmarks")}>Landmarks CSV</Button>
        <Button onClick={() => void exportTable("json")}>Metadata JSON</Button>
        <Button onClick={() => void exportTable("pdf")}>Report PDF</Button>
        <Button onClick={() => void thumbnail()}>Save thumbnail</Button>
      </aside>
      <div className="relative min-w-0">
        {mesh ? (
          <SpecimenCanvas
            ref={viewer}
            meshes={[{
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
            }]}
            landmarks={(specimen?.landmarks ?? []).filter((item) => item.x != null && item.y != null && item.z != null).map((item) => ({
              id: item.id,
              name: `${item.name} ${item.side}`,
              position: [item.x as number, item.y as number, item.z as number],
            }))}
            showLandmarks={showLandmarks}
            showLabels={showLabels}
            background="#14171b"
            exposure={exposure}
            lighting={lighting}
            dpr={dpr}
            view={view}
            clipping={{ axis: "x", offset: clip }}
            picking={tool !== "none"}
            onPick={(point) => void onPick(point)}
          />
        ) : <div className="flex h-full items-center px-8 text-muted">This record has no mesh. Import a scan in the library to measure it.</div>}
        {mesh ? <p className="absolute left-3 top-3 max-w-md bg-canvas/80 px-2 py-1 text-muted">{mesh.role === "schematic_illustration" ? "Schematic illustration. Measurements are of this model, not of the fossil." : mesh.orientationNotes}</p> : null}
      </div>
      <aside className="space-y-3 overflow-auto border-l border-line p-3">
        {specimen ? <FactList specimen={specimen} /> : null}
        <Field label="Tool">
          <SelectInput value={tool} onChange={(event) => { setTool(event.target.value as typeof tool); setPoints([]); }}>
            <option value="none">Inspect</option>
            <option value="distance">Distance</option>
            <option value="angle">Angle</option>
            <option value="polyline">Surface polyline</option>
            <option value="landmark">Place landmark</option>
            <option value="note">Surface note</option>
          </SelectInput>
        </Field>
        {tool === "landmark" ? (
          <>
            <SelectInput value={landmarkName} onChange={(event) => {
              const name = event.target.value;
              setLandmarkName(name);
              const bilateral = data?.landmarkDefinitions.find((item) => item.name === name)?.bilateral;
              setSide(bilateral ? "left" : "midline");
            }}>
              {data?.landmarkDefinitions.map((item) => <option key={item.name} value={item.name}>{item.name}</option>)}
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
        {tool === "polyline" ? <Button onClick={() => void finishPolyline()} disabled={points.length < 2}>Save polyline ({points.length})</Button> : null}
        <label className="flex gap-2"><input type="checkbox" checked={showLandmarks} onChange={(event) => setShowLandmarks(event.target.checked)} /> Landmarks</label>
        <label className="flex gap-2"><input type="checkbox" checked={showLabels} onChange={(event) => setShowLabels(event.target.checked)} /> Labels</label>
        <Notice>Named chords appear only after both landmarks are placed. Orbital and nasal diameters are not invented from a single orbitale or nasion point.</Notice>
        {specimen ? availableNamed(specimen.landmarks).map((item) => (
          <div key={item.definition.id} className="border border-line p-2">
            <p>{item.definition.name}: {item.millimeters.toFixed(1)} mm</p>
            <p className="text-muted">{item.definition.note}</p>
            <Button onClick={() => void saveNamed(item.definition.id)}>Save</Button>
          </div>
        )) : null}
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Saved measurements</h3>
        {specimen?.measurements.map((item) => (
          <div key={item.id} className="flex items-center justify-between gap-2">
            <span>{item.name}: {item.value?.toFixed(2)} {item.unit}</span>
            <Button onClick={() => void api.deleteMeasurement(item.id).then(async () => specimen && replaceSpecimen(await api.getSpecimen(specimen.id)))}>Remove</Button>
          </div>
        ))}
      </aside>
    </div>
  );
}
