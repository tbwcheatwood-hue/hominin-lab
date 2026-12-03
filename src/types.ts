export type Workspace =
  | "museum"
  | "laboratory"
  | "comparative"
  | "morphometrics"
  | "evolution"
  | "research"
  | "docent"
  | "library"
  | "settings";

export type RenderMode =
  | "surface"
  | "bone"
  | "original"
  | "wireframe"
  | "xray"
  | "solid"
  | "normals"
  | "vertex"
  | "section";

export type Discovery = {
  location: string | null;
  region: string | null;
  country: string | null;
  year: number | null;
  discoverer: string | null;
};

export type MeshRecord = {
  id: string;
  label: string;
  format: string;
  role: string;
  scaleMm: number;
  vertexCount: number | null;
  faceCount: number | null;
  bbox: { min?: number[]; max?: number[] } | null;
  orientationNotes: string | null;
  sha256: string | null;
  active: boolean;
  absolutePath: string;
  relativePath: string;
  sourceFilename: string | null;
  reconstructionStatus: string;
  parentMeshId: string | null;
};

export type Landmark = {
  id: string;
  name: string;
  side: string;
  x: number | null;
  y: number | null;
  z: number | null;
  description: string | null;
  placementMethod: string;
  confidence: string | null;
  referenceNote: string | null;
  landmarkClass: string;
  placed: boolean;
};

export type Measurement = {
  id: string;
  comparisonId: string | null;
  kind: string;
  name: string;
  value: number | null;
  unit: string;
  points: number[][];
  basis: string;
  notes: string | null;
  createdAt: string;
};

export type Annotation = {
  id: string;
  comparisonId: string | null;
  kind: string;
  title: string | null;
  body: string;
  position: number[] | null;
  createdAt: string;
  updatedAt: string;
};

export type Specimen = {
  id: string;
  taxonId: string | null;
  taxon: string;
  commonName: string | null;
  specimenCode: string | null;
  specimenType: string;
  ageMinMa: number | null;
  ageMaxMa: number | null;
  ageBasis: string;
  ageNotes: string | null;
  cranialCapacityMin: number | null;
  cranialCapacityMax: number | null;
  cranialCapacitySpecimen: number | null;
  cranialCapacityBasis: string;
  cranialCapacityNotes: string | null;
  discovery: Discovery;
  clade: string | null;
  phylogeny: Record<string, unknown>;
  certaintyNotes: string | null;
  morphology: Record<string, unknown>;
  license: Record<string, unknown>;
  provenance: Record<string, unknown>;
  bundled: boolean;
  favorite: boolean;
  tags: string[];
  meshes: MeshRecord[];
  landmarks: Landmark[];
  measurements: Measurement[];
  annotations: Annotation[];
  thumbnailPath: string | null;
  createdAt: string;
  updatedAt: string;
};

export type Taxon = {
  id: string;
  scientificName: string;
  commonName: string | null;
  rank: string;
  parentId: string | null;
  distribution: string | null;
  description: string | null;
  uncertaintyNotes: string;
};

export type GeoRange = {
  id: string;
  taxonId: string;
  minMa: number | null;
  maxMa: number | null;
  basis: string;
  notes: string;
};

export type Period = {
  id: string;
  name: string;
  minMa: number;
  maxMa: number;
  parentId: string | null;
};

export type Relationship = {
  id: string;
  hypothesisSet: string;
  sourceTaxonId: string;
  targetTaxonId: string;
  relationshipType: string;
  confidence: string;
  notes: string;
};

export type PhylogenyView = {
  id: string;
  title: string;
  disclaimer: string;
  layout: { nodes?: { taxonId?: string; taxon_id?: string; x: number; y: number }[] };
};

export type ReferenceDoc = {
  id: string;
  docType: string;
  title: string;
  authors: string | null;
  year: number | null;
  venue: string | null;
  doi: string | null;
  url: string | null;
  abstractText: string | null;
  citation: string | null;
  localPath: string | null;
  absolutePath: string | null;
  hasFullText: boolean;
  reliabilityNotes: string;
  textStatus: string;
  specimenIds: string[];
  taxonIds: string[];
};

export type Provider = {
  id: string;
  kind: string;
  name: string;
  baseUrl: string;
  model: string | null;
  temperature: number;
  contextWindow: number | null;
  timeoutMs: number;
  enabled: boolean;
  lastChecked: string | null;
  lastOk: boolean | null;
  lastError: string | null;
  capabilities: { models?: string[]; chatCompletions?: boolean; toolCalls?: boolean; note?: string } | null;
};

export type ChatMessage = {
  id: string;
  role: string;
  content: string;
  toolName: string | null;
  createdAt: string;
};

export type Conversation = {
  id: string;
  title: string;
  providerId: string | null;
  model: string | null;
  createdAt: string;
  updatedAt: string;
  messages: ChatMessage[];
};

export type ComparisonSession = {
  id: string;
  name: string;
  payload: Record<string, unknown>;
  createdAt: string;
  updatedAt: string;
};

export type Collection = {
  id: string;
  name: string;
  description: string | null;
  specimenIds: string[];
};

export type LandmarkDef = {
  name: string;
  region: string;
  bilateral: boolean;
  description: string;
};

export type ImportHistory = {
  id: string;
  sourceName: string;
  specimenId: string | null;
  status: string;
  message: string | null;
  createdAt: string;
};

export type InspectReport = {
  format: string;
  byteLength: number;
  vertexCount: number;
  faceCount: number;
  bboxMin: number[] | null;
  bboxMax: number[] | null;
  hasNormals: boolean;
  hasIndices: boolean;
  warnings: string[];
  errors: string[];
  sidecar: Record<string, unknown> | null;
};

export type Bootstrap = {
  storage: {
    root: string;
    databasePath: string;
    bundledCount: number;
    importedCount: number;
    recoveryNote: string | null;
  };
  specimens: Specimen[];
  taxa: Taxon[];
  ranges: GeoRange[];
  periods: Period[];
  relationships: Relationship[];
  phylogenyViews: PhylogenyView[];
  references: ReferenceDoc[];
  providers: Provider[];
  settings: Record<string, unknown>;
  comparisons: ComparisonSession[];
  collections: Collection[];
  landmarkDefinitions: LandmarkDef[];
  recent: string[];
  imports: ImportHistory[];
};

export type Alignment = {
  matrix: number[];
  scale: number;
  translation: number[];
  rms: number;
  pointCount: number;
  status: string;
  warning: string | null;
};

export function activeMesh(specimen: Specimen | null | undefined): MeshRecord | null {
  if (!specimen) return null;
  return specimen.meshes.find((mesh) => mesh.active) ?? specimen.meshes[0] ?? null;
}

export function specimenLabel(specimen: Specimen): string {
  return specimen.specimenCode || specimen.commonName || specimen.taxon;
}
