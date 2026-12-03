import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { Button, Field, Notice, SelectInput } from "../../components/ui";
import { SpecimenCanvas, type ViewerHandle } from "../../components/viewer/SpecimenCanvas";
import { resolveDpr } from "../../engine/gpu";
import { api, assetUrl } from "../../services/api";
import { useSession } from "../../stores/session";
import { activeMesh, specimenLabel, type Specimen } from "../../types";

type AnalysisSummary = {
  id: string;
  kind: string;
  name: string;
  algorithm: string;
  sampleSize: number;
  warning: string | null;
  createdAt: string;
};

function errText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function MorphometricsWorkspace() {
  const data = useSession((state) => state.data);
  const select = useSession((state) => state.select);
  const replaceSpecimen = useSession((state) => state.replaceSpecimen);
  const setMessage = useSession((state) => state.setMessage);
  const [chosen, setChosen] = useState<string[]>([]);
  const [template, setTemplate] = useState("template-cranial-fixed");
  const [templates, setTemplates] = useState<{ id: string; name: string; version: number; notes: string }[]>([]);
  const [gpa, setGpa] = useState<Record<string, unknown> | null>(null);
  const [pca, setPca] = useState<Record<string, unknown> | null>(null);
  const [deformed, setDeformed] = useState<{ label: string; points: { key: string; position: number[] }[] } | null>(null);
  const [deformComponent, setDeformComponent] = useState(1);
  const [sd, setSd] = useState(0);
  const [history, setHistory] = useState<AnalysisSummary[]>([]);
  const [busy, setBusy] = useState(false);
  const [section, setSection] = useState<"landmarks" | "procrustes" | "shape" | "surface" | "history">("landmarks");
  const sourceView = useRef<ViewerHandle>(null);
  const targetView = useRef<ViewerHandle>(null);
  const [surface, setSurface] = useState<Record<string, unknown> | null>(null);
  const [curve, setCurve] = useState<number[][]>([]);
  const [slideKey, setSlideKey] = useState("");
  const dpr = resolveDpr(data?.settings);

  useEffect(() => {
    void api.listLandmarkTemplates().then(setTemplates).catch((error: unknown) => setMessage(errText(error)));
    void refresh();
  }, [setMessage]);

  async function refresh() {
    try {
      setHistory(await api.listAnalyses());
    } catch (error) {
      setMessage(errText(error));
    }
  }

  function toggle(id: string) {
    setChosen((current) => (current.includes(id) ? current.filter((item) => item !== id) : [...current, id]));
  }

  async function runGpa() {
    setBusy(true);
    try {
      const result = await api.runGpa(chosen, template);
      setGpa(result);
      setPca(null);
      setDeformed(null);
      setSd(0);
      setSection("procrustes");
      await refresh();
      setMessage(String(result.warning ?? "Procrustes analysis stored. Original landmark coordinates were not replaced."));
    } catch (error) {
      setMessage(errText(error));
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
      setDeformComponent(1);
      setSd(0);
      setDeformed(null);
      setSection("shape");
      await refresh();
      setMessage(String(result.warning ?? result.representationNote ?? "PCA stored."));
    } catch (error) {
      setMessage(errText(error));
    } finally {
      setBusy(false);
    }
  }

  async function deform(component: number, value: number) {
    const id = pca?.id;
    if (typeof id !== "string") return;
    setDeformComponent(component);
    setSd(value);
    try {
      const shape = await api.deformShape(id, component, value);
      setDeformed(shape);
    } catch (error) {
      setMessage(errText(error));
    }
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
      const sourceSample = sourceView.current.sample(sourceMesh.id, 2500);
      const targetSample = targetView.current.sampleWithNormals(targetMesh.id, 2500, false);
      if (sourceSample.length === 0 || targetSample.points.length === 0) {
        setMessage("Wait for both meshes to finish loading before comparing surfaces.");
        return;
      }
      const result = await api.surfaceDeviation(
        [source.id, target.id],
        sourceSample,
        targetSample.points,
        targetSample.normals,
      );
      setSurface(result);
      sourceView.current.paint(sourceMesh.id, targetSample.points, false);
      await refresh();
      const signedNote =
        result.signed && typeof result.meanSigned === "number"
          ? ` Mean signed ${result.meanSigned.toFixed(2)}.`
          : "";
      setMessage(
        `Mean nearest-point distance ${Number(result.meanUnsigned).toFixed(2)}.${signedNote} This is not a biological shape difference by itself.`,
      );
    } catch (error) {
      setMessage(errText(error));
    } finally {
      setBusy(false);
    }
  }

  // Keep specimen columns strictly in `chosen` order so table cells always match their headers.
  const chosenSpecimens: Specimen[] = chosen
    .map((id) => data?.specimens.find((item) => item.id === id))
    .filter((item): item is Specimen => item != null);
  const rows = landmarkRows(chosenSpecimens);
  const scores = Array.isArray(pca?.scores) ? (pca.scores as { specimenId: string; scores: number[] }[]) : [];
  const components = Array.isArray(pca?.components)
    ? (pca.components as { index: number; explained: number; cumulative: number }[])
    : [];

  return (
    <div className="grid h-full grid-cols-[280px_1fr]">
      <aside className="space-y-3 overflow-auto border-r border-line p-3">
        <div className="flex flex-wrap gap-1">
          {(["landmarks", "procrustes", "shape", "surface", "history"] as const).map((item) => (
            <Button key={item} variant={section === item ? "solid" : "ghost"} onClick={() => setSection(item)}>
              {item}
            </Button>
          ))}
        </div>
        <Field label="Template">
          <SelectInput value={template} onChange={(event) => setTemplate(event.target.value)}>
            {templates.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name} v{item.version}
              </option>
            ))}
          </SelectInput>
        </Field>
        <p className="text-muted">{templates.find((item) => item.id === template)?.notes}</p>
        {data?.specimens.map((item) => (
          <label key={item.id} className="flex items-center gap-2">
            <input type="checkbox" checked={chosen.includes(item.id)} onChange={() => toggle(item.id)} />
            <span>{specimenLabel(item)}</span>
          </label>
        ))}
        <Button onClick={() => void runGpa()} disabled={busy || chosen.length < 2}>
          Run Procrustes
        </Button>
        <Button onClick={() => void runPca()} disabled={busy || typeof gpa?.id !== "string" || chosen.length < 3}>
          Run PCA
        </Button>
        <Notice>
          Original landmark coordinates stay stored. Sliding a fixed landmark is refused. No missing coordinate is filled in.
        </Notice>
      </aside>
      <div className="min-h-0 overflow-auto p-4">
        {section === "landmarks" ? (
          <div className="space-y-3">
            <SlideControl
              specimen={chosenSpecimens[0] ?? null}
              keys={rows.map((row) => row.key)}
              slideKey={slideKey}
              curve={curve}
              dpr={Math.min(dpr, 1.5)}
              onKey={setSlideKey}
              onCurve={setCurve}
              onUpdated={replaceSpecimen}
              onMessage={setMessage}
            />
            <table className="w-full border-collapse text-left">
              <thead>
                <tr className="text-muted">
                  <th className="border-b border-line py-1">Landmark</th>
                  {chosenSpecimens.map((spec) => (
                    <th key={spec.id} className="border-b border-line py-1">
                      {specimenLabel(spec)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map((row) => (
                  <tr key={row.key}>
                    <td className="border-b border-line py-1">{row.key}</td>
                    {row.cells.map((cell, index) => (
                      <td key={chosenSpecimens[index].id} className="border-b border-line py-1">
                        {cell.placed ? `placed (${cell.landmarkClass.replace(/_/g, " ")})` : "missing"}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : null}
        {section === "procrustes" && gpa ? (
          <ProcrustesResult result={gpa} specimens={data?.specimens ?? []} onSelect={(id) => void select(id)} />
        ) : section === "procrustes" ? (
          <p className="text-muted">Select two or more specimens with at least three shared landmarks and run Procrustes.</p>
        ) : null}
        {section === "shape" ? (
          <div className="space-y-3">
            <p className="text-muted">
              {String(pca?.representationNote ?? "Run PCA after a Procrustes analysis of at least three specimens.")}
            </p>
            {components.map((comp) => (
              <p key={comp.index}>
                PC{comp.index} explains {(comp.explained * 100).toFixed(1)}% of aligned landmark variance (cumulative{" "}
                {(comp.cumulative * 100).toFixed(1)}%). No p-value was computed.
              </p>
            ))}
            <ShapePlot scores={scores} specimens={data?.specimens ?? []} onSelect={(id) => void select(id)} />
            {typeof pca?.id === "string" && components.length > 0 ? (
              <div className="flex flex-wrap items-end gap-3">
                {components.length > 1 ? (
                  <Field label="Component">
                    <SelectInput
                      value={String(deformComponent)}
                      onChange={(event) => void deform(Number(event.target.value), sd)}
                    >
                      {components.map((c) => (
                        <option key={c.index} value={c.index}>
                          PC{c.index}
                        </option>
                      ))}
                    </SelectInput>
                  </Field>
                ) : null}
                <Field label={`PC${deformComponent} deformation ${sd.toFixed(2)} SD`}>
                  <input
                    type="range"
                    min={-3}
                    max={3}
                    step={0.1}
                    value={sd}
                    onChange={(event) => void deform(deformComponent, Number(event.target.value))}
                  />
                </Field>
              </div>
            ) : null}
            {deformed ? <DeformedShapePlot deformed={deformed} /> : null}
          </div>
        ) : null}
        {section === "surface" ? (
          <div className="grid h-[520px] grid-cols-2 gap-2">
            {chosenSpecimens.slice(0, 2).map((specimen, index) => {
              const mesh = activeMesh(specimen);
              if (!mesh) {
                return (
                  <p key={specimen.id} className="flex items-center justify-center border border-line text-muted">
                    {specimenLabel(specimen)}: no mesh.
                  </p>
                );
              }
              return (
                <div key={mesh.id} className="relative min-h-0 border border-line">
                  <SpecimenCanvas
                    ref={index === 0 ? sourceView : targetView}
                    meshes={[
                      {
                        key: mesh.id,
                        url: assetUrl(mesh.absolutePath),
                        format: mesh.format,
                        scaleMm: mesh.scaleMm,
                        color: index === 0 ? "#cbbfaa" : "#8fb3c9",
                        opacity: 1,
                        mode: index === 0 && surface ? "vertex" : "bone",
                        visible: true,
                        matrix: null,
                        roughness: 0.82,
                        metalness: 0,
                      },
                    ]}
                    background="#14171b"
                    exposure={1}
                    lighting="studio"
                    dpr={Math.min(dpr, 1.5)}
                    view="oblique"
                  />
                  <span className="pointer-events-none absolute left-2 top-2 bg-canvas/80 px-2 py-0.5 text-[11px] text-muted">
                    {index === 0 ? "Source" : "Target"}: {specimenLabel(specimen)}
                  </span>
                </div>
              );
            })}
            <div className="col-span-2 flex flex-wrap items-center gap-2">
              <Button onClick={() => void compareSurfaces()} disabled={busy || chosenSpecimens.length < 2}>
                Nearest-point distances
              </Button>
              {surface ? (
                <span>
                  Mean {Number(surface.meanUnsigned).toFixed(2)} · RMS {Number(surface.rms).toFixed(2)} · max{" "}
                  {Number(surface.maxUnsigned).toFixed(2)}
                  {surface.signed && typeof surface.meanSigned === "number"
                    ? ` · mean signed ${surface.meanSigned.toFixed(2)}`
                    : ""}
                </span>
              ) : null}
            </div>
            <p className="col-span-2 text-muted">
              {String(
                surface?.limitation ??
                  "Nearest-point distance on samples of up to 2500 vertices (signed when target vertex normals are available). Alignment and holes change the number.",
              )}
            </p>
          </div>
        ) : null}
        {section === "history" ? (
          <div className="space-y-2">
            {history.length === 0 ? <p className="text-muted">No morphometric analyses stored yet.</p> : null}
            {history.map((item) => (
              <div key={item.id} className="flex items-center justify-between gap-2 border-b border-line py-2">
                <button
                  className="text-left"
                  onClick={() =>
                    void api
                      .getAnalysis(item.id)
                      .then((stored) => {
                        const result = { ...(stored.result as Record<string, unknown>), id: stored.id };
                        if (stored.kind === "gpa") setGpa(result);
                        if (stored.kind === "pca") {
                          setPca(result);
                          setDeformComponent(1);
                          setSd(0);
                          setDeformed(null);
                        }
                        if (stored.kind === "surface") setSurface(result);
                        setSection(stored.kind === "pca" ? "shape" : stored.kind === "surface" ? "surface" : "procrustes");
                      })
                      .catch((error: unknown) => setMessage(errText(error)))
                  }
                >
                  <span>{item.name}</span>
                  <span className="block text-muted">
                    {item.algorithm} · n={item.sampleSize} · {item.createdAt}
                  </span>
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
  specimen,
  keys,
  slideKey,
  curve,
  dpr,
  onKey,
  onCurve,
  onUpdated,
  onMessage,
}: {
  specimen: Specimen | null;
  keys: string[];
  slideKey: string;
  curve: number[][];
  dpr: number;
  onKey: (key: string) => void;
  onCurve: (curve: number[][]) => void;
  onUpdated: (specimen: Specimen) => void;
  onMessage: (message: string) => void;
}) {
  const mesh = activeMesh(specimen);
  if (!specimen || !mesh) {
    return <p className="text-muted">Select a specimen with a mesh to collect a sliding curve.</p>;
  }
  const subjectId = specimen.id;
  const [name, side] = slideKey.split("|");

  async function mark(landmarkClass: string) {
    if (!name || !side) {
      onMessage("Choose a placed landmark first.");
      return;
    }
    try {
      await api.setLandmarkClass(subjectId, name, side, landmarkClass);
      onUpdated(await api.getSpecimen(subjectId));
      onMessage(`${name} ${side} is now ${landmarkClass}. Fixed landmarks cannot be slid.`);
    } catch (error) {
      onMessage(errText(error));
    }
  }

  async function slide(commit: boolean) {
    if (!name || !side || curve.length < 3) return;
    const target = curve[curve.length - 1];
    const path = curve.slice(0, -1);
    try {
      const result = await api.slideLandmark(subjectId, name, side, path, target, commit);
      if (commit) {
        onUpdated(await api.getSpecimen(subjectId));
      }
      onMessage(String(result.note ?? "Slide computed."));
    } catch (error) {
      onMessage(errText(error));
    }
  }

  return (
    <div className="space-y-2 border border-line p-2">
      <p className="text-muted">
        Pick a curve on {specimenLabel(specimen)}. The last point is the target. Only a curve or surface semilandmark moves, and only along that curve.
      </p>
      <div className="h-56">
        <SpecimenCanvas
          meshes={[
            {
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
            },
          ]}
          landmarks={curve.map((pt, i) => ({
            id: `curve-${i}`,
            name: i === curve.length - 1 && curve.length >= 3 ? "target" : `c${i + 1}`,
            position: [pt[0], pt[1], pt[2]],
          }))}
          showLandmarks={curve.length > 0}
          showLabels={curve.length > 0}
          background="#14171b"
          exposure={1}
          lighting="studio"
          dpr={dpr}
          view="oblique"
          picking
          onPick={(point) => onCurve([...curve, point].slice(-40))}
        />
      </div>
      <SelectInput value={slideKey} onChange={(event) => onKey(event.target.value)}>
        <option value="">Choose landmark…</option>
        {keys.map((key) => (
          <option key={key} value={key}>
            {key}
          </option>
        ))}
      </SelectInput>
      <p className="text-muted">{curve.length} curve points (pick at least 3: 2+ curve points and 1 target)</p>
      <div className="flex flex-wrap gap-1">
        <Button onClick={() => void mark("curve_semilandmark")}>Mark curve semilandmark</Button>
        <Button onClick={() => void mark("fixed")}>Mark fixed</Button>
        <Button onClick={() => void slide(false)} disabled={!slideKey || curve.length < 3}>
          Preview slide
        </Button>
        <Button onClick={() => void slide(true)} disabled={!slideKey || curve.length < 3}>
          Save slid position
        </Button>
        <Button onClick={() => onCurve([])}>Clear curve</Button>
      </div>
    </div>
  );
}

function DeformedShapePlot({
  deformed,
}: {
  deformed: { label: string; points: { key: string; position: number[] }[] };
}) {
  const span = Math.max(
    ...deformed.points.flatMap((pt) => [Math.abs(pt.position[0] ?? 0), Math.abs(pt.position[1] ?? 0)]),
    0.1,
  );
  const pad = span * 1.25;
  const r = pad * 0.025;
  const fontSize = pad * 0.055;
  return (
    <div>
      <p>{deformed.label}</p>
      <svg viewBox={`${-pad} ${-pad} ${pad * 2} ${pad * 2}`} className="mt-2 h-64 w-full border border-line bg-panel">
        <line x1={-pad} x2={pad} y1={0} y2={0} stroke="#343941" strokeWidth={pad * 0.005} />
        <line x1={0} x2={0} y1={-pad} y2={pad} stroke="#343941" strokeWidth={pad * 0.005} />
        {deformed.points.map((point) => (
          <g key={point.key}>
            <circle cx={point.position[0]} cy={-point.position[1]} r={r} fill="#d1a07a" />
            <text
              x={point.position[0] + r * 1.4}
              y={-point.position[1]}
              fill="#9b968c"
              fontSize={fontSize}
            >
              {point.key.split("|")[0]}
            </text>
          </g>
        ))}
      </svg>
    </div>
  );
}

function ProcrustesResult({
  result,
  specimens,
  onSelect,
}: {
  result: Record<string, unknown>;
  specimens: Specimen[];
  onSelect: (id: string) => void;
}) {
  const sizes = Array.isArray(result.centroidSizes)
    ? (result.centroidSizes as { specimenId: string; centroidSize: number }[])
    : [];
  const pairwise = Array.isArray(result.pairwise)
    ? (result.pairwise as { a: string; b: string; procrustesDistance: number }[])
    : [];
  const missing = Array.isArray(result.missing)
    ? (result.missing as { specimenId: string; landmarks: string[] }[])
    : [];
  const labelFor = (id: string) => {
    const found = specimens.find((s) => s.id === id);
    return found ? specimenLabel(found) : id;
  };
  return (
    <div className="space-y-3">
      <p>
        {result.converged
          ? `Converged in ${String(result.iterations)} iterations.`
          : `Stopped after ${String(result.iterations)} iterations without reaching the tolerance.`}
      </p>
      <p className="text-muted">{String(result.shapeNote)}</p>
      <p className="text-muted">{String(result.ancestryNote)}</p>
      {result.warning ? <p className="text-warn">{String(result.warning)}</p> : null}
      <h3 className="text-[11px] uppercase tracking-wide text-muted">Centroid size</h3>
      {sizes.map((item) => (
        <button key={item.specimenId} className="block" onClick={() => onSelect(item.specimenId)}>
          {labelFor(item.specimenId)}: {item.centroidSize.toFixed(3)}
        </button>
      ))}
      <h3 className="text-[11px] uppercase tracking-wide text-muted">Shape distance</h3>
      {pairwise.map((item) => (
        <p key={`${item.a}-${item.b}`}>
          {labelFor(item.a)} to {labelFor(item.b)}: {item.procrustesDistance.toFixed(5)}
        </p>
      ))}
      {missing.length > 0 ? (
        <p className="text-warn">
          Some landmarks are missing and were left out of the shared set. They were not estimated.
        </p>
      ) : null}
    </div>
  );
}

function ShapePlot({
  scores,
  specimens,
  onSelect,
}: {
  scores: { specimenId: string; scores: number[] }[];
  specimens: Specimen[];
  onSelect: (id: string) => void;
}) {
  if (scores.length === 0) return null;
  const xs = scores.map((item) => item.scores[0] ?? 0);
  const ys = scores.map((item) => item.scores[1] ?? 0);
  const span = Math.max(...xs.map(Math.abs), ...ys.map(Math.abs), 1e-6);
  const labelFor = (id: string) => {
    const found = specimens.find((s) => s.id === id);
    return found ? specimenLabel(found) : id;
  };
  return (
    <svg viewBox="-1.2 -1.2 2.4 2.4" className="h-72 w-full border border-line bg-panel">
      <line x1="-1" x2="1" y1="0" y2="0" stroke="#343941" strokeWidth="0.008" />
      <line x1="0" x2="0" y1="-1" y2="1" stroke="#343941" strokeWidth="0.008" />
      {scores.map((item) => (
        <g key={item.specimenId} onClick={() => onSelect(item.specimenId)} className="cursor-pointer">
          <circle cx={(item.scores[0] ?? 0) / span} cy={-((item.scores[1] ?? 0) / span)} r="0.03" fill="#c2b29a" />
          <text x={(item.scores[0] ?? 0) / span + 0.04} y={-((item.scores[1] ?? 0) / span)} fill="#e7e4de" fontSize="0.06">
            {labelFor(item.specimenId)}
          </text>
        </g>
      ))}
    </svg>
  );
}

function landmarkRows(specimens: Specimen[]) {
  const keys = new Set<string>();
  for (const specimen of specimens) {
    for (const landmark of specimen.landmarks) keys.add(`${landmark.name}|${landmark.side}`);
  }
  return [...keys].sort().map((key) => ({
    key,
    cells: specimens.map((specimen) => {
      const found = specimen.landmarks.find((landmark) => `${landmark.name}|${landmark.side}` === key);
      return {
        placed: Boolean(found?.placed),
        landmarkClass: found?.landmarkClass ?? "fixed",
      };
    }),
  }));
}

async function exportAnalysis(id: string, setMessage: (message: string) => void) {
  try {
    const path = await save({ title: "Export analysis", filters: [{ name: "JSON", extensions: ["json"] }] });
    if (!path) return;
    const written = await api.exportAnalysisJson(id, path);
    setMessage(`Wrote ${written}.`);
  } catch (error) {
    setMessage(errText(error));
  }
}
