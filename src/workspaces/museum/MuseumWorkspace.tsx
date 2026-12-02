import { useMemo, useState } from "react";
import { FactList } from "../../components/facts";
import { SpecimenCanvas } from "../../components/viewer/SpecimenCanvas";
import { Button } from "../../components/ui";
import { assetUrl } from "../../services/api";
import { useSession } from "../../stores/session";
import { activeMesh, specimenLabel, type Specimen } from "../../types";

export function MuseumWorkspace() {
  const data = useSession((state) => state.data);
  const selectedId = useSession((state) => state.selectedId);
  const select = useSession((state) => state.select);
  const setWorkspace = useSession((state) => state.setWorkspace);
  const [view, setView] = useState("oblique");
  const ordered = useMemo(() => chronological(data?.specimens ?? []), [data]);
  const specimen = data?.specimens.find((item) => item.id === selectedId) ?? ordered[0] ?? null;
  const index = ordered.findIndex((item) => item.id === specimen?.id);
  const mesh = activeMesh(specimen);
  const references = data?.references.filter((item) => specimen && item.specimenIds.includes(specimen.id)) ?? [];
  return (
    <div className="grid h-full grid-cols-[220px_1fr_320px]">
      <aside className="overflow-auto border-r border-line">
        {ordered.map((item) => (
          <button
            key={item.id}
            className={`block w-full border-b border-line px-3 py-2 text-left ${item.id === specimen?.id ? "bg-panel-2" : ""}`}
            onClick={() => void select(item.id)}
          >
            <span className="taxon">{item.taxon}</span>
            <span className="block text-muted">{specimenLabel(item)}</span>
          </button>
        ))}
      </aside>
      <div className="relative min-w-0">
        {mesh ? (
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
            background="#171a1e"
            exposure={1}
            lighting="studio"
            dpr={1.25}
            view={view}
          />
        ) : (
          <div className="flex h-full items-center px-8 text-muted">
            No cranial mesh is bundled for this specimen. AL 288-1 is a partial skeleton, and a complete cranium is not implied.
          </div>
        )}
        <div className="absolute bottom-3 left-3 flex gap-1">
          {["front", "left", "superior", "oblique"].map((item) => (
            <Button key={item} onClick={() => setView(item)}>{item}</Button>
          ))}
        </div>
      </div>
      <aside className="overflow-auto border-l border-line p-3">
        {specimen ? <FactList specimen={specimen} /> : null}
        <div className="mt-4 flex gap-2">
          <Button onClick={() => index > 0 && void select(ordered[index - 1].id)} disabled={index <= 0}>Older</Button>
          <Button onClick={() => index < ordered.length - 1 && void select(ordered[index + 1].id)} disabled={index < 0 || index >= ordered.length - 1}>Later</Button>
        </div>
        <p className="mt-2 text-muted">Ordered by the older bound of each stored age range. This is not a lineage.</p>
        <h3 className="mt-4 text-[11px] uppercase tracking-wide text-muted">Local references</h3>
        {references.length === 0 ? <p className="text-muted">No local bibliographic record is linked.</p> : references.map((item) => (
          <p key={item.id} className="mt-2">{item.citation ?? item.title}</p>
        ))}
        <Button className="mt-4" onClick={() => setWorkspace("docent")}>Ask the docent about this specimen</Button>
      </aside>
    </div>
  );
}

function chronological(specimens: Specimen[]): Specimen[] {
  return [...specimens].sort((a, b) => (b.ageMaxMa ?? -1) - (a.ageMaxMa ?? -1));
}
