import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { Button, Field, Notice, SelectInput } from "../../components/ui";
import { SpecimenCanvas, type ViewerHandle } from "../../components/viewer/SpecimenCanvas";
import { api, assetUrl } from "../../services/api";
import { useSession } from "../../stores/session";
import { activeMesh } from "../../types";
import { useRef } from "react";

type AnalysisSummary = {
  id: string;
  kind: string;
  name: string;
  algorithm: string;
  sampleSize: number;
  warning: string | null;
  createdAt: string;
};

export function MorphometricsWorkspace() {
  const data = useSession((state) => state.data);
  const select = useSession((state) => state.select);
  const setMessage = useSession((state) => state.setMessage);
  const [chosen, setChosen] = useState<string[]>([]);
  const [template, setTemplate] = useState("template-cranial-fixed");
  const [templates, setTemplates] = useState<{ id: string; name: string; version: number; notes: string }[]>([]);
  const [gpa, setGpa] = useState<Record<string, unknown> | null>(null);
  const [pca, setPca] = useState<Record<string, unknown> | null>(null);
  const [deformed, setDeformed] = useState<{ label: string; points: { key: string; position: number[] }[] } | null>(null);
  const [sd, setSd] = useState(0);
  const [history, setHistory] = useState<AnalysisSummary[]>([]);
  const [busy, setBusy] = useState(false);
  const [section, setSection] = useState<"landmarks" | "procrustes" | "shape" | "surface" | "history">("landmarks");
  const sourceView = useRef<ViewerHandle>(null);
  const targetView = useRef<ViewerHandle>(null);
  const [surface, setSurface] = useState<Record<string, unknown> | null>(null);
  const [curve, setCurve] = useState<number[][]>([]);
  const [slideKey, setSlideKey] = useState("");

  useEffect(() => {
    void api.listLandmarkTemplates().then(setTemplates).catch((error: unknown) => setMessage(String(error)));
    void refresh();
  }, [setMessage]);

  async function refresh() {
    setHistory(await api.listAnalyses());
  }

  function toggle(id: string) {
    setChosen((current) => current.includes(id) ? current.filter((item) => item !== id) : [...current, id]);
  }

  async function runGpa() {
    setBusy(true);
    try {
      const result = await api.runGpa(chosen, template);
      setGpa(result);
      setPca(null);
      setDeformed(null);
      setSection("procrustes");
      await refresh();
      setMessage(String(result.warning ?? "Procrustes analysis stored. Original landmark coordinates were not replaced."));
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  }

  async function runPca() {
    const id = gpa?.id;
    if (typeof id !== "string") return;
    setBusy(true);
    try {
      const result = await api.runPca(id);
      setPca(result);
      setSection("shape");
      await refresh();
      setMessage(String(result.warning ?? result.representationNote ?? "PCA stored."));
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  }

  async function deform(component: number, value: number) {
    const id = pca?.id;
    if (typeof id !== "string") return;
    setSd(value);
    const shape = await api.deformShape(id, component, value);
    setDeformed(shape);
  }

  async function compareSurfaces() {
    const source = data?.specimens.find((item) => item.id === chosen[0]);
    const target = data?.specimens.find((item) => item.id === chosen[1]);
    const sourceMesh = activeMesh(source);
    const targetMesh = activeMesh(target);
    if (!source || !target || !sourceMesh || !targetMesh || !sourceView.current || !targetView.current) {
      setMessage("Load two specimens that have meshes.");
      return;
    }
    setBusy(true);
    try {
      const result = await api.surfaceDeviation(
        [source.id, target.id],
        sourceView.current.sample(sourceMesh.id, 2500),
        targetView.current.sample(targetMesh.id, 2500),
      );
      setSurface(result);
      sourceView.current.paint(sourceMesh.id, targetView.current.sample(targetMesh.id, 2500));
      await refresh();
      setMessage(`Mean nearest-point distance ${Number(result.meanUnsigned).toFixed(2)}. This is not a biological shape difference by itself.`);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  }

  const rows = landmarkRows(data?.specimens.filter((item) => chosen.includes(item.id)) ?? []);
  const scores = Array.isArray(pca?.scores) ? pca.scores as { specimenId: string; scores: number[] }[] : [];
  const components = Array.isArray(pca?.components) ? pca.components as { index: number; explained: number; cumulative: number }[] : [];

  return (
    <div className="grid h-full grid-cols-[280px_1fr]">
      <aside className="space-y-3 overflow-auto border-r border-line p-3">
        <div className="flex flex-wrap gap-1">
          {(["landmarks", "procrustes", "shape", "surface", "history"] as const).map((item) => (
            <Button key={item} variant={section === item ? "solid" : "ghost"} onClick={() => setSection(item)}>{item}</Button>
          ))}
        </div>
        <Field label="Template">
          <SelectInput value={template} onChange={(event) => setTemplate(event.target.value)}>
            {templates.map((item) => <option key={item.id} value={item.id}>{item.name} v{item.version}</option>)}
          </SelectInput>
        </Field>
        <p className="text-muted">{templates.find((item) => item.id === template)?.notes}</p>
        {data?.specimens.map((item) => (
          <label key={item.id} className="flex items-center gap-2">
            <input type="checkbox" checked={chosen.includes(item.id)} onChange={() => toggle(item.id)} />
            <span>{item.specimenCode ?? item.taxon}</span>
          </label>
        ))}
        <Button onClick={() => void runGpa()} disabled={busy || chosen.length < 2}>Run Procrustes</Button>
        <Button onClick={() => void runPca()} disabled={busy || typeof gpa?.id !== "string" || chosen.length < 3}>Run PCA</Button>
        <Notice>Original landmark coordinates stay stored. Sliding a fixed landmark is refused. No missing coordinate is filled in.</Notice>
      </aside>
      <div className="min-h-0 overflow-auto p-4">
        {section === "landmarks" ? (
          <div className="space-y-3">
          <SlideControl
            specimenId={chosen[0]}
            mesh={activeMesh(data?.specimens.find((item) => item.id === chosen[0]) ?? null)}
            keys={rows.map((row) => row.key)}
            slideKey={slideKey}
            curve={curve}
            onKey={setSlideKey}
            onCurve={setCurve}
            onMessage={setMessage}
          />
          <table className="w-full border-collapse text-left">
            <thead>
              <tr className="text-muted">
                <th className="border-b border-line py-1">Landmark</th>
                {chosen.map((id) => <th key={id} className="border-b border-line py-1">{data?.specimens.find((item) => item.id === id)?.specimenCode}</th>)}
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.key}>
                  <td className="border-b border-line py-1">{row.key}</td>
                  {row.present.map((present, index) => <td key={chosen[index]} className="border-b border-line py-1">{present ? "placed" : "missing"}</td>)}
                </tr>
              ))}
            </tbody>
          </table>
          </div>
        ) : null}
        {section === "procrustes" && gpa ? <ProcrustesResult result={gpa} onSelect={(id) => void select(id)} /> : null}
        {section === "shape" ? (
          <div className="space-y-3">
            <p className="text-muted">{String(pca?.representationNote ?? "Run PCA after a Procrustes analysis of at least three specimens.")}</p>
            {components[0] ? <p>PC1 explains {(components[0].explained * 100).toFixed(1)}% of the aligned landmark variance. Cumulative {(components[0].cumulative * 100).toFixed(1)}%. No p-value was computed.</p> : null}
            <ShapePlot scores={scores} onSelect={(id) => void select(id)} />
            {typeof pca?.id === "string" ? (
              <Field label={`PC1 deformation ${sd.toFixed(2)} SD`}>
                <input type="range" min={-2} max={2} step={0.1} value={sd} onChange={(event) => void deform(1, Number(event.target.value))} />
              </Field>
            ) : null}
            {deformed ? (
              <div>
                <p>{deformed.label}</p>
                <svg viewBox="-1.2 -1.2 2.4 2.4" className="mt-2 h-64 w-full border border-line bg-panel">
                  {deformed.points.map((point) => (
                    <circle key={point.key} cx={point.position[0]} cy={-point.position[1]} r="0.02" fill="#d1a07a" />
                  ))}
                </svg>
              </div>
            ) : null}
          </div>
        ) : null}
        {section === "surface" ? (
          <div className="grid h-[520px] grid-cols-2 gap-2">
            {chosen.slice(0, 2).map((id, index) => {
              const specimen = data?.specimens.find((item) => item.id === id);
              const mesh = activeMesh(specimen ?? null);
              if (!mesh) return <p key={id} className="text-muted">No mesh.</p>;
              return (
                <SpecimenCanvas
                  key={mesh.id}
                  ref={index === 0 ? sourceView : targetView}
                  meshes={[{
                    key: mesh.id,
                    url: assetUrl(mesh.absolutePath),
                    format: mesh.format,
                    scaleMm: mesh.scaleMm,
                    color: index === 0 ? "#cbbfaa" : "#8fb3c9",
                    opacity: 1,
                    mode: surface ? "vertex" : "bone",
                    visible: true,
                    matrix: null,
                    roughness: 0.82,
                    metalness: 0,
                  }]}
                  background="#14171b"
                  exposure={1}
                  lighting="studio"
                  dpr={1}
                  view="oblique"
                />
              );
            })}
            <div className="col-span-2 flex items-center gap-2">
              <Button onClick={() => void compareSurfaces()} disabled={busy || chosen.length < 2}>Nearest-point distances</Button>
              {surface ? <span>Mean {Number(surface.meanUnsigned).toFixed(2)} · RMS {Number(surface.rms).toFixed(2)} · max {Number(surface.maxUnsigned).toFixed(2)}</span> : null}
            </div>
            <p className="col-span-2 text-muted">{String(surface?.limitation ?? "Unsigned nearest-point distance on samples of 2500 vertices. Alignment and holes change the number.")}</p>
          </div>
        ) : null}
        {section === "history" ? (
          <div className="space-y-2">
            {history.map((item) => (
              <div key={item.id} className="flex items-center justify-between gap-2 border-b border-line py-2">
                <button className="text-left" onClick={() => void api.getAnalysis(item.id).then((stored) => {
                  if (stored.kind === "gpa") setGpa({ ...(stored.result as Record<string, unknown>), id: stored.id });
                  if (stored.kind === "pca") setPca({ ...(stored.result as Record<string, unknown>), id: stored.id });
                  setSection(stored.kind === "pca" ? "shape" : stored.kind === "surface" ? "surface" : "procrustes");
                })}>
                  <span>{item.name}</span>
                  <span className="block text-muted">{item.algorithm} · n={item.sampleSize} · {item.createdAt}</span>
                  {item.warning ? <span className="block text-warn">{item.warning}</span> : null}
                </button>
                <Button onClick={() => void exportAnalysis(item.id, setMessage)}>Export JSON</Button>
              </div>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

function SlideControl({
  specimenId,
  mesh,
  keys,
  slideKey,
  curve,
  onKey,
  onCurve,
  onMessage,
}: {
  specimenId?: string;
  mesh: ReturnType<typeof activeMesh>;
  keys: string[];
  slideKey: string;
  curve: number[][];
  onKey: (key: string) => void;
  onCurve: (curve: number[][]) => void;
  onMessage: (message: string) => void;
}) {
  if (!specimenId || !mesh) return <p className="text-muted">Select a specimen with a mesh to collect a sliding curve.</p>;
  const subjectId = specimenId;
  const [name, side] = slideKey.split("|");
  async function mark(landmarkClass: string) {
    if (!name || !side) return;
    await api.setLandmarkClass(subjectId, name, side, landmarkClass);
    onMessage(`${name} ${side} is now ${landmarkClass}. Fixed landmarks cannot be slid.`);
  }
  async function slide(commit: boolean) {
    if (!name || !side || curve.length < 3) return;
    const target = curve[curve.length - 1];
    const path = curve.slice(0, -1);
    try {
      const result = await api.slideLandmark(subjectId, name, side, path, target, commit);
      onMessage(String(result.note ?? "Slide computed."));
    } catch (error) {
      onMessage(error instanceof Error ? error.message : String(error));
    }
  }
  return (
    <div className="space-y-2 border border-line p-2">
      <p className="text-muted">Pick a curve on the mesh. The last point is the target. Only a curve or surface semilandmark moves, and only along that curve.</p>
      <div className="h-56">
        <SpecimenCanvas
          meshes={[{
            key: mesh.id,
            url: assetUrl(mesh.absolutePath),
            format: mesh.format,
            scaleMm: mesh.scaleMm,
            color: "#cbbfaa",
            opacity: 1,
            mode: "bone",
            visible: true,
            matrix: null,
            roughness: 0.82,
            metalness: 0,
          }]}
          background="#14171b"
          exposure={1}
          lighting="studio"
          dpr={1}
          view="oblique"
          picking
          onPick={(point) => onCurve([...curve, point].slice(-40))}
        />
      </div>
      <SelectInput value={slideKey} onChange={(event) => onKey(event.target.value)}>
        <option value="">Landmark</option>
        {keys.map((key) => <option key={key} value={key}>{key}</option>)}
      </SelectInput>
      <p className="text-muted">{curve.length} curve points</p>
      <div className="flex flex-wrap gap-1">
        <Button onClick={() => void mark("curve_semilandmark")}>Mark curve semilandmark</Button>
        <Button onClick={() => void mark("fixed")}>Mark fixed</Button>
        <Button onClick={() => void slide(false)} disabled={curve.length < 3}>Preview slide</Button>
        <Button onClick={() => void slide(true)} disabled={curve.length < 3}>Save slid position</Button>
        <Button onClick={() => onCurve([])}>Clear curve</Button>
      </div>
    </div>
  );
}

function ProcrustesResult({ result, onSelect }: { result: Record<string, unknown>; onSelect: (id: string) => void }) {
  const sizes = Array.isArray(result.centroidSizes) ? result.centroidSizes as { specimenId: string; centroidSize: number }[] : [];
  const pairwise = Array.isArray(result.pairwise) ? result.pairwise as { a: string; b: string; procrustesDistance: number }[] : [];
  const missing = Array.isArray(result.missing) ? result.missing as { specimenId: string; landmarks: string[] }[] : [];
  return (
    <div className="space-y-3">
      <p>{result.converged ? `Converged in ${String(result.iterations)} iterations.` : `Stopped after ${String(result.iterations)} iterations without reaching the tolerance.`}</p>
      <p className="text-muted">{String(result.shapeNote)}</p>
      <p className="text-muted">{String(result.ancestryNote)}</p>
      {result.warning ? <p className="text-warn">{String(result.warning)}</p> : null}
      <h3 className="text-[11px] uppercase tracking-wide text-muted">Centroid size</h3>
      {sizes.map((item) => (
        <button key={item.specimenId} className="block" onClick={() => onSelect(item.specimenId)}>{item.specimenId}: {item.centroidSize.toFixed(3)}</button>
      ))}
      <h3 className="text-[11px] uppercase tracking-wide text-muted">Shape distance</h3>
      {pairwise.map((item) => <p key={`${item.a}-${item.b}`}>{item.a} to {item.b}: {item.procrustesDistance.toFixed(5)}</p>)}
      {missing.length > 0 ? <p className="text-warn">Some landmarks are missing and were left out of the shared set. They were not estimated.</p> : null}
    </div>
  );
}

function ShapePlot({ scores, onSelect }: { scores: { specimenId: string; scores: number[] }[]; onSelect: (id: string) => void }) {
  if (scores.length === 0) return null;
  const xs = scores.map((item) => item.scores[0] ?? 0);
  const ys = scores.map((item) => item.scores[1] ?? 0);
  const span = Math.max(...xs.map(Math.abs), ...ys.map(Math.abs), 1e-6);
  return (
    <svg viewBox="-1.2 -1.2 2.4 2.4" className="h-72 w-full border border-line bg-panel">
      <line x1="-1" x2="1" y1="0" y2="0" stroke="#343941" />
      <line x1="0" x2="0" y1="-1" y2="1" stroke="#343941" />
      {scores.map((item) => (
        <g key={item.specimenId} onClick={() => onSelect(item.specimenId)} className="cursor-pointer">
          <circle cx={(item.scores[0] ?? 0) / span} cy={-((item.scores[1] ?? 0) / span)} r="0.03" fill="#c2b29a" />
          <text x={(item.scores[0] ?? 0) / span + 0.04} y={-((item.scores[1] ?? 0) / span)} fill="#e7e4de" fontSize="0.06">{item.specimenId}</text>
        </g>
      ))}
    </svg>
  );
}

function landmarkRows(specimens: { id: string; landmarks: { name: string; side: string; placed: boolean }[] }[]) {
  const keys = new Set<string>();
  for (const specimen of specimens) {
    for (const landmark of specimen.landmarks) keys.add(`${landmark.name}|${landmark.side}`);
  }
  return [...keys].sort().map((key) => ({
    key,
    present: specimens.map((specimen) => specimen.landmarks.some((landmark) => `${landmark.name}|${landmark.side}` === key && landmark.placed)),
  }));
}

async function exportAnalysis(id: string, setMessage: (message: string) => void) {
  const path = await save({ title: "Export analysis", filters: [{ name: "JSON", extensions: ["json"] }] });
  if (!path) return;
  const written = await api.exportAnalysisJson(id, path);
  setMessage(`Wrote ${written}.`);
}
