import { useRef, useState } from "react";
import * as THREE from "three";
import { Button, Field, Notice, SelectInput, TextInput } from "../../components/ui";
import { SpecimenCanvas, type ViewerHandle } from "../../components/viewer/SpecimenCanvas";
import { resolveDpr } from "../../engine/gpu";
import { api, assetUrl } from "../../services/api";
import { useSession } from "../../stores/session";
import { activeMesh, specimenLabel, type RenderMode, type Specimen } from "../../types";

type Manual = {
  tx: number;
  ty: number;
  tz: number;
  rx: number;
  ry: number;
  rz: number;
  scale: number;
  lock: "none" | "x" | "y" | "z";
};

type Slot = {
  specimenId: string;
  color: string;
  opacity: number;
  visible: boolean;
  mode: RenderMode;
  matrix: number[] | null;
  manual: Manual;
  status: string;
};

const IDENTITY_MANUAL: Manual = { tx: 0, ty: 0, tz: 0, rx: 0, ry: 0, rz: 0, scale: 1, lock: "none" };
const COLORS = ["#cbbfaa", "#8fb3c9", "#d1a07a", "#8eae98"];
const SLOT_MODES: RenderMode[] = ["bone", "surface", "original", "wireframe", "xray", "normals", "vertex"];

function errText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function ComparativeWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const setMessage = useSession((state) => state.setMessage);
  const [slots, setSlots] = useState<Slot[]>([]);
  const [layout, setLayout] = useState<"side" | "overlay">("side");
  const [sync, setSync] = useState(true);
  const [view, setView] = useState("oblique");
  const [viewSeq, setViewSeq] = useState(0);
  const [name, setName] = useState("Comparison");
  const refs = useRef(new Map<string, ViewerHandle | null>());
  const overlayRef = useRef<ViewerHandle>(null);
  const dpr = resolveDpr(data?.settings);

  function chooseView(next: string) {
    setView(next);
    setViewSeq((v) => v + 1);
  }

  function add(specimenId: string) {
    if (!specimenId || slots.length >= 4 || slots.some((slot) => slot.specimenId === specimenId)) return;
    setSlots([
      ...slots,
      {
        specimenId,
        color: COLORS[slots.length % COLORS.length],
        opacity: slots.length === 0 ? 1 : 0.55,
        visible: true,
        mode: "bone",
        matrix: null,
        manual: { ...IDENTITY_MANUAL },
        status: "unaligned",
      },
    ]);
  }

  function removeSlot(index: number) {
    const removed = slots[index];
    if (removed) refs.current.delete(removed.specimenId);
    setSlots(slots.filter((_, slotIndex) => slotIndex !== index));
  }

  function update(index: number, patch: Partial<Slot>) {
    setSlots((current) =>
      current.map((slot, slotIndex) => (slotIndex === index ? { ...slot, ...patch } : slot)),
    );
  }

  async function align(index: number, method: "centroid" | "kabsch" | "icp") {
    const sourceSlot = slots[index];
    const targetSlot = slots[0];
    const sourceSpecimen = data?.specimens.find((item) => item.id === sourceSlot?.specimenId);
    const targetSpecimen = data?.specimens.find((item) => item.id === targetSlot?.specimenId);
    if (!sourceSpecimen || !targetSpecimen || index === 0) return;
    try {
      let source: number[][] = [];
      let target: number[][] = [];
      if (method === "kabsch") {
        const pairs = paired(sourceSpecimen, targetSpecimen);
        if (pairs.length < 3) {
          setMessage("Landmark alignment needs three shared placed landmarks. Nothing was moved.");
          return;
        }
        source = pairs.map((pair) => pair.source);
        target = pairs.map((pair) => pair.target);
      } else {
        const sourceMesh = activeMesh(sourceSpecimen);
        const targetMesh = activeMesh(targetSpecimen);
        const sourceHandle = layout === "overlay" ? overlayRef.current : refs.current.get(sourceSlot.specimenId);
        const targetHandle = layout === "overlay" ? overlayRef.current : refs.current.get(targetSlot.specimenId);
        if (!sourceMesh || !targetMesh || !sourceHandle || !targetHandle) {
          setMessage("Both specimens need loaded meshes before running point alignment.");
          return;
        }
        source = sourceHandle.sample(sourceMesh.id, 2000);
        target = targetHandle.sampleWorld(targetMesh.id, 2000);
        if (source.length < 3 || target.length < 3) {
          setMessage("Wait for both meshes to finish loading before aligning.");
          return;
        }
      }
      const result = await api.alignPoints({ method, source, target, uniformScale: false });
      update(index, { matrix: result.matrix, status: result.status });
      setMessage(`${result.status}. RMS ${result.rms.toFixed(2)} mm. ${result.warning ?? ""}`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  function heatmap() {
    const source = slots[1];
    const target = slots[0];
    if (!source || !target || !overlayRef.current) return;
    const sourceMesh = activeMesh(data?.specimens.find((item) => item.id === source.specimenId) ?? null);
    const targetMesh = activeMesh(data?.specimens.find((item) => item.id === target.specimenId) ?? null);
    if (!sourceMesh || !targetMesh) {
      setMessage("Both the reference and second specimen need meshes to compute nearest-point colors.");
      return;
    }
    // Use world coordinates so the active alignment & view transforms are evaluated accurately.
    const cloud = overlayRef.current.sampleWorld(targetMesh.id, 2500);
    const painted = overlayRef.current.paint(sourceMesh.id, cloud, true);
    if (!painted) {
      setMessage("Wait for both meshes to load before painting nearest-point colors.");
      return;
    }
    update(1, { mode: "vertex" });
    setMessage(
      `Nearest-point residual (current view alignment): mean ${painted.mean.toFixed(2)} mm, max ${painted.max.toFixed(2)} mm. This is geometric distance after alignment, not relatedness.`,
    );
  }

  async function saveSession() {
    try {
      const id = await api.saveComparison({ name, payload: { layout, sync, slots } });
      await reload();
      setMessage(`Saved comparison ${id}. Specimen files were not modified.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function removeSession(id: string) {
    try {
      await api.deleteComparison(id);
      await reload();
      setMessage("Deleted saved comparison session.");
    } catch (error) {
      setMessage(errText(error));
    }
  }

  const slotEntries = slots.map((slot) => {
    const specimen = data?.specimens.find((item) => item.id === slot.specimenId) ?? null;
    const mesh = activeMesh(specimen);
    const viewMesh = mesh
      ? {
          key: mesh.id,
          url: assetUrl(mesh.absolutePath),
          format: mesh.format,
          scaleMm: mesh.scaleMm,
          color: slot.color,
          opacity: slot.opacity,
          mode: slot.mode,
          visible: slot.visible,
          matrix: viewMatrix(slot.matrix, slot.manual ?? IDENTITY_MANUAL),
          roughness: 0.82,
          metalness: 0,
        }
      : null;
    return { slot, specimen, viewMesh };
  });

  const overlayMeshes = slotEntries
    .map((entry) => entry.viewMesh)
    .filter((mesh): mesh is NonNullable<typeof mesh> => mesh != null);

  return (
    <div className="grid h-full grid-cols-[290px_1fr]">
      <aside className="space-y-3 overflow-auto border-r border-line p-3">
        <Field label="Add specimen">
          <SelectInput value="" onChange={(event) => add(event.target.value)}>
            <option value="">Choose…</option>
            {data?.specimens.map((item) => (
              <option key={item.id} value={item.id}>
                {specimenLabel(item)}
              </option>
            ))}
          </SelectInput>
        </Field>
        <div className="flex gap-1">
          <Button variant={layout === "side" ? "solid" : "ghost"} onClick={() => setLayout("side")}>
            Side by side
          </Button>
          <Button variant={layout === "overlay" ? "solid" : "ghost"} onClick={() => setLayout("overlay")}>
            Overlay
          </Button>
        </div>
        <label className="flex gap-2">
          <input type="checkbox" checked={sync} onChange={(event) => setSync(event.target.checked)} />
          Synchronize cameras
        </label>
        {slotEntries.map(({ slot, specimen }, index) => (
          <div key={slot.specimenId} className="space-y-1.5 border border-line p-2">
            <div className="flex items-center justify-between gap-2">
              <p className="truncate">{specimen ? specimenLabel(specimen) : slot.specimenId}</p>
              <Button onClick={() => removeSlot(index)}>Remove</Button>
            </div>
            <p className="text-muted">{slot.status}</p>
            <div className="flex items-center gap-2">
              <label className="flex items-center gap-1 text-muted">
                <input
                  type="checkbox"
                  checked={slot.visible}
                  onChange={(event) => update(index, { visible: event.target.checked })}
                />
                Visible
              </label>
              <SelectInput
                value={slot.mode}
                onChange={(event) => update(index, { mode: event.target.value as RenderMode })}
              >
                {SLOT_MODES.map((m) => (
                  <option key={m} value={m}>
                    {m}
                  </option>
                ))}
              </SelectInput>
            </div>
            <Field label={`Opacity (${slot.opacity.toFixed(2)})`}>
              <input
                type="range"
                min="0.15"
                max="1"
                step="0.01"
                value={slot.opacity}
                onChange={(event) => update(index, { opacity: Number(event.target.value) })}
              />
            </Field>
            {index > 0 ? (
              <div className="flex flex-wrap gap-1">
                <Button onClick={() => void align(index, "centroid")}>Centroids</Button>
                <Button onClick={() => void align(index, "kabsch")}>Landmarks</Button>
                <Button onClick={() => void align(index, "icp")}>ICP sample</Button>
                <Button onClick={() => update(index, { matrix: null, status: "unaligned" })}>
                  Reset alignment
                </Button>
              </div>
            ) : (
              <p className="text-muted">Reference specimen. Others move toward it.</p>
            )}
            <ManualFields manual={slot.manual ?? IDENTITY_MANUAL} onChange={(manual) => update(index, { manual })} />
          </div>
        ))}
        {layout === "overlay" ? (
          <Button onClick={heatmap} disabled={slots.length < 2}>
            Nearest-point colors
          </Button>
        ) : null}
        <TextInput value={name} onChange={(event) => setName(event.target.value)} />
        <Button onClick={() => void saveSession()} disabled={slots.length < 2}>
          Save session
        </Button>
        <Notice>
          Alignment is a view matrix. Original files stay archived. ICP RMS is a nearest-point residual, not homology or relatedness.
        </Notice>
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Saved sessions</h3>
        {data?.comparisons.map((session) => (
          <div key={session.id} className="flex items-center gap-1">
            <button
              className="min-w-0 flex-1 truncate border border-line px-2 py-1 text-left"
              onClick={() => {
                const payload = session.payload;
                if (payload.layout === "side" || payload.layout === "overlay") setLayout(payload.layout);
                if (typeof payload.sync === "boolean") setSync(payload.sync);
                if (Array.isArray(payload.slots)) {
                  setSlots(
                    (payload.slots as Slot[]).map((slot) => ({
                      ...slot,
                      manual: slot.manual ?? { ...IDENTITY_MANUAL },
                    })),
                  );
                }
              }}
            >
              {session.name}
            </button>
            <Button onClick={() => void removeSession(session.id)}>×</Button>
          </div>
        ))}
      </aside>
      <div className="relative min-h-0">
        {slots.length === 0 ? (
          <div className="flex h-full items-center justify-center p-8 text-muted">
            Add two or more specimens from the left panel to compare side by side or overlaid.
          </div>
        ) : layout === "overlay" ? (
          <SpecimenCanvas
            ref={overlayRef}
            meshes={overlayMeshes}
            background="#14171b"
            exposure={1}
            lighting="studio"
            dpr={dpr}
            view={view}
            viewSeq={viewSeq}
            sync={false}
          />
        ) : (
          <div
            className="grid h-full gap-px bg-line"
            style={{ gridTemplateColumns: `repeat(${Math.max(slotEntries.length, 1)}, minmax(0, 1fr))` }}
          >
            {slotEntries.map(({ slot, specimen, viewMesh }) =>
              viewMesh ? (
                <div key={slot.specimenId} className="relative min-h-0 bg-canvas">
                  <SpecimenCanvas
                    ref={(handle) => {
                      refs.current.set(slot.specimenId, handle);
                    }}
                    meshes={[viewMesh]}
                    background="#14171b"
                    exposure={1}
                    lighting="studio"
                    dpr={Math.min(dpr, 1.5)}
                    view={view}
                    viewSeq={viewSeq}
                    sync={sync}
                    syncId={`slot-${slot.specimenId}`}
                  />
                  <span className="pointer-events-none absolute left-2 top-2 bg-canvas/80 px-2 py-0.5 text-[11px] text-muted">
                    {specimen ? specimenLabel(specimen) : slot.specimenId}
                  </span>
                </div>
              ) : (
                <div key={slot.specimenId} className="flex h-full items-center justify-center bg-canvas p-4 text-muted">
                  {specimen ? `${specimenLabel(specimen)}: no mesh attached.` : "No mesh attached."}
                </div>
              ),
            )}
          </div>
        )}
        {slots.length > 0 ? (
          <div className="absolute bottom-3 left-3 flex gap-1">
            {["front", "left", "superior", "oblique"].map((item) => (
              <Button key={item} variant={view === item ? "solid" : "ghost"} onClick={() => chooseView(item)}>
                {item}
              </Button>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

function viewMatrix(alignment: number[] | null, manual: Manual): number[] | null {
  const untouched =
    !alignment &&
    manual.tx === 0 &&
    manual.ty === 0 &&
    manual.tz === 0 &&
    manual.rx === 0 &&
    manual.ry === 0 &&
    manual.rz === 0 &&
    manual.scale === 1;
  if (untouched) return null;
  const align = new THREE.Matrix4();
  if (alignment && alignment.length === 16) align.fromArray(alignment);
  const rotation = { ...manual };
  if (manual.lock === "x") {
    rotation.ry = 0;
    rotation.rz = 0;
  } else if (manual.lock === "y") {
    rotation.rx = 0;
    rotation.rz = 0;
  } else if (manual.lock === "z") {
    rotation.rx = 0;
    rotation.ry = 0;
  }
  const scale = Number.isFinite(manual.scale) && manual.scale > 0 ? manual.scale : 1;
  const manualMatrix = new THREE.Matrix4().compose(
    new THREE.Vector3(manual.tx, manual.ty, manual.tz),
    new THREE.Quaternion().setFromEuler(
      new THREE.Euler(
        THREE.MathUtils.degToRad(rotation.rx),
        THREE.MathUtils.degToRad(rotation.ry),
        THREE.MathUtils.degToRad(rotation.rz),
      ),
    ),
    new THREE.Vector3(scale, scale, scale),
  );
  return manualMatrix.multiply(align).toArray();
}

function ManualFields({ manual, onChange }: { manual: Manual; onChange: (manual: Manual) => void }) {
  const field = (key: "tx" | "ty" | "tz" | "rx" | "ry" | "rz" | "scale", label: string, step = "1", min?: string) => (
    <label className="text-muted">
      {label}
      <input
        className="ml-1 w-14 border border-line bg-canvas px-1"
        type="number"
        step={step}
        min={min}
        value={Number(manual[key])}
        onChange={(event) => {
          const parsed = Number(event.target.value);
          if (!Number.isFinite(parsed)) return;
          if (key === "scale" && parsed <= 0) return;
          onChange({ ...manual, [key]: parsed });
        }}
      />
    </label>
  );
  return (
    <div className="space-y-1">
      <div className="flex flex-wrap gap-1">
        {field("tx", "X")}
        {field("ty", "Y")}
        {field("tz", "Z")}
      </div>
      <div className="flex flex-wrap gap-1">
        {field("rx", "Rx")}
        {field("ry", "Ry")}
        {field("rz", "Rz")}
      </div>
      {field("scale", "Scale", "0.05", "0.05")}
      <SelectInput
        value={manual.lock}
        onChange={(event) => onChange({ ...manual, lock: event.target.value as Manual["lock"] })}
      >
        <option value="none">Rotation unlocked</option>
        <option value="x">Lock rotation to X</option>
        <option value="y">Lock rotation to Y</option>
        <option value="z">Lock rotation to Z</option>
      </SelectInput>
      <Button onClick={() => onChange({ ...IDENTITY_MANUAL })}>Reset manual transform</Button>
    </div>
  );
}

function paired(source: Specimen, target: Specimen) {
  const pairs: { source: number[]; target: number[] }[] = [];
  for (const landmark of source.landmarks) {
    if (landmark.x == null || landmark.y == null || landmark.z == null) continue;
    const match = target.landmarks.find(
      (item) => item.name === landmark.name && item.side === landmark.side && item.x != null,
    );
    if (!match || match.x == null || match.y == null || match.z == null) continue;
    pairs.push({
      source: [landmark.x, landmark.y, landmark.z],
      target: [match.x, match.y, match.z],
    });
  }
  return pairs;
}
