import { useMemo, useState } from "react";
import { spanWidth } from "../../engine/timeline";
import { formatCapacity, formatMa } from "../../engine/measurements";
import { useSession } from "../../stores/session";

const LEGEND = [
  ["taxonomic_classification", "Rank membership. Not ancestry."],
  ["supported_hypothesis", "A supported relationship. Read the note before calling it ancestry."],
  ["debated", "Published disagreement or an unresolved placement."],
  ["speculative_ancestry", "A proposed ancestor-descendant link that is not established."],
] as const;

export function EvolutionWorkspace() {
  const data = useSession((state) => state.data);
  const [tab, setTab] = useState<"timeline" | "phylogeny">("timeline");
  const [viewMin, setViewMin] = useState(0);
  const [viewMax, setViewMax] = useState(7.5);
  const [group, setGroup] = useState<"taxon" | "region">("taxon");
  const [selected, setSelected] = useState<string | null>(null);
  const [tree, setTree] = useState(data?.phylogenyViews[0]?.id ?? "taxonomic_classification");
  const taxon = data?.taxa.find((item) => item.id === selected) ?? null;
  const range = data?.ranges.find((item) => item.taxonId === selected);
  const specimens = data?.specimens.filter((item) => item.taxonId === selected) ?? [];
  const view = data?.phylogenyViews.find((item) => item.id === tree) ?? data?.phylogenyViews[0];
  const edges = data?.relationships.filter((item) => item.hypothesisSet === view?.id) ?? [];
  const rows = useMemo(() => {
    const source = data?.ranges ?? [];
    return [...source].sort((a, b) => (b.maxMa ?? 0) - (a.maxMa ?? 0));
  }, [data]);
  return (
    <div className="grid h-full grid-cols-[1fr_320px]">
      <div className="min-h-0 overflow-auto p-4">
        <div className="mb-3 flex gap-2">
          <button className={tab === "timeline" ? "border border-line px-2 py-1" : "px-2 py-1 text-muted"} onClick={() => setTab("timeline")}>Timeline</button>
          <button className={tab === "phylogeny" ? "border border-line px-2 py-1" : "px-2 py-1 text-muted"} onClick={() => setTab("phylogeny")}>Phylogeny</button>
          {tab === "timeline" ? (
            <>
              <label className="text-muted">Older bound <input type="number" className="w-16 border border-line bg-canvas px-1" value={viewMax} step="0.1" onChange={(event) => setViewMax(Number(event.target.value))} /></label>
              <label className="text-muted">Younger bound <input type="number" className="w-16 border border-line bg-canvas px-1" value={viewMin} step="0.1" onChange={(event) => setViewMin(Number(event.target.value))} /></label>
              <button className="text-muted" onClick={() => setGroup(group === "taxon" ? "region" : "taxon")}>Group: {group}</button>
            </>
          ) : (
            <select className="border border-line bg-canvas px-2" value={view?.id ?? ""} onChange={(event) => setTree(event.target.value)}>
              {data?.phylogenyViews.map((item) => <option key={item.id} value={item.id}>{item.title}</option>)}
            </select>
          )}
        </div>
        {tab === "timeline" ? (
          <div className="relative border border-line">
            <div className="flex h-8 border-b border-line text-[11px] text-muted">
              {data?.periods.filter((period) => period.parentId == null).map((period) => {
                const box = spanWidth({ minMa: period.minMa, maxMa: period.maxMa }, viewMin, viewMax);
                if (!box) return null;
                return <div key={period.id} className="absolute top-0 flex h-8 items-center border-l border-line pl-1" style={{ left: `${box.left}%`, width: `${box.width}%` }}>{period.name}</div>;
              })}
            </div>
            <div className="mt-8 space-y-2 p-3">
              {rows.map((item) => {
                const owner = data?.taxa.find((taxon) => taxon.id === item.taxonId);
                const box = spanWidth({ minMa: item.minMa, maxMa: item.maxMa }, viewMin, viewMax);
                if (!box || !owner) return null;
                const region = group === "region" ? owner.distribution ?? "Distribution not stored" : owner.rank;
                return (
                  <button key={item.id} className="relative block h-8 w-full text-left" onClick={() => setSelected(item.taxonId)}>
                    <span className="absolute left-0 top-0 w-40 truncate text-muted">{region}</span>
                    <span className="absolute left-40 right-0 top-2 h-3 bg-panel-2">
                      <span className="absolute top-0 h-3 bg-accent/80" style={{ left: `${box.left}%`, width: `${box.width}%` }} />
                    </span>
                    <span className="absolute left-44 top-0 taxon text-[12px]">{owner.scientificName}</span>
                  </button>
                );
              })}
            </div>
          </div>
        ) : (
          <div>
            <p className="mb-3 text-muted">{view?.disclaimer}</p>
            <svg viewBox="0 0 100 100" className="h-[520px] w-full border border-line bg-panel">
              {edges.map((edge) => {
                const from = view?.layout.nodes?.find((node) => node.taxonId === edge.sourceTaxonId);
                const to = view?.layout.nodes?.find((node) => node.taxonId === edge.targetTaxonId);
                if (!from || !to) return null;
                const dash = edge.relationshipType === "debated" ? "1.2 0.8" : edge.relationshipType === "speculative_ancestry" ? "0.4 0.7" : undefined;
                return <line key={edge.id} x1={from.x} y1={from.y} x2={to.x} y2={to.y} stroke={edge.relationshipType === "supported_hypothesis" ? "#c2b29a" : "#8d887e"} strokeWidth="0.35" strokeDasharray={dash} />;
              })}
              {view?.layout.nodes?.map((node) => {
                const taxon = data?.taxa.find((item) => item.id === node.taxonId);
                return (
                  <g key={node.taxonId} onClick={() => setSelected(node.taxonId)} className="cursor-pointer">
                    <circle cx={node.x} cy={node.y} r="1.1" fill="#c2b29a" />
                    <text x={node.x + 1.6} y={node.y + 0.5} fill="#e7e4de" fontSize="2.1">{taxon?.scientificName}</text>
                  </g>
                );
              })}
            </svg>
            <ul className="mt-3 space-y-1 text-muted">
              {LEGEND.map(([type, text]) => <li key={type}><span className="text-ink">{type.replace(/_/g, " ")}.</span> {text}</li>)}
            </ul>
          </div>
        )}
      </div>
      <aside className="overflow-auto border-l border-line p-3">
        {taxon ? (
          <div className="space-y-2">
            <p className="taxon text-lg">{taxon.scientificName}</p>
            <p className="text-muted">{taxon.rank}</p>
            <p>{taxon.description}</p>
            <p>{range ? formatMa(range.minMa, range.maxMa) : "No species range is stored."}</p>
            <p className="text-muted">{range?.notes ?? taxon.uncertaintyNotes}</p>
            <p>{taxon.distribution ?? "Distribution not stored."}</p>
            <h3 className="text-[11px] uppercase tracking-wide text-muted">Specimens in the library</h3>
            {specimens.length === 0 ? <p>No specimen is bundled. Homo sapiens is included only as taxonomic context.</p> : specimens.map((item) => (
              <p key={item.id}>{item.specimenCode}: {formatCapacity(item.cranialCapacitySpecimen, item.cranialCapacityMin, item.cranialCapacityMax, item.cranialCapacityBasis)}</p>
            ))}
            <h3 className="text-[11px] uppercase tracking-wide text-muted">Relationships in this view</h3>
            {edges.filter((edge) => edge.sourceTaxonId === taxon.id || edge.targetTaxonId === taxon.id).map((edge) => (
              <p key={edge.id}><span className="text-ink">{edge.relationshipType.replace(/_/g, " ")}.</span> {edge.notes}</p>
            ))}
          </div>
        ) : <p className="text-muted">Select a taxon. Bars are stored ranges, not false point dates.</p>}
      </aside>
    </div>
  );
}
