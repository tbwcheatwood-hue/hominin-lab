import { Badge } from "./ui";
import { formatCapacity, formatMa } from "../engine/measurements";
import type { Specimen } from "../types";

export function verification(specimen: Specimen): string {
  const value = specimen.provenance.verification_status;
  return typeof value === "string" ? value : "unspecified";
}

export function StatusBadges({ specimen }: { specimen: Specimen }) {
  const status = verification(specimen);
  const schematic = status === "schematic_illustration";
  return (
    <div className="flex flex-wrap gap-1">
      <Badge tone={schematic || status === "no_mesh_bundled" ? "warn" : "muted"}>
        {schematic ? "Schematic, not a scan" : status.replace(/_/g, " ")}
      </Badge>
      <Badge>{specimen.ageBasis.replace(/_/g, " ")}</Badge>
      <Badge>{specimen.cranialCapacityBasis.replace(/_/g, " ")}</Badge>
    </div>
  );
}

export function FactList({ specimen }: { specimen: Specimen }) {
  const morphology = specimen.morphology;
  const disclaimer = typeof morphology.disclaimer === "string" ? morphology.disclaimer : null;
  return (
    <div className="space-y-3">
      <StatusBadges specimen={specimen} />
      <p className="taxon text-lg">{specimen.taxon}</p>
      <p>{specimen.specimenCode}</p>
      <p>{formatMa(specimen.ageMinMa, specimen.ageMaxMa)}</p>
      <p className="text-muted">{specimen.ageNotes}</p>
      <p>{formatCapacity(specimen.cranialCapacitySpecimen, specimen.cranialCapacityMin, specimen.cranialCapacityMax, specimen.cranialCapacityBasis)}</p>
      <p className="text-muted">{specimen.cranialCapacityNotes}</p>
      <p>
        {[specimen.discovery.location, specimen.discovery.region, specimen.discovery.country].filter(Boolean).join(", ") || "Locality not stored"}
        {specimen.discovery.year ? ` · ${specimen.discovery.year}` : ""}
      </p>
      <p className="text-muted">{specimen.discovery.discoverer}</p>
      {disclaimer ? <p className="text-muted">{disclaimer}</p> : null}
      <p>{specimen.certaintyNotes}</p>
      {Array.isArray(morphology.diagnostic_features) ? (
        <ul className="list-disc space-y-1 pl-4">
          {morphology.diagnostic_features.filter((item): item is string => typeof item === "string").map((item) => (
            <li key={item}>{item}</li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
