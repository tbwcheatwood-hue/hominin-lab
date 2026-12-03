use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryDto {
    pub location: Option<String>,
    pub region: Option<String>,
    pub country: Option<String>,
    pub year: Option<i64>,
    pub discoverer: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshDto {
    pub id: String,
    pub label: String,
    pub format: String,
    pub role: String,
    pub scale_mm: f64,
    pub vertex_count: Option<i64>,
    pub face_count: Option<i64>,
    pub bbox: Option<Value>,
    pub orientation_notes: Option<String>,
    pub sha256: Option<String>,
    pub active: bool,
    pub absolute_path: String,
    pub relative_path: String,
    pub source_filename: Option<String>,
    pub reconstruction_status: String,
    pub parent_mesh_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandmarkDto {
    pub id: String,
    pub name: String,
    pub side: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    pub description: Option<String>,
    pub placement_method: String,
    pub confidence: Option<String>,
    pub reference_note: Option<String>,
    pub landmark_class: String,
    pub placed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasurementDto {
    pub id: String,
    pub comparison_id: Option<String>,
    pub kind: String,
    pub name: String,
    pub value: Option<f64>,
    pub unit: String,
    pub points: Value,
    pub basis: String,
    pub notes: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationDto {
    pub id: String,
    pub comparison_id: Option<String>,
    pub kind: String,
    pub title: Option<String>,
    pub body: String,
    pub position: Option<Value>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecimenDto {
    pub id: String,
    pub taxon_id: Option<String>,
    pub taxon: String,
    pub common_name: Option<String>,
    pub specimen_code: Option<String>,
    pub specimen_type: String,
    pub age_min_ma: Option<f64>,
    pub age_max_ma: Option<f64>,
    pub age_basis: String,
    pub age_notes: Option<String>,
    pub cranial_capacity_min: Option<f64>,
    pub cranial_capacity_max: Option<f64>,
    pub cranial_capacity_specimen: Option<f64>,
    pub cranial_capacity_basis: String,
    pub cranial_capacity_notes: Option<String>,
    pub discovery: DiscoveryDto,
    pub clade: Option<String>,
    pub phylogeny: Value,
    pub certainty_notes: Option<String>,
    pub morphology: Value,
    pub license: Value,
    pub provenance: Value,
    pub bundled: bool,
    pub favorite: bool,
    pub tags: Vec<String>,
    pub meshes: Vec<MeshDto>,
    pub landmarks: Vec<LandmarkDto>,
    pub measurements: Vec<MeasurementDto>,
    pub annotations: Vec<AnnotationDto>,
    pub thumbnail_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxonDto {
    pub id: String,
    pub scientific_name: String,
    pub common_name: Option<String>,
    pub rank: String,
    pub parent_id: Option<String>,
    pub distribution: Option<String>,
    pub description: Option<String>,
    pub uncertainty_notes: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeDto {
    pub id: String,
    pub taxon_id: String,
    pub min_ma: Option<f64>,
    pub max_ma: Option<f64>,
    pub basis: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodDto {
    pub id: String,
    pub name: String,
    pub min_ma: f64,
    pub max_ma: f64,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipDto {
    pub id: String,
    pub hypothesis_set: String,
    pub source_taxon_id: String,
    pub target_taxon_id: String,
    pub relationship_type: String,
    pub confidence: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhylogenyViewDto {
    pub id: String,
    pub title: String,
    pub disclaimer: String,
    pub layout: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceDto {
    pub id: String,
    pub doc_type: String,
    pub title: String,
    pub authors: Option<String>,
    pub year: Option<i64>,
    pub venue: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
    pub abstract_text: Option<String>,
    pub citation: Option<String>,
    pub local_path: Option<String>,
    pub absolute_path: Option<String>,
    pub has_full_text: bool,
    pub reliability_notes: String,
    pub text_status: String,
    pub specimen_ids: Vec<String>,
    pub taxon_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDto {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub base_url: String,
    pub model: Option<String>,
    pub temperature: f64,
    pub context_window: Option<i64>,
    pub timeout_ms: i64,
    pub enabled: bool,
    pub last_checked: Option<String>,
    pub last_ok: Option<bool>,
    pub last_error: Option<String>,
    pub capabilities: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDto {
    pub id: String,
    pub title: String,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<MessageDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDto {
    pub id: String,
    pub role: String,
    pub content: String,
    pub tool_name: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonDto {
    pub id: String,
    pub name: String,
    pub payload: Value,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub specimen_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandmarkDefDto {
    pub name: String,
    pub region: String,
    pub bilateral: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistoryDto {
    pub id: String,
    pub source_name: String,
    pub specimen_id: Option<String>,
    pub status: String,
    pub message: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub root: String,
    pub database_path: String,
    pub bundled_count: i64,
    pub imported_count: i64,
    pub recovery_note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub storage: StorageInfo,
    pub specimens: Vec<SpecimenDto>,
    pub taxa: Vec<TaxonDto>,
    pub ranges: Vec<RangeDto>,
    pub periods: Vec<PeriodDto>,
    pub relationships: Vec<RelationshipDto>,
    pub phylogeny_views: Vec<PhylogenyViewDto>,
    pub references: Vec<ReferenceDto>,
    pub providers: Vec<ProviderDto>,
    pub settings: Value,
    pub comparisons: Vec<ComparisonDto>,
    pub collections: Vec<CollectionDto>,
    pub landmark_definitions: Vec<LandmarkDefDto>,
    pub recent: Vec<String>,
    pub imports: Vec<ImportHistoryDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub status: String,
    pub specimen_id: Option<String>,
    pub existing_specimen_id: Option<String>,
    pub report: crate::inspect::InspectReport,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRequest {
    pub source_path: String,
    pub taxon: String,
    pub common_name: Option<String>,
    pub specimen_code: Option<String>,
    pub specimen_type: String,
    pub scale_mm: f64,
    pub age_min_ma: Option<f64>,
    pub age_max_ma: Option<f64>,
    pub age_basis: String,
    pub age_notes: Option<String>,
    pub license_name: Option<String>,
    pub attribution: Option<String>,
    pub source_url: Option<String>,
    pub redistribution_allowed: bool,
    pub verification_status: String,
    pub morphology_json: Option<String>,
    pub acknowledge_duplicate: bool,
    pub unidentified: bool,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub original_creator: Option<String>,
    #[serde(default)]
    pub reconstruction_status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecimenEdit {
    pub taxon: String,
    pub common_name: Option<String>,
    pub specimen_code: Option<String>,
    pub specimen_type: String,
    pub age_min_ma: Option<f64>,
    pub age_max_ma: Option<f64>,
    pub age_basis: String,
    pub age_notes: Option<String>,
    pub cranial_capacity_min: Option<f64>,
    pub cranial_capacity_max: Option<f64>,
    pub cranial_capacity_specimen: Option<f64>,
    pub cranial_capacity_basis: String,
    pub cranial_capacity_notes: Option<String>,
    pub discovery_location: Option<String>,
    pub discovery_region: Option<String>,
    pub discovery_country: Option<String>,
    pub discovery_year: Option<i64>,
    pub discoverer: Option<String>,
    pub certainty_notes: Option<String>,
    pub morphology_json: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandmarkInput {
    pub specimen_id: String,
    pub mesh_id: Option<String>,
    pub name: String,
    pub side: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub confidence: String,
    pub reference_note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasurementInput {
    pub specimen_id: String,
    pub comparison_id: Option<String>,
    pub kind: String,
    pub name: String,
    pub unit: String,
    pub points: Vec<[f64; 3]>,
    pub basis: String,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationInput {
    pub id: Option<String>,
    pub specimen_id: Option<String>,
    pub comparison_id: Option<String>,
    pub kind: String,
    pub title: Option<String>,
    pub body: String,
    pub position: Option<[f64; 3]>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInput {
    pub id: Option<String>,
    pub kind: String,
    pub name: String,
    pub base_url: String,
    pub model: Option<String>,
    pub temperature: f64,
    pub context_window: Option<i64>,
    pub timeout_ms: i64,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceInput {
    pub id: Option<String>,
    pub doc_type: String,
    pub title: String,
    pub authors: Option<String>,
    pub year: Option<i64>,
    pub venue: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
    pub citation: Option<String>,
    pub reliability_notes: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfImport {
    pub source_path: String,
    pub title: String,
    pub authors: Option<String>,
    pub year: Option<i64>,
    pub venue: Option<String>,
    pub doi: Option<String>,
    pub specimen_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessedMeshInput {
    pub specimen_id: String,
    pub format: String,
    pub label: String,
    pub bytes_base64: String,
    pub make_active: bool,
    #[serde(default)]
    pub scale_mm: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignRequest {
    pub method: String,
    pub source: Vec<[f64; 3]>,
    pub target: Vec<[f64; 3]>,
    pub uniform_scale: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasureRequest {
    pub kind: String,
    pub points: Vec<[f64; 3]>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonInput {
    pub id: Option<String>,
    pub name: String,
    pub payload: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequest {
    pub conversation_id: Option<String>,
    pub provider_id: String,
    pub content: String,
    pub specimen_ids: Vec<String>,
    pub comparison_id: Option<String>,
}
