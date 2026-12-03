use std::fs;
use std::path::Path;
use std::sync::MutexGuard;

use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

use crate::ai;
use crate::db::Db;
use crate::geometry;
use crate::models::*;
use crate::report;
use crate::util::AppResult;
use crate::AppState;

fn lock(state: &AppState) -> MutexGuard<'_, Db> {
    state.db.lock().unwrap_or_else(|err| err.into_inner())
}

#[tauri::command]
pub fn bootstrap(state: State<AppState>) -> AppResult<Bootstrap> {
    lock(&state).bootstrap(&state.paths)
}

#[tauri::command]
pub fn get_specimen(state: State<AppState>, id: String) -> AppResult<SpecimenDto> {
    lock(&state).specimen(&state.paths, &id)
}

#[tauri::command]
pub fn update_specimen(state: State<AppState>, id: String, edit: SpecimenEdit) -> AppResult<SpecimenDto> {
    let db = lock(&state);
    db.update_specimen(&id, &edit)?;
    db.specimen(&state.paths, &id)
}

#[tauri::command]
pub fn set_favorite(state: State<AppState>, id: String, favorite: bool) -> AppResult<()> {
    lock(&state).set_favorite(&id, favorite)
}

#[tauri::command]
pub fn set_tags(state: State<AppState>, id: String, tags: Vec<String>) -> AppResult<()> {
    lock(&state).set_tags(&id, &tags)
}

#[tauri::command]
pub fn touch_recent(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).touch_recent(&id)
}

#[tauri::command]
pub fn delete_specimen(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).delete_specimen(&state.paths, &id)
}

#[tauri::command]
pub fn inspect_mesh(state: State<AppState>, path: String, sidecar: Option<String>) -> AppResult<crate::inspect::InspectReport> {
    lock(&state).inspect_file(&path, sidecar.as_deref())
}

#[tauri::command]
pub fn import_specimen(state: State<AppState>, request: ImportRequest) -> AppResult<ImportOutcome> {
    if state.import_cancel.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("Import cancelled.".into());
    }
    lock(&state).import_specimen(&state.paths, &request)
}

#[tauri::command]
pub fn set_import_cancelled(state: State<AppState>, cancelled: bool) -> AppResult<()> {
    state.import_cancel.store(cancelled, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub fn save_processed_mesh(state: State<AppState>, request: ProcessedMeshInput) -> AppResult<String> {
    lock(&state).save_processed(&state.paths, &request)
}

#[tauri::command]
pub fn set_active_mesh(state: State<AppState>, specimen_id: String, mesh_id: String) -> AppResult<()> {
    lock(&state).set_active_mesh(&specimen_id, &mesh_id)
}

#[tauri::command]
pub fn save_thumbnail(state: State<AppState>, specimen_id: String, png_base64: String) -> AppResult<String> {
    lock(&state).save_thumbnail(&state.paths, &specimen_id, &png_base64)
}

#[tauri::command]
pub fn upsert_landmark(state: State<AppState>, request: LandmarkInput) -> AppResult<SpecimenDto> {
    let db = lock(&state);
    db.upsert_landmark(&request)?;
    db.specimen(&state.paths, &request.specimen_id)
}

#[tauri::command]
pub fn delete_landmark(state: State<AppState>, id: String, specimen_id: String) -> AppResult<SpecimenDto> {
    let db = lock(&state);
    db.delete_landmark(&id)?;
    db.specimen(&state.paths, &specimen_id)
}

#[tauri::command]
pub fn create_measurement(state: State<AppState>, request: MeasurementInput) -> AppResult<MeasurementDto> {
    lock(&state).create_measurement(&request)
}

#[tauri::command]
pub fn delete_measurement(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).delete_measurement(&id)
}

#[tauri::command]
pub fn save_annotation(state: State<AppState>, request: AnnotationInput) -> AppResult<String> {
    lock(&state).save_annotation(&request)
}

#[tauri::command]
pub fn delete_annotation(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).delete_annotation(&id)
}

#[tauri::command]
pub fn save_comparison(state: State<AppState>, request: ComparisonInput) -> AppResult<String> {
    lock(&state).save_comparison(&request)
}

#[tauri::command]
pub fn delete_comparison(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).delete_comparison(&id)
}

#[tauri::command]
pub fn save_collection(state: State<AppState>, name: String, description: Option<String>) -> AppResult<String> {
    lock(&state).save_collection(&name, description.as_deref())
}

#[tauri::command]
pub fn set_collection_member(
    state: State<AppState>,
    collection_id: String,
    specimen_id: String,
    include: bool,
) -> AppResult<()> {
    lock(&state).set_collection_member(&collection_id, &specimen_id, include)
}

#[tauri::command]
pub fn save_reference(state: State<AppState>, request: ReferenceInput) -> AppResult<String> {
    lock(&state).save_reference(&state.paths, &request)
}

#[tauri::command]
pub fn link_reference(
    state: State<AppState>,
    reference_id: String,
    specimen_id: Option<String>,
    taxon_id: Option<String>,
) -> AppResult<()> {
    lock(&state).link_reference(&reference_id, specimen_id.as_deref(), taxon_id.as_deref())
}

#[tauri::command]
pub fn import_pdf(state: State<AppState>, request: PdfImport) -> AppResult<String> {
    lock(&state).import_pdf(&state.paths, &request)
}

#[tauri::command]
pub fn search_references(state: State<AppState>, query: String) -> AppResult<Vec<ReferenceDto>> {
    lock(&state).search_references(&state.paths, &query)
}

#[tauri::command]
pub fn save_provider(state: State<AppState>, request: ProviderInput) -> AppResult<String> {
    lock(&state).save_provider(&request)
}

#[tauri::command]
pub fn delete_provider(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).delete_provider(&id)
}

#[tauri::command]
pub async fn test_provider(state: State<'_, AppState>, id: String) -> AppResult<Value> {
    let (provider, http) = {
        let db = lock(&state);
        (db.provider(&id)?, state.http.clone())
    };
    match ai::probe(&provider, &http).await {
        Ok(result) => {
            lock(&state).mark_provider(&id, true, result.get("note").and_then(|v| v.as_str()), Some(&result))?;
            Ok(result)
        }
        Err(err) => {
            let _ = lock(&state).mark_provider(&id, false, Some(&err), None);
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn list_models(state: State<'_, AppState>, id: String) -> AppResult<Vec<String>> {
    let (provider, http) = {
        let db = lock(&state);
        (db.provider(&id)?, state.http.clone())
    };
    let timeout = std::time::Duration::from_millis(provider.timeout_ms.max(1000) as u64);
    ai::list_model_ids(&provider, &http, timeout).await
}

#[tauri::command]
pub fn set_viewer_context(state: State<AppState>, context: Value) -> AppResult<()> {
    if !context.is_object() {
        return Err("Viewer context must be an object.".into());
    }
    if context.to_string().len() > 100_000 {
        return Err("Viewer context is too large.".into());
    }
    *state.viewer.lock().unwrap_or_else(|err| err.into_inner()) = context;
    Ok(())
}

#[tauri::command]
pub fn list_conversations(state: State<AppState>) -> AppResult<Vec<ConversationDto>> {
    lock(&state).conversations()
}

#[tauri::command]
pub fn get_conversation(state: State<AppState>, id: String) -> AppResult<ConversationDto> {
    lock(&state).conversation(&id)
}

#[tauri::command]
pub fn new_conversation(state: State<AppState>, provider_id: Option<String>) -> AppResult<String> {
    lock(&state).new_conversation(provider_id.as_deref(), None)
}

#[tauri::command]
pub fn delete_conversation(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).delete_conversation(&id)
}

#[tauri::command]
pub fn clear_conversation(state: State<AppState>, id: String) -> AppResult<()> {
    lock(&state).clear_conversation(&id)
}

#[tauri::command]
pub fn send_message(app: AppHandle, state: State<AppState>, mut request: ChatRequest) -> AppResult<String> {
    let id = {
        let db = lock(&state);
        match &request.conversation_id {
            Some(id) => id.clone(),
            None => db.new_conversation(Some(&request.provider_id), None)?,
        }
    };
    request.conversation_id = Some(id.clone());
    let token = CancellationToken::new();
    {
        let mut map = state.cancel.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(previous) = map.insert(id.clone(), token.clone()) {
            previous.cancel();
        }
    }
    let http = state.http.clone();
    let viewer = state.viewer.lock().unwrap_or_else(|err| err.into_inner()).clone();
    let emit_id = id.clone();
    let cleanup_token = token.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = ai::converse(app.clone(), &http, &viewer, request, token).await {
            let _ = app.emit("ai-error", json!({"conversationId": emit_id, "message": err}));
        }
        let app_state = app.state::<AppState>();
        let mut map = app_state.cancel.lock().unwrap_or_else(|err| err.into_inner());
        if map.get(&emit_id).is_some_and(|current| current.is_cancelled() == cleanup_token.is_cancelled()) {
            map.remove(&emit_id);
        }
    });
    Ok(id)
}

#[tauri::command]
pub fn cancel_generation(state: State<AppState>, id: String) -> AppResult<()> {
    if let Some(token) = state.cancel.lock().unwrap_or_else(|err| err.into_inner()).get(&id) {
        token.cancel();
    }
    Ok(())
}

#[tauri::command]
pub fn set_setting(state: State<AppState>, key: String, value: Value) -> AppResult<()> {
    if value.to_string().len() > 100_000 {
        return Err("Setting value is too large.".into());
    }
    lock(&state).set_setting(&key, &value)
}

#[tauri::command]
pub fn backup_database(state: State<AppState>) -> AppResult<String> {
    let db = lock(&state);
    let dest = state.paths.backups().join(format!(
        "hominin_lab-{}.db",
        crate::util::file_stamp()
    ));
    db.backup_to(&dest)?;
    Ok(dest.display().to_string())
}

#[tauri::command]
pub fn list_backups(state: State<AppState>) -> AppResult<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(state.paths.backups()).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        if entry.path().extension().and_then(|ext| ext.to_str()) == Some("db") {
            names.push(entry.path().display().to_string());
        }
    }
    names.sort();
    Ok(names)
}

#[tauri::command]
pub fn restore_database(state: State<AppState>, path: String) -> AppResult<()> {
    let mut db = lock(&state);
    db.restore_from(&state.paths, Path::new(&path))
}

#[tauri::command]
pub fn export_specimen_json(state: State<AppState>, specimen_id: String, path: String) -> AppResult<String> {
    let db = lock(&state);
    report::specimen_json(&db, &state.paths, &specimen_id, Path::new(&path))
}

#[tauri::command]
pub fn export_measurements_csv(state: State<AppState>, specimen_id: String, path: String) -> AppResult<String> {
    let db = lock(&state);
    report::measurements_csv(&db, &state.paths, &specimen_id, Path::new(&path))
}

#[tauri::command]
pub fn export_landmarks_csv(state: State<AppState>, specimen_id: String, path: String) -> AppResult<String> {
    let db = lock(&state);
    report::landmarks_csv(&db, &state.paths, &specimen_id, Path::new(&path))
}

#[tauri::command]
pub fn export_references_csv(state: State<AppState>, path: String) -> AppResult<String> {
    let db = lock(&state);
    report::references_csv(&db, &state.paths, Path::new(&path))
}

#[tauri::command]
pub fn export_mesh_copy(state: State<AppState>, mesh_id: String, path: String) -> AppResult<String> {
    let db = lock(&state);
    report::copy_mesh(&db, &state.paths, &mesh_id, Path::new(&path))
}

#[tauri::command]
pub fn export_report_pdf(state: State<AppState>, specimen_id: String, path: String) -> AppResult<String> {
    let db = lock(&state);
    report::report_pdf(&db, &state.paths, &specimen_id, Path::new(&path))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BytesExport {
    pub path: String,
    pub bytes_base64: String,
    pub modified: bool,
    pub confirmed: bool,
}

#[tauri::command]
pub fn write_export_bytes(state: State<AppState>, request: BytesExport) -> AppResult<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(request.bytes_base64.trim())
        .map_err(|_| "The export payload could not be decoded.".to_string())?;
    if bytes.len() > 200_000_000 {
        return Err("Refusing an export larger than 200 MB.".into());
    }
    report::write_bytes(
        &state.paths,
        Path::new(&request.path),
        &bytes,
        request.modified,
        request.confirmed,
    )
}

#[tauri::command]
pub fn align_points(request: AlignRequest) -> AppResult<geometry::Alignment> {
    if request.source.len() > 5000 || request.target.len() > 5000 {
        return Err("Alignment accepts at most 5000 points per specimen.".into());
    }
    geometry::align(&request.method, &request.source, &request.target, request.uniform_scale)
}

#[tauri::command]
pub fn run_gpa(
    state: State<AppState>,
    specimen_ids: Vec<String>,
    template_id: Option<String>,
    tolerance: Option<f64>,
    max_iterations: Option<usize>,
) -> AppResult<serde_json::Value> {
    if !(2..=48).contains(&specimen_ids.len()) {
        return Err("Choose between 2 and 48 specimens.".into());
    }
    let tolerance = tolerance.unwrap_or(1e-8);
    let iterations = max_iterations.unwrap_or(50).clamp(1, 200);
    if !(1e-12..=1e-3).contains(&tolerance) {
        return Err("Tolerance must be between 1e-12 and 1e-3.".into());
    }
    lock(&state).analyze_gpa(&specimen_ids, template_id.as_deref(), tolerance, iterations)
}

#[tauri::command]
pub fn run_pca(state: State<AppState>, gpa_id: String) -> AppResult<serde_json::Value> {
    lock(&state).analyze_pca(&gpa_id)
}

#[tauri::command]
pub fn deform_shape(
    state: State<AppState>,
    analysis_id: String,
    component: usize,
    standard_deviations: f64,
) -> AppResult<serde_json::Value> {
    let stored = lock(&state).analysis(&analysis_id)?;
    if stored["kind"].as_str() != Some("pca") {
        return Err("Deformation uses a stored PCA result.".into());
    }
    crate::morphometrics::deform(&stored["result"], component, standard_deviations)
}

#[tauri::command]
pub fn set_landmark_class(
    state: State<AppState>,
    specimen_id: String,
    name: String,
    side: String,
    class: String,
) -> AppResult<()> {
    lock(&state).set_landmark_class(&specimen_id, &name, &side, &class)
}

#[tauri::command]
pub fn slide_landmark(
    state: State<AppState>,
    specimen_id: String,
    name: String,
    side: String,
    curve: Vec<[f64; 3]>,
    target: [f64; 3],
    commit: bool,
) -> AppResult<serde_json::Value> {
    if curve.len() > 400 {
        return Err("A sliding curve accepts at most 400 points.".into());
    }
    lock(&state).slide_landmark(&specimen_id, &name, &side, &curve, target, commit)
}

#[tauri::command]
pub fn surface_deviation(
    state: State<AppState>,
    specimen_ids: Vec<String>,
    source: Vec<[f64; 3]>,
    target: Vec<[f64; 3]>,
    normals: Option<Vec<[f64; 3]>>,
    cell: Option<f64>,
) -> AppResult<serde_json::Value> {
    let result = crate::morphometrics::surface_distances(
        &source,
        &target,
        normals.as_deref(),
        cell.unwrap_or(4.0),
    )?;
    let id = lock(&state).store_surface(&specimen_ids, &result)?;
    let mut stored = result;
    stored["id"] = serde_json::json!(id);
    Ok(stored)
}

#[tauri::command]
pub fn list_analyses(state: State<AppState>) -> AppResult<Vec<serde_json::Value>> {
    lock(&state).list_analyses()
}

#[tauri::command]
pub fn get_analysis(state: State<AppState>, id: String) -> AppResult<serde_json::Value> {
    lock(&state).analysis(&id)
}

#[tauri::command]
pub fn list_landmark_templates(state: State<AppState>) -> AppResult<Vec<serde_json::Value>> {
    lock(&state).list_templates()
}

#[tauri::command]
pub fn export_analysis_json(state: State<AppState>, id: String, path: String) -> AppResult<String> {
    let stored = lock(&state).analysis(&id)?;
    crate::report::write_text(&state.paths, Path::new(&path), &serde_json::to_string_pretty(&stored).unwrap_or_default())
}

#[tauri::command]
pub fn measure_points(request: MeasureRequest) -> AppResult<f64> {
    match request.kind.as_str() {
        "linear" if request.points.len() == 2 => geometry::measure_distance(request.points[0], request.points[1]),
        "angle" if request.points.len() == 3 => {
            geometry::measure_angle(request.points[0], request.points[1], request.points[2])
        }
        "polyline" if request.points.len() >= 2 => {
            let mut total = 0.0;
            for pair in request.points.windows(2) {
                total += geometry::measure_distance(pair[0], pair[1])?;
            }
            Ok(total)
        }
        _ => Err("The measurement points do not match the requested kind.".into()),
    }
}
