use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::db::Db;
use crate::geometry;
use crate::models::{ChatRequest, ProviderDto};
use crate::paths::AppPaths;
use crate::util::AppResult;

pub async fn probe(provider: &ProviderDto, http: &reqwest::Client) -> AppResult<Value> {
    let timeout = Duration::from_millis(provider.timeout_ms.max(1000) as u64);
    let models = list_model_ids(provider, http, timeout).await?;
    let mut tools = false;
    let mut chat = false;
    let mut note = "The model list responded.".to_string();
    if let Some(model) = provider.model.clone().or_else(|| models.first().cloned()) {
        let body = json!({
            "model": model,
            "temperature": 0,
            "max_tokens": 8,
            "stream": false,
            "messages": [{"role": "user", "content": "Reply with the single word ready."}]
        });
        match post_json(provider, http, "chat/completions", &body, timeout).await {
            Ok(_) => {
                chat = true;
                note = format!("Chat completions responded for {model}.");
            }
            Err(err) => note = format!("Models were listed, but a short completion failed: {err}"),
        }
        let tool_body = json!({
            "model": model,
            "temperature": 0,
            "max_tokens": 16,
            "stream": false,
            "messages": [{"role": "user", "content": "Call ping_tool."}],
            "tools": [{
                "type": "function",
                "function": {
                    "name": "ping_tool",
                    "description": "Capability probe. Returns ok.",
                    "parameters": {"type": "object", "properties": {}}
                }
            }]
        });
        match post_json(provider, http, "chat/completions", &tool_body, timeout).await {
            Ok(_) => tools = true,
            Err(err) => {
                note = format!("{note} Tool definitions were rejected or ignored ({err}).");
            }
        }
    }
    Ok(json!({
        "models": models,
        "chatCompletions": chat,
        "toolCalls": tools,
        "note": note
    }))
}

pub async fn list_model_ids(
    provider: &ProviderDto,
    http: &reqwest::Client,
    timeout: Duration,
) -> AppResult<Vec<String>> {
    let url = format!("{}/models", provider.base_url.trim_end_matches('/'));
    let response = http.get(&url).timeout(timeout).send().await;
    if let Ok(response) = response {
        if response.status().is_success() {
            let body: Value = response.json().await.map_err(|err| err.to_string())?;
            let mut ids = Vec::new();
            if let Some(data) = body["data"].as_array() {
                for item in data {
                    if let Some(id) = item["id"].as_str() {
                        ids.push(id.to_string());
                    }
                }
            }
            if !ids.is_empty() {
                return Ok(ids);
            }
        }
    }
    if provider.kind == "ollama" {
        let tags = ollama_origin(&provider.base_url) + "/api/tags";
        let response = http
            .get(tags)
            .timeout(timeout)
            .send()
            .await
            .map_err(|err| format!("Ollama did not respond: {err}"))?;
        if !response.status().is_success() {
            return Err(format!("Ollama model list returned HTTP {}.", response.status()));
        }
        let body: Value = response.json().await.map_err(|err| err.to_string())?;
        let mut ids = Vec::new();
        if let Some(models) = body["models"].as_array() {
            for model in models {
                if let Some(name) = model["name"].as_str() {
                    ids.push(name.to_string());
                }
            }
        }
        if ids.is_empty() {
            return Err("Ollama responded, but no local models are installed.".into());
        }
        return Ok(ids);
    }
    Err(format!(
        "Could not list models from {}. Check that the server is running and the base URL ends in /v1.",
        provider.base_url
    ))
}

fn with_db<T>(app: &AppHandle, f: impl FnOnce(&Db) -> AppResult<T>) -> AppResult<T> {
    let state = app.state::<crate::AppState>();
    let db = state.db.lock().unwrap_or_else(|err| err.into_inner());
    f(&db)
}

pub async fn converse(
    app: AppHandle,
    http: &reqwest::Client,
    viewer: &Value,
    request: ChatRequest,
    cancel: CancellationToken,
) -> AppResult<()> {
    let paths = app.state::<crate::AppState>().paths.clone();
    let provider = with_db(&app, |db| db.provider(&request.provider_id))?;
    let model = provider
        .model
        .clone()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| "Select a model before sending. Use Test connection to discover models.".to_string())?;
    let provider_id = provider.id.clone();
    let conversation_id = match request.conversation_id.clone() {
        Some(id) => id,
        None => with_db(&app, |db| db.new_conversation(Some(&provider_id), Some(&model)))?,
    };
    let content = request.content.trim();
    if content.is_empty() {
        return Err("Enter a question.".into());
    }
    with_db(&app, |db| db.add_message(&conversation_id, "user", content, None))?;
    let history = with_db(&app, |db| db.conversation(&conversation_id))?;
    let mut context = Vec::new();
    for specimen_id in request.specimen_ids.iter().take(6) {
        if let Ok(specimen) = with_db(&app, |db| db.specimen(&paths, specimen_id)) {
            context.push(serde_json::to_value(&specimen).unwrap_or(Value::Null));
        }
    }
    let tools_allowed = provider
        .capabilities
        .as_ref()
        .and_then(|caps| caps.get("toolCalls"))
        .and_then(|value| value.as_bool())
        .unwrap_or(true);
    let mut messages = vec![json!({
        "role": "system",
        "content": system_prompt(&context, viewer, request.comparison_id.as_deref())
    })];
    for message in history.messages.iter().rev().take(20).collect::<Vec<_>>().into_iter().rev() {
        let role = if message.role == "tool" { "user" } else { message.role.as_str() };
        let content = if message.role == "tool" {
            format!(
                "Stored tool result from {}: {}",
                message.tool_name.as_deref().unwrap_or("tool"),
                message.content
            )
        } else {
            message.content.clone()
        };
        messages.push(json!({"role": role, "content": content}));
    }
    let timeout = Duration::from_millis(provider.timeout_ms.max(1000) as u64);
    let mut include_tools = tools_allowed;
    for round in 0..4 {
        if cancel.is_cancelled() {
            let _ = app.emit("ai-error", json!({"conversationId": conversation_id, "message": "Generation stopped."}));
            return Ok(());
        }
        let mut body = json!({
            "model": model,
            "temperature": provider.temperature,
            "stream": true,
            "messages": messages
        });
        if include_tools {
            body["tools"] = tool_definitions();
            body["tool_choice"] = json!("auto");
        }
        let response = match send_chat(&provider, http, &body, timeout, &cancel).await {
            Ok(response) => response,
            Err(err) if round == 0 && err.contains("connect") => {
                let _ = app.emit(
                    "ai-status",
                    json!({"conversationId": conversation_id, "message": "The provider did not answer. Retrying once."}),
                );
                tokio::time::sleep(Duration::from_millis(400)).await;
                match send_chat(&provider, http, &body, timeout, &cancel).await {
                    Ok(response) => response,
                    Err(retry_err) => {
                        let caps = provider.capabilities.clone();
                        let _ = with_db(&app, |db| db.mark_provider(&provider.id, false, Some(&retry_err), caps.as_ref()));
                        let _ = app.emit("ai-error", json!({"conversationId": conversation_id, "message": retry_err}));
                        return Ok(());
                    }
                }
            }
            Err(err) if include_tools && tool_rejection(&err) => {
                include_tools = false;
                let _ = app.emit(
                    "ai-status",
                    json!({"conversationId": conversation_id, "message": "This endpoint rejected tool definitions. The answer will use the attached specimen context only."}),
                );
                continue;
            }
            Err(err) => {
                let caps = provider.capabilities.clone();
                let _ = with_db(&app, |db| db.mark_provider(&provider.id, false, Some(&err), caps.as_ref()));
                let _ = app.emit("ai-error", json!({"conversationId": conversation_id, "message": err}));
                return Ok(());
            }
        };
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            if include_tools && tool_rejection(&text) {
                include_tools = false;
                continue;
            }
            let message = format!("The provider returned HTTP {status}: {}", trim_chars(&text, 500));
            let caps = provider.capabilities.clone();
            let _ = with_db(&app, |db| db.mark_provider(&provider.id, false, Some(&message), caps.as_ref()));
            let _ = app.emit("ai-error", json!({"conversationId": conversation_id, "message": message}));
            return Ok(());
        }
        let (text, tool_calls) = read_stream(response, &app, &conversation_id, &cancel).await?;
        if cancel.is_cancelled() {
            if !text.is_empty() {
                let saved = text.clone();
                with_db(&app, |db| db.add_message(&conversation_id, "assistant", &saved, None))?;
            }
            let _ = app.emit("ai-done", json!({"conversationId": conversation_id, "stopped": true}));
            return Ok(());
        }
        if tool_calls.as_array().is_none_or(|calls| calls.is_empty()) {
            if text.trim().is_empty() {
                let _ = app.emit(
                    "ai-error",
                    json!({"conversationId": conversation_id, "message": "The provider returned an empty response."}),
                );
                return Ok(());
            }
            let saved = text.clone();
            with_db(&app, |db| db.add_message(&conversation_id, "assistant", &saved, None))?;
            let caps = provider.capabilities.clone();
            let _ = with_db(&app, |db| db.mark_provider(&provider.id, true, None, caps.as_ref()));
            let _ = app.emit("ai-done", json!({"conversationId": conversation_id, "stopped": false}));
            return Ok(());
        }
        let normalized_calls: Vec<Value> = tool_calls
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(idx, mut call)| {
                let name = call["function"]["name"].as_str().unwrap_or("tool").to_string();
                let valid_id = call["id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("call_{round}_{idx}_{name}"));
                call["id"] = json!(valid_id);
                call
            })
            .collect();
        messages.push(json!({
            "role": "assistant",
            "content": text,
            "tool_calls": normalized_calls.clone()
        }));
        for call in normalized_calls {
            let name = call["function"]["name"].as_str().unwrap_or("");
            let arguments = call["function"]["arguments"].as_str().unwrap_or("{}");
            let parsed: Value = serde_json::from_str(arguments).unwrap_or(json!({}));
            let result = with_db(&app, |db| execute_tool(db, &paths, viewer, name, &parsed))
                .unwrap_or_else(|err| json!({"error": err}));
            let rendered = trim_chars(&result.to_string(), 12_000);
            let saved = rendered.clone();
            let tool_name = name.to_string();
            with_db(&app, |db| db.add_message(&conversation_id, "tool", &saved, Some(&tool_name)))?;
            let _ = app.emit(
                "ai-tool",
                json!({"conversationId": conversation_id, "name": name, "result": result}),
            );
            messages.push(json!({
                "role": "tool",
                "tool_call_id": call["id"].as_str().unwrap_or(name),
                "content": rendered
            }));
        }
    }
    with_db(&app, |db| {
        db.add_message(
            &conversation_id,
            "assistant",
            "Tool budget reached. No further tools were run. If the stored records do not answer the question, the missing part should be treated as unknown.",
            None,
        )
    })?;
    let _ = app.emit("ai-done", json!({"conversationId": conversation_id, "stopped": false}));
    Ok(())
}

fn execute_tool(db: &Db, paths: &AppPaths, viewer: &Value, name: &str, args: &Value) -> AppResult<Value> {
    match name {
        "get_specimen_details" => {
            let id = req_id(args, "specimen_id")?;
            Ok(serde_json::to_value(db.specimen(paths, &id)?).map_err(|err| err.to_string())?)
        }
        "get_taxonomic_information" => {
            let taxa = db.taxa()?;
            let needle = args
                .get("taxon_id")
                .and_then(|value| value.as_str())
                .or_else(|| args.get("name").and_then(|value| value.as_str()))
                .unwrap_or("");
            let taxon = taxa
                .into_iter()
                .find(|taxon| taxon.id == needle || taxon.scientific_name.eq_ignore_ascii_case(needle))
                .ok_or_else(|| "No stored taxon matches that name.".to_string())?;
            Ok(serde_json::to_value(taxon).map_err(|err| err.to_string())?)
        }
        "get_geological_age" => {
            let specimen = db.specimen(paths, &req_id(args, "specimen_id")?)?;
            Ok(json!({
                "specimenId": specimen.id,
                "specimenCode": specimen.specimen_code,
                "ageMinMa": specimen.age_min_ma,
                "ageMaxMa": specimen.age_max_ma,
                "basis": specimen.age_basis,
                "notes": specimen.age_notes,
                "limitation": "These are stored literature bounds, not a new radiometric date."
            }))
        }
        "get_morphology_notes" => {
            let specimen = db.specimen(paths, &req_id(args, "specimen_id")?)?;
            Ok(json!({
                "specimenId": specimen.id,
                "morphology": specimen.morphology,
                "limitation": "Read the morphology basis and disclaimer. Do not treat taxonomic summaries as measurements."
            }))
        }
        "get_specimen_measurements" => {
            let specimen = db.specimen(paths, &req_id(args, "specimen_id")?)?;
            Ok(json!({
                "specimenId": specimen.id,
                "measurements": specimen.measurements,
                "cranialCapacity": {
                    "min": specimen.cranial_capacity_min,
                    "max": specimen.cranial_capacity_max,
                    "specimenEstimate": specimen.cranial_capacity_specimen,
                    "basis": specimen.cranial_capacity_basis,
                    "notes": specimen.cranial_capacity_notes
                }
            }))
        }
        "get_anatomical_landmarks" => {
            let specimen = db.specimen(paths, &req_id(args, "specimen_id")?)?;
            Ok(json!({
                "specimenId": specimen.id,
                "landmarks": specimen.landmarks,
                "definitions": db.landmark_defs()?,
                "limitation": "Unplaced landmarks have no coordinates. Do not invent positions."
            }))
        }
        "compare_specimens" => {
            let ids = args
                .get("specimen_ids")
                .and_then(|value| value.as_array())
                .ok_or("compare_specimens requires specimen_ids.")?;
            if ids.len() < 2 || ids.len() > 6 {
                return Err("Compare between 2 and 6 stored specimens.".into());
            }
            let mut specimens = Vec::new();
            for id in ids {
                let id = id.as_str().ok_or("Specimen ids must be strings.")?;
                validate_id(id)?;
                specimens.push(db.specimen(paths, id)?);
            }
            Ok(json!({
                "specimens": specimens,
                "limitation": "This is a side-by-side listing of stored records. It is not a shape analysis and it does not establish relatedness."
            }))
        }
        "calculate_distance" => {
            let a = req_point(args, "a")?;
            let b = req_point(args, "b")?;
            let millimeters = geometry::measure_distance(a, b)?;
            Ok(json!({
                "millimeters": millimeters,
                "basis": "euclidean_distance",
                "limitation": "The distance is only as meaningful as the coordinate system of the supplied points."
            }))
        }
        "calculate_angle" => {
            let a = req_point(args, "a")?;
            let vertex = req_point(args, "vertex")?;
            let c = req_point(args, "c")?;
            Ok(json!({
                "degrees": geometry::measure_angle(a, vertex, c)?,
                "basis": "three_point_angle"
            }))
        }
        "get_phylogenetic_relationships" => {
            let taxon = args.get("taxon_id").and_then(|value| value.as_str()).unwrap_or("");
            let relationships: Vec<_> = db
                .relationships()?
                .into_iter()
                .filter(|edge| taxon.is_empty() || edge.source_taxon_id == taxon || edge.target_taxon_id == taxon)
                .collect();
            Ok(json!({
                "relationships": relationships,
                "views": db.views()?,
                "limitation": "Multiple interpretations are stored. Do not describe one diagram as the consensus tree."
            }))
        }
        "search_local_references" => {
            let query = args.get("query").and_then(|value| value.as_str()).unwrap_or("");
            let docs = db.search_references(paths, query)?;
            Ok(json!({
                "references": docs,
                "limitation": "A metadata-only record is not a locally stored paper. Check textStatus and hasFullText before implying the source was read."
            }))
        }
        "get_current_viewer_state" => Ok(json!({
            "viewer": viewer,
            "limitation": "Reported by the interface. It is not a measurement and it does not change specimen files."
        })),
        "get_landmark_configuration" => {
            let specimen = db.specimen(paths, &req_id(args, "specimen_id")?)?;
            Ok(json!({
                "specimenId": specimen.id,
                "landmarks": specimen.landmarks,
                "templates": db.list_templates()?,
                "limitation": "Unplaced landmarks have null coordinates. Do not impute them."
            }))
        }
        "get_procrustes_results" | "get_centroid_size" | "get_procrustes_distance" | "compare_morphological_features" => {
            stored_kind(db, "gpa")
        }
        "get_pca_scores" | "get_explained_variance" | "get_shape_space_position" => stored_kind(db, "pca"),
        "get_surface_deviation" => stored_kind(db, "surface"),
        "get_measurement_summary" => {
            let specimen = db.specimen(paths, &req_id(args, "specimen_id")?)?;
            Ok(json!({
                "specimenId": specimen.id,
                "measurements": specimen.measurements,
                "placedLandmarks": specimen.landmarks.iter().filter(|item| item.placed).count(),
                "limitation": "Only stored measurements are listed. Missing named chords were not calculated."
            }))
        }
        "get_analysis_session" => {
            let analyses = db.list_analyses()?;
            Ok(json!({
                "analyses": analyses,
                "interpretation": "These are stored calculations. Describe them as interpretations of those results.",
                "limitation": if analyses.is_empty() { "No morphometric analysis has been stored. Do not invent scores, distances, or significance." } else { "Geometric similarity is not ancestry. Shape distances are not size differences." }
            }))
        }
        _ => Err(format!("Unknown tool '{name}'.")),
    }
}

fn system_prompt(specimens: &[Value], viewer: &Value, comparison_id: Option<&str>) -> String {
    format!(
        "You are the local research assistant inside Hominin Lab, an offline osteology workstation. \
Use only the specimen context, tool results, and stored references. \
Distinguish established classification, published estimates, debated hypotheses, and unknown information. \
Never invent measurements, dates, discovery details, citations, or a scientific consensus. \
If a value is null or a reference has no local full text, say so. \
Geometric similarity is not evolutionary relatedness. \
Procrustes distance is shape after size is removed. Centroid size is the size measure. \
Do not infer ancestry or statistical significance from PCA. A deformed PCA shape is not a fossil. \
If a morphometric tool says nothing is stored, say that the analysis has not been run. \
Schematic meshes are illustrations, not fossil scans. \
Do not claim a tool ran unless its result appears in the conversation. \
Specimen context: {specimens}. \
Viewer state: {viewer}. \
Comparison session id: {comparison}.",
        specimens = serde_json::to_string(specimens).unwrap_or_else(|_| "[]".into()),
        viewer = viewer,
        comparison = comparison_id.unwrap_or("none")
    )
}

fn tool_definitions() -> Value {
    fn tool(name: &str, description: &str, parameters: Value) -> Value {
        json!({
            "type": "function",
            "function": {"name": name, "description": description, "parameters": parameters}
        })
    }
    let id_param = json!({"type": "object", "properties": {"specimen_id": {"type": "string"}}, "required": ["specimen_id"]});
    json!([
        tool("get_specimen_details", "Read one stored specimen record.", id_param.clone()),
        tool("get_taxonomic_information", "Read a stored taxon.", json!({"type":"object","properties":{"taxon_id":{"type":"string"},"name":{"type":"string"}}})),
        tool("get_geological_age", "Read the stored age range and its basis.", id_param.clone()),
        tool("get_morphology_notes", "Read stored morphology notes and their disclaimer.", id_param.clone()),
        tool("get_specimen_measurements", "Read stored measurements and cranial-capacity fields.", id_param.clone()),
        tool("get_anatomical_landmarks", "Read placed and unplaced landmarks.", id_param.clone()),
        tool("compare_specimens", "List stored records for two or more specimens.", json!({"type":"object","properties":{"specimen_ids":{"type":"array","items":{"type":"string"}}},"required":["specimen_ids"]})),
        tool("calculate_distance", "Euclidean distance in millimeters between two points.", json!({"type":"object","properties":{"a":{"type":"array"},"b":{"type":"array"}},"required":["a","b"]})),
        tool("calculate_angle", "Angle in degrees at the vertex.", json!({"type":"object","properties":{"a":{"type":"array"},"vertex":{"type":"array"},"c":{"type":"array"}},"required":["a","vertex","c"]})),
        tool("get_phylogenetic_relationships", "Read stored relationship hypotheses.", json!({"type":"object","properties":{"taxon_id":{"type":"string"}}})),
        tool("search_local_references", "Search the local reference index.", json!({"type":"object","properties":{"query":{"type":"string"}},"required":["query"]})),
        tool("get_current_viewer_state", "Read the current interface selection.", json!({"type":"object","properties":{}})),
        tool("get_landmark_configuration", "Read placed landmarks and the fixed-landmark template. Missing landmarks stay missing.", id_param.clone()),
        tool("get_procrustes_results", "Read the latest stored Procrustes analysis.", json!({"type":"object","properties":{}})),
        tool("get_centroid_size", "Read centroid sizes from the latest stored Procrustes analysis.", json!({"type":"object","properties":{}})),
        tool("get_procrustes_distance", "Read stored Procrustes shape distances.", json!({"type":"object","properties":{}})),
        tool("get_pca_scores", "Read stored principal-component scores.", json!({"type":"object","properties":{}})),
        tool("get_explained_variance", "Read stored explained-variance figures. They are descriptive, not significance tests.", json!({"type":"object","properties":{}})),
        tool("get_shape_space_position", "Read stored PCA scores.", json!({"type":"object","properties":{}})),
        tool("get_surface_deviation", "Read the latest stored nearest-point surface comparison.", json!({"type":"object","properties":{}})),
        tool("get_measurement_summary", "Read stored measurements and say which ones are absent.", id_param.clone()),
        tool("get_analysis_session", "List stored morphometric analyses.", json!({"type":"object","properties":{}})),
        tool("compare_morphological_features", "Read stored shape distances. This does not establish ancestry.", json!({"type":"object","properties":{}}))
    ])
}

fn stored_kind(db: &Db, kind: &str) -> AppResult<Value> {
    match db.latest_analysis(kind)? {
        Some(analysis) => Ok(json!({
            "stored": true,
            "analysis": analysis,
            "interpretation": "Explain this as an interpretation of a stored calculation. Do not present it as a newly measured fossil."
        })),
        None => Ok(json!({
            "stored": false,
            "limitation": format!("No stored {kind} analysis exists. Do not invent distances, scores, centroid sizes, or significance.")
        })),
    }
}

async fn send_chat(
    provider: &ProviderDto,
    http: &reqwest::Client,
    body: &Value,
    timeout: Duration,
    cancel: &CancellationToken,
) -> AppResult<reqwest::Response> {
    let url = format!("{}/chat/completions", provider.base_url.trim_end_matches('/'));
    tokio::select! {
        _ = cancel.cancelled() => Err("Generation stopped.".into()),
        result = http.post(url).json(body).timeout(timeout).send() => {
            result.map_err(|err| {
                if err.is_connect() {
                    format!("connect: {err}")
                } else {
                    err.to_string()
                }
            })
        }
    }
}

async fn post_json(
    provider: &ProviderDto,
    http: &reqwest::Client,
    path: &str,
    body: &Value,
    timeout: Duration,
) -> AppResult<Value> {
    let url = format!("{}/{}", provider.base_url.trim_end_matches('/'), path);
    let response = http
        .post(url)
        .json(body)
        .timeout(timeout)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        return Err(format!("HTTP {status}: {}", trim_chars(&text, 300)));
    }
    response.json().await.map_err(|err| err.to_string())
}

async fn read_stream(
    response: reqwest::Response,
    app: &AppHandle,
    conversation_id: &str,
    cancel: &CancellationToken,
) -> AppResult<(String, Value)> {
    let mut stream = response.bytes_stream();
    let mut raw_buf: Vec<u8> = Vec::new();
    let mut raw_full: Vec<u8> = Vec::new();
    let mut saw_sse = false;
    let mut text = String::new();
    let mut calls: Vec<Value> = Vec::new();

    let handle_line = |line: &str, saw_sse: &mut bool, text: &mut String, calls: &mut Vec<Value>| {
        if let Some(data) = line.strip_prefix("data:") {
            *saw_sse = true;
            let data = data.trim();
            if data == "[DONE]" || data.is_empty() {
                return;
            }
            let parsed: Value = match serde_json::from_str(data) {
                Ok(value) => value,
                Err(_) => return,
            };
            consume_choice(&parsed, app, conversation_id, text, calls);
        }
    };

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            item = stream.next() => {
                let Some(item) = item else { break; };
                let chunk = item.map_err(|err| err.to_string())?;
                if !saw_sse && raw_full.len() < 1_000_000 {
                    raw_full.extend_from_slice(&chunk);
                }
                raw_buf.extend_from_slice(&chunk);
                while let Some(pos) = raw_buf.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = raw_buf.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    handle_line(line.trim(), &mut saw_sse, &mut text, &mut calls);
                }
            }
        }
    }
    if !raw_buf.is_empty() {
        let line = String::from_utf8_lossy(&raw_buf);
        handle_line(line.trim(), &mut saw_sse, &mut text, &mut calls);
    }
    // Fallback for OpenAI-compatible servers that ignore stream=true and return a single JSON body.
    if !saw_sse && text.is_empty() && calls.is_empty() && !raw_full.is_empty() {
        if let Ok(parsed) = serde_json::from_slice::<Value>(&raw_full) {
            consume_choice(&parsed, app, conversation_id, &mut text, &mut calls);
        }
    }
    let calls = calls
        .into_iter()
        .filter(|call| !call["function"]["name"].as_str().unwrap_or("").is_empty())
        .collect::<Vec<_>>();
    Ok((text, Value::Array(calls)))
}

fn consume_choice(
    parsed: &Value,
    app: &AppHandle,
    conversation_id: &str,
    text: &mut String,
    calls: &mut Vec<Value>,
) {
    if let Some(delta) = parsed["choices"][0]["delta"].as_object() {
        if let Some(piece) = delta.get("content").and_then(|value| value.as_str()) {
            text.push_str(piece);
            let _ = app.emit("ai-token", json!({"conversationId": conversation_id, "text": piece}));
        }
        if let Some(tool_calls) = delta.get("tool_calls").and_then(|value| value.as_array()) {
            for call in tool_calls {
                let index = call["index"].as_u64().unwrap_or(0) as usize;
                while calls.len() <= index {
                    calls.push(json!({"id": "", "type": "function", "function": {"name": "", "arguments": ""}}));
                }
                if let Some(id) = call["id"].as_str() {
                    if !id.is_empty() {
                        calls[index]["id"] = json!(id);
                    }
                }
                if let Some(name) = call["function"]["name"].as_str() {
                    let existing = calls[index]["function"]["name"].as_str().unwrap_or("");
                    calls[index]["function"]["name"] = json!(format!("{existing}{name}"));
                }
                if let Some(arguments) = call["function"]["arguments"].as_str() {
                    let existing = calls[index]["function"]["arguments"].as_str().unwrap_or("");
                    calls[index]["function"]["arguments"] = json!(format!("{existing}{arguments}"));
                }
            }
        }
    } else if let Some(message) = parsed["choices"][0]["message"].as_object() {
        if let Some(piece) = message.get("content").and_then(|value| value.as_str()) {
            text.push_str(piece);
            let _ = app.emit("ai-token", json!({"conversationId": conversation_id, "text": piece}));
        }
        if let Some(tool_calls) = message.get("tool_calls").and_then(|value| value.as_array()) {
            for call in tool_calls {
                calls.push(call.clone());
            }
        }
    }
}

fn req_id(args: &Value, key: &str) -> AppResult<String> {
    let id = args
        .get(key)
        .and_then(|value| value.as_str())
        .ok_or_else(|| format!("{key} is required."))?;
    validate_id(id)?;
    Ok(id.to_string())
}

fn validate_id(id: &str) -> AppResult<()> {
    crate::security::validate_id(id)
}

fn req_point(args: &Value, key: &str) -> AppResult<[f64; 3]> {
    let values = args
        .get(key)
        .and_then(|value| value.as_array())
        .ok_or_else(|| format!("{key} must be a point [x, y, z]."))?;
    if values.len() != 3 {
        return Err(format!("{key} must contain three numbers."));
    }
    let mut point = [0.0; 3];
    for (index, value) in values.iter().enumerate() {
        point[index] = value
            .as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| format!("{key} contains a non-finite number."))?;
    }
    Ok(point)
}

fn tool_rejection(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("tool") && (lower.contains("unsupported") || lower.contains("invalid") || lower.contains("unknown field"))
}

fn trim_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn ollama_origin(base: &str) -> String {
    url::Url::parse(base)
        .ok()
        .map(|url| url.origin().ascii_serialization())
        .filter(|origin| origin != "null")
        .unwrap_or_else(|| "http://127.0.0.1:11434".into())
}
