import { useMemo, useState } from "react";
import { formatCapacity, formatMa } from "../../engine/measurements";
import { spanWidth } from "../../engine/timeline";
import { useSession } from "../../stores/session";
import { specimenLabel } from "../../types";

const LEGEND = [
  ["taxonomic_classification", "Rank membership. Not ancestry."],
  ["supported_hypothesis", "A supported relationship. Read the note before calling it ancestry."],
  ["debated", "Published disagreement or an unresolved placement."],
  ["speculative_ancestry", "A proposed ancestor-descendant link that is not established."],
] as const;

function nodeTaxonId(node: { taxonId?: string; taxon_id?: string }): string {
  return node.taxonId ?? node.taxon_id ?? "";
}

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
  const nodes = view?.layout.nodes ?? [];
  const validRange = Number.isFinite(viewMin) && Number.isFinite(viewMax) && viewMax > viewMin;
  const rows = useMemo(() => {
    const source = data?.ranges ?? [];
    return [...source].sort((a, b) => (b.maxMa ?? 0) - (a.maxMa ?? 0));
  }, [data]);

  return (
    <div className="grid h-full grid-cols-[1fr_320px]">
      <div className="min-h-0 overflow-auto p-4">
        <div className="mb-3 flex flex-wrap items-center gap-2">
          <button
            className={tab === "timeline" ? "border border-line bg-panel-2 px-2 py-1" : "px-2 py-1 text-muted"}
            onClick={() => setTab("timeline")}
          >
            Timeline
          </button>
          <button
            className={tab === "phylogeny" ? "border border-line bg-panel-2 px-2 py-1" : "px-2 py-1 text-muted"}
            onClick={() => setTab("phylogeny")}
          >
            Phylogeny
          </button>
          {tab === "timeline" ? (
            <>
              <label className="text-muted">
                Older bound (Ma){" "}
                <input
                  type="number"
                  className="w-16 border border-line bg-canvas px-1"
                  value={viewMax}
                  step="0.1"
                  min="0"
                  onChange={(event) => setViewMax(Number(event.target.value))}
                />
              </label>
              <label className="text-muted">
                Younger bound (Ma){" "}
                <input
                  type="number"
                  className="w-16 border border-line bg-canvas px-1"
                  value={viewMin}
                  step="0.1"
                  min="0"
                  onChange={(event) => setViewMin(Number(event.target.value))}
                />
              </label>
              <button
                className="border border-line px-2 py-1 text-muted"
                onClick={() => setGroup(group === "taxon" ? "region" : "taxon")}
              >
                Group: {group}
              </button>
            </>
          ) : (
            <select
              className="border border-line bg-canvas px-2 py-1"
              value={view?.id ?? ""}
              onChange={(event) => setTree(event.target.value)}
            >
              {data?.phylogenyViews.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.title}
                </option>
              ))}
            </select>
          )}
        </div>
        {tab === "timeline" ? (
          !validRange ? (
            <p className="border border-line p-3 text-warn">
              Older bound must be greater than younger bound to draw the geological scale.
            </p>
          ) : (
            <div className="border border-line">
              <div className="relative flex h-8 border-b border-line text-[11px] text-muted">
                <div className="flex w-44 shrink-0 items-center border-r border-line px-3">
                  {group === "region" ? "Distribution" : "Rank"}
                </div>
                <div className="relative flex-1 overflow-hidden">
                  {data?.periods
                    .filter((period) => period.parentId == null)
                    .map((period) => {
                      const box = spanWidth({ minMa: period.minMa, maxMa: period.maxMa }, viewMin, viewMax);
                      if (!box) return null;
                      return (
                        <div
                          key={period.id}
                          className="absolute top-0 flex h-8 items-center overflow-hidden border-l border-line pl-1 whitespace-nowrap"
                          style={{ left: `${box.left}%`, width: `${box.width}%` }}
                          title={`${period.name} (${period.maxMa}–${period.minMa} Ma)`}
                        >
                          {period.name}
                        </div>
                      );
                    })}
                </div>
              </div>
              <div className="space-y-2 py-3">
                {rows.map((item) => {
                  const owner = data?.taxa.find((t) => t.id === item.taxonId);
                  const box = spanWidth({ minMa: item.minMa, maxMa: item.maxMa }, viewMin, viewMax);
                  if (!box || !owner) return null;
                  const label = group === "region" ? owner.distribution ?? "Distribution not stored" : owner.rank;
                  const active = selected === item.taxonId;
                  return (
                    <button
                      key={item.id}
                      className={`flex h-9 w-full items-center text-left ${active ? "bg-panel-2" : ""}`}
                      onClick={() => setSelected(item.taxonId)}
                    >
                      <span className="w-44 shrink-0 truncate px-3 text-muted" title={label}>
                        {label}
                      </span>
                      <span className="relative mr-3 flex-1">
                        <span className="block h-3 bg-panel-2">
                          <span
                            className="absolute top-0 h-3 bg-accent/80"
                            style={{ left: `${box.left}%`, width: `${box.width}%` }}
                          />
                        </span>
                        <span className="taxon mt-0.5 block text-[12px]">
                          {owner.scientificName}{" "}
                          <span className="font-sans text-[11px] not-italic text-muted">
                            ({formatMa(item.minMa, item.maxMa)})
                          </span>
                        </span>
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )
        ) : (
          <div>
            <p className="mb-3 text-muted">{view?.disclaimer}</p>
            <svg viewBox="0 0 118 100" className="h-[520px] w-full border border-line bg-panel">
              {edges.map((edge) => {
                const from = nodes.find((node) => nodeTaxonId(node) === edge.sourceTaxonId);
                const to = nodes.find((node) => nodeTaxonId(node) === edge.targetTaxonId);
                if (!from || !to) return null;
                const dash =
                  edge.relationshipType === "debated"
                    ? "1.4 0.9"
                    : edge.relationshipType === "speculative_ancestry"
                      ? "0.5 0.8"
                      : undefined;
                return (
                  <line
                    key={edge.id}
                    x1={from.x}
                    y1={from.y}
                    x2={to.x}
                    y2={to.y}
                    stroke={edge.relationshipType === "supported_hypothesis" ? "#c2b29a" : "#8d887e"}
                    strokeWidth="0.4"
                    strokeDasharray={dash}
                  />
                );
              })}
              {nodes.map((node) => {
                const id = nodeTaxonId(node);
                const itemTaxon = data?.taxa.find((item) => item.id === id);
                const isSelected = selected === id;
                return (
                  <g key={id || `${node.x}-${node.y}`} onClick={() => id && setSelected(id)} className="cursor-pointer">
                    <circle
                      cx={node.x}
                      cy={node.y}
                      r={isSelected ? "1.6" : "1.15"}
                      fill={isSelected ? "#e7e4de" : "#c2b29a"}
                      stroke={isSelected ? "#d1a07a" : "none"}
                      strokeWidth="0.4"
                    />
                    <text
                      x={node.x + 1.8}
                      y={node.y + 0.6}
                      fill={isSelected ? "#ffffff" : "#e7e4de"}
                      fontSize="2.2"
                    >
                      {itemTaxon?.scientificName ?? id}
                    </text>
                  </g>
                );
              })}
            </svg>
            <ul className="mt-3 space-y-1 text-muted">
              {LEGEND.map(([type, text]) => (
                <li key={type}>
                  <span className="text-ink">{type.replace(/_/g, " ")}.</span> {text}
                </li>
              ))}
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
            {specimens.length === 0 ? (
              <p className="text-muted">
                {taxon.id === "taxon-homo-sapiens"
                  ? "No specimen is bundled. Homo sapiens is included only as taxonomic context."
                  : "No specimens in the library are directly assigned to this taxon."}
              </p>
            ) : (
              specimens.map((item) => (
                <p key={item.id}>
                  {specimenLabel(item)}:{" "}
                  {formatCapacity(
                    item.cranialCapacitySpecimen,
                    item.cranialCapacityMin,
                    item.cranialCapacityMax,
                    item.cranialCapacityBasis,
                  )}
                </p>
              ))
            )}
            <h3 className="text-[11px] uppercase tracking-wide text-muted">Relationships in this view</h3>
            {edges
              .filter((edge) => edge.sourceTaxonId === taxon.id || edge.targetTaxonId === taxon.id)
              .map((edge) => (
                <p key={edge.id}>
                  <span className="text-ink">{edge.relationshipType.replace(/_/g, " ")}.</span> {edge.notes}
                </p>
              ))}
          </div>
        ) : (
          <p className="text-muted">Select a taxon. Bars are stored ranges, not false point dates.</p>
        )}
      </aside>
    </div>
  );
}
