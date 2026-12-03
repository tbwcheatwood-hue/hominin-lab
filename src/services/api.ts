import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  Alignment,
  Bootstrap,
  Conversation,
  InspectReport,
  Measurement,
  Provider,
  ReferenceDoc,
  Specimen,
} from "../types";

export function assetUrl(path: string): string {
  return convertFileSrc(path);
}

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  getSpecimen: (id: string) => invoke<Specimen>("get_specimen", { id }),
  updateSpecimen: (id: string, edit: object) =>
    invoke<Specimen>("update_specimen", { id, edit }),
  setFavorite: (id: string, favorite: boolean) => invoke<void>("set_favorite", { id, favorite }),
  setTags: (id: string, tags: string[]) => invoke<void>("set_tags", { id, tags }),
  touchRecent: (id: string) => invoke<void>("touch_recent", { id }),
  deleteSpecimen: (id: string) => invoke<void>("delete_specimen", { id }),
  inspectMesh: (path: string, sidecar?: string) =>
    invoke<InspectReport>("inspect_mesh", { path, sidecar: sidecar ?? null }),
  importSpecimen: (request: object) =>
    invoke<{ status: string; specimenId: string | null; existingSpecimenId: string | null; report: InspectReport }>(
      "import_specimen",
      { request },
    ),
  setImportCancelled: (cancelled: boolean) => invoke<void>("set_import_cancelled", { cancelled }),
  saveProcessedMesh: (request: object) => invoke<string>("save_processed_mesh", { request }),
  setActiveMesh: (specimenId: string, meshId: string) =>
    invoke<void>("set_active_mesh", { specimenId, meshId }),
  saveThumbnail: (specimenId: string, pngBase64: string) =>
    invoke<string>("save_thumbnail", { specimenId, pngBase64 }),
  upsertLandmark: (request: object) => invoke<Specimen>("upsert_landmark", { request }),
  deleteLandmark: (id: string, specimenId: string) => invoke<Specimen>("delete_landmark", { id, specimenId }),
  createMeasurement: (request: object) =>
    invoke<Measurement>("create_measurement", { request }),
  deleteMeasurement: (id: string) => invoke<void>("delete_measurement", { id }),
  saveAnnotation: (request: object) => invoke<string>("save_annotation", { request }),
  deleteAnnotation: (id: string) => invoke<void>("delete_annotation", { id }),
  saveComparison: (request: object) => invoke<string>("save_comparison", { request }),
  deleteComparison: (id: string) => invoke<void>("delete_comparison", { id }),
  saveCollection: (name: string, description?: string) =>
    invoke<string>("save_collection", { name, description: description ?? null }),
  setCollectionMember: (collectionId: string, specimenId: string, include: boolean) =>
    invoke<void>("set_collection_member", { collectionId, specimenId, include }),
  saveReference: (request: object) => invoke<string>("save_reference", { request }),
  linkReference: (referenceId: string, specimenId?: string, taxonId?: string) =>
    invoke<void>("link_reference", {
      referenceId,
      specimenId: specimenId ?? null,
      taxonId: taxonId ?? null,
    }),
  importPdf: (request: object) => invoke<string>("import_pdf", { request }),
  searchReferences: (query: string) => invoke<ReferenceDoc[]>("search_references", { query }),
  saveProvider: (request: object) => invoke<string>("save_provider", { request }),
  deleteProvider: (id: string) => invoke<void>("delete_provider", { id }),
  testProvider: (id: string) => invoke<Record<string, unknown>>("test_provider", { id }),
  listModels: (id: string) => invoke<string[]>("list_models", { id }),
  setViewerContext: (context: object) => invoke<void>("set_viewer_context", { context }),
  listConversations: () => invoke<Conversation[]>("list_conversations"),
  getConversation: (id: string) => invoke<Conversation>("get_conversation", { id }),
  newConversation: (providerId?: string) =>
    invoke<string>("new_conversation", { providerId: providerId ?? null }),
  deleteConversation: (id: string) => invoke<void>("delete_conversation", { id }),
  clearConversation: (id: string) => invoke<void>("clear_conversation", { id }),
  sendMessage: (request: object) => invoke<string>("send_message", { request }),
  cancelGeneration: (id: string) => invoke<void>("cancel_generation", { id }),
  setSetting: (key: string, value: unknown) => invoke<void>("set_setting", { key, value }),
  backupDatabase: () => invoke<string>("backup_database"),
  listBackups: () => invoke<string[]>("list_backups"),
  restoreDatabase: (path: string) => invoke<void>("restore_database", { path }),
  exportSpecimenJson: (specimenId: string, path: string) =>
    invoke<string>("export_specimen_json", { specimenId, path }),
  exportMeasurementsCsv: (specimenId: string, path: string) =>
    invoke<string>("export_measurements_csv", { specimenId, path }),
  exportLandmarksCsv: (specimenId: string, path: string) =>
    invoke<string>("export_landmarks_csv", { specimenId, path }),
  exportReferencesCsv: (path: string) => invoke<string>("export_references_csv", { path }),
  exportMeshCopy: (meshId: string, path: string) => invoke<string>("export_mesh_copy", { meshId, path }),
  exportReportPdf: (specimenId: string, path: string) =>
    invoke<string>("export_report_pdf", { specimenId, path }),
  writeExportBytes: (request: object) => invoke<string>("write_export_bytes", { request }),
  alignPoints: (request: object) => invoke<Alignment>("align_points", { request }),
  runGpa: (specimenIds: string[], templateId?: string) =>
    invoke<Record<string, unknown>>("run_gpa", { specimenIds, templateId: templateId ?? null, tolerance: 1e-8, maxIterations: 50 }),
  runPca: (gpaId: string) => invoke<Record<string, unknown>>("run_pca", { gpaId }),
  deformShape: (analysisId: string, component: number, standardDeviations: number) =>
    invoke<{ label: string; points: { key: string; position: number[] }[] }>("deform_shape", { analysisId, component, standardDeviations }),
  setLandmarkClass: (specimenId: string, name: string, side: string, landmarkClass: string) =>
    invoke<void>("set_landmark_class", { specimenId, name, side, class: landmarkClass }),
  slideLandmark: (specimenId: string, name: string, side: string, curve: number[][], target: number[], commit: boolean) =>
    invoke<Record<string, unknown>>("slide_landmark", { specimenId, name, side, curve, target, commit }),
  surfaceDeviation: (
    specimenIds: string[],
    source: number[][],
    target: number[][],
    normals: number[][] | null = null,
    cell = 4,
  ) =>
    invoke<Record<string, unknown>>("surface_deviation", { specimenIds, source, target, normals, cell }),
  listAnalyses: () => invoke<{ id: string; kind: string; name: string; algorithm: string; sampleSize: number; warning: string | null; createdAt: string }[]>("list_analyses"),
  getAnalysis: (id: string) => invoke<Record<string, unknown>>("get_analysis", { id }),
  listLandmarkTemplates: () => invoke<{ id: string; name: string; version: number; notes: string }[]>("list_landmark_templates"),
  exportAnalysisJson: (id: string, path: string) => invoke<string>("export_analysis_json", { id, path }),
  measurePoints: (kind: string, points: number[][]) =>
    invoke<number>("measure_points", { request: { kind, points } }),
};

export type { Provider };
