export type LandmarkPoint = {
  name: string;
  side: string;
  x: number | null;
  y: number | null;
  z: number | null;
};

export type NamedMeasurement = {
  id: string;
  name: string;
  note: string;
  from: [string, string];
  to: [string, string];
};

export const NAMED_MEASUREMENTS: NamedMeasurement[] = [
  {
    id: "glabella_inion",
    name: "Glabella–inion chord",
    note: "Straight chord. This is not standard cranial length GOL unless inion is the opisthocranion of this specimen.",
    from: ["glabella", "midline"],
    to: ["inion", "midline"],
  },
  {
    id: "euryon_breadth",
    name: "Euryon breadth",
    note: "Chord between left and right euryon. Use it as maximum cranial breadth only if both points were placed at euryon.",
    from: ["euryon", "left"],
    to: ["euryon", "right"],
  },
  {
    id: "bregma_basion",
    name: "Bregma–basion height",
    note: "Chord from bregma to basion.",
    from: ["bregma", "midline"],
    to: ["basion", "midline"],
  },
  {
    id: "nasion_prosthion",
    name: "Nasion–prosthion height",
    note: "Upper facial height chord. It is not a complete facial height to gnathion.",
    from: ["nasion", "midline"],
    to: ["prosthion", "midline"],
  },
  {
    id: "zygion_breadth",
    name: "Zygion breadth",
    note: "Bizygomatic chord between left and right zygion.",
    from: ["zygion", "left"],
    to: ["zygion", "right"],
  },
  {
    id: "basion_opisthion",
    name: "Basion–opisthion length",
    note: "Foramen magnum length chord.",
    from: ["basion", "midline"],
    to: ["opisthion", "midline"],
  },
];

export function findPlaced(landmarks: LandmarkPoint[], name: string, side: string): LandmarkPoint | null {
  return (
    landmarks.find(
      (landmark) =>
        landmark.name === name &&
        landmark.side === side &&
        landmark.x != null &&
        landmark.y != null &&
        landmark.z != null,
    ) ?? null
  );
}

export function distance(a: LandmarkPoint, b: LandmarkPoint): number {
  const dx = (a.x ?? 0) - (b.x ?? 0);
  const dy = (a.y ?? 0) - (b.y ?? 0);
  const dz = (a.z ?? 0) - (b.z ?? 0);
  return Math.hypot(dx, dy, dz);
}

export function availableNamed(landmarks: LandmarkPoint[]): { definition: NamedMeasurement; millimeters: number }[] {
  const ready = [];
  for (const definition of NAMED_MEASUREMENTS) {
    const from = findPlaced(landmarks, definition.from[0], definition.from[1]);
    const to = findPlaced(landmarks, definition.to[0], definition.to[1]);
    if (from && to) ready.push({ definition, millimeters: distance(from, to) });
  }
  return ready;
}

export function formatMa(min: number | null, max: number | null): string {
  if (min == null && max == null) return "Age not stored";
  if (min != null && max != null && min !== max) return `${max}–${min} Ma`;
  return `${max ?? min} Ma`;
}

export function formatCapacity(specimen: number | null, min: number | null, max: number | null, basis: string): string {
  if (specimen == null && min == null && max == null) return `Not stored (${basis})`;
  const label = basis.replace(/_/g, " ");
  if (specimen != null && min == null && max == null) return `${specimen} cm³, ${label}`;
  if (min != null && max != null) return `${min}–${max} cm³, ${label}`;
  return `${specimen ?? min ?? max} cm³, ${label}`;
}
