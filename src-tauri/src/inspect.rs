use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::util::{clean, AppResult};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectReport {
    pub format: String,
    pub byte_length: u64,
    pub vertex_count: u64,
    pub face_count: u64,
    pub bbox_min: Option<[f64; 3]>,
    pub bbox_max: Option<[f64; 3]>,
    pub has_normals: bool,
    pub has_indices: bool,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub sidecar: Option<Value>,
}

pub fn inspect_path(path: &Path, sidecar: Option<&Path>) -> AppResult<InspectReport> {
    if !path.is_file() {
        return Err("The specimen file does not exist or is not a file.".into());
    }
    let bytes = fs::read(path).map_err(|err| format!("Could not read the specimen file: {err}"))?;
    if bytes.len() > 2_000_000_000 {
        return Err("Refusing to import a file larger than 2 GB.".into());
    }
    let format = extension(path)?;
    let mut report = match format.as_str() {
        "glb" => inspect_glb(&bytes)?,
        "gltf" => inspect_gltf(&bytes)?,
        "stl" => inspect_stl(&bytes)?,
        "obj" => inspect_obj(&bytes)?,
        "drc" => InspectReport {
            format: "drc".into(),
            byte_length: bytes.len() as u64,
            vertex_count: 0,
            face_count: 0,
            bbox_min: None,
            bbox_max: None,
            has_normals: false,
            has_indices: false,
            warnings: vec!["Draco buffers are decoded in the viewer. Vertex counts are recorded after the copy is opened.".into()],
            errors: vec![],
            sidecar: None,
        },
        other => {
            return Err(format!(
                "Unsupported specimen format '.{other}'. Use GLB, GLTF, STL, OBJ, or a Draco .drc copy."
            ))
        }
    };
    report.byte_length = bytes.len() as u64;
    if bytes.len() > 200_000_000 {
        report.warnings.push(
            "This mesh is larger than 200 MB. Use a lower graphics preset and expect a longer load."
                .into(),
        );
    }
    if report.format != "drc" && report.vertex_count > 0 && report.vertex_count < 100 {
        report.warnings.push(
            "Fewer than 100 vertices. The surface is coarse or incomplete, and it should not be treated as a high-resolution fossil scan."
                .into(),
        );
    }
    if report.format != "drc" && !report.has_normals {
        report.warnings.push(
            "No vertex normals were found. Signed surface distance is less reliable until normals exist on a working copy."
                .into(),
        );
    }
    if let (Some(min), Some(max)) = (report.bbox_min, report.bbox_max) {
        let span = (0..3)
            .map(|axis| (max[axis] - min[axis]).abs())
            .fold(0.0_f64, f64::max);
        if span > 10_000.0 {
            report.warnings.push(
                "The bounding box is very large for a cranium stored in millimeters. Check the scale before measuring."
                    .into(),
            );
        } else if span > 0.0 && span < 2.0 {
            report.warnings.push(
                "The bounding box is smaller than 2 units. If the file is in meters, set the millimeter scale to 1000. The file was not rescaled automatically."
                    .into(),
            );
        }
    }
    if let Some(sidecar) = sidecar {
        report.sidecar = Some(read_sidecar(sidecar)?);
    }
    Ok(report)
}

pub fn read_sidecar(path: &Path) -> AppResult<Value> {
    let text = fs::read_to_string(path).map_err(|err| format!("Could not read sidecar JSON: {err}"))?;
    if text.len() > 1_000_000 {
        return Err("Sidecar metadata is larger than 1 MB.".into());
    }
    let mut value: Value = serde_json::from_str(&text).map_err(|err| format!("Sidecar is not JSON: {err}"))?;
    sanitize_json(&mut value, 0)?;
    if !value.is_object() {
        return Err("Sidecar metadata must be a JSON object.".into());
    }
    Ok(value)
}

fn sanitize_json(value: &mut Value, depth: usize) -> AppResult<()> {
    if depth > 12 {
        return Err("Sidecar metadata is nested too deeply.".into());
    }
    match value {
        Value::String(text) => *text = clean(text, 8_000),
        Value::Array(items) => {
            if items.len() > 500 {
                return Err("A sidecar list is longer than 500 entries.".into());
            }
            for item in items {
                sanitize_json(item, depth + 1)?;
            }
        }
        Value::Object(map) => {
            if map.len() > 200 {
                return Err("A sidecar object has more than 200 fields.".into());
            }
            for item in map.values_mut() {
                sanitize_json(item, depth + 1)?;
            }
        }
        Value::Number(number) => {
            if number.as_f64().is_some_and(|value| !value.is_finite()) {
                return Err("Sidecar metadata contains a non-finite number.".into());
            }
        }
        _ => {}
    }
    Ok(())
}

fn extension(path: &Path) -> AppResult<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .ok_or_else(|| "The specimen file needs an extension.".into())
}

pub fn inspect_glb(bytes: &[u8]) -> AppResult<InspectReport> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err("The file is not a GLB container.".into());
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if version != 2 {
        return Err(format!("Only glTF 2.0 GLB files are supported (found version {version})."));
    }
    if length != bytes.len() {
        return Err("The GLB length does not match the file size. The file may be truncated.".into());
    }
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json_type = &bytes[16..20];
    if json_type != b"JSON" {
        return Err("The first GLB chunk is not JSON.".into());
    }
    let json_end = 20 + json_len;
    if json_end > bytes.len() {
        return Err("The GLB JSON chunk is truncated.".into());
    }
    let json: Value = serde_json::from_slice(&bytes[20..json_end])
        .map_err(|err| format!("The GLB JSON could not be parsed: {err}"))?;
    let mut report = inspect_gltf_value(&json)?;
    report.format = "glb".into();
    if let Some(buffers) = json["buffers"].as_array() {
        if let Some(declared) = buffers.first().and_then(|buffer| buffer["byteLength"].as_u64()) {
            let bin_header = json_end;
            if bin_header + 8 > bytes.len() {
                report.errors.push("The GLB binary chunk header is missing.".into());
            } else {
                let bin_len = u32::from_le_bytes(bytes[bin_header..bin_header + 4].try_into().unwrap()) as u64;
                if bin_len < declared {
                    report.errors.push("The GLB binary chunk is smaller than the declared buffer.".into());
                }
            }
        }
    }
    Ok(report)
}

fn inspect_gltf(bytes: &[u8]) -> AppResult<InspectReport> {
    let json: Value = serde_json::from_slice(bytes)
        .map_err(|err| format!("The glTF JSON could not be parsed: {err}"))?;
    let mut report = inspect_gltf_value(&json)?;
    report.format = "gltf".into();
    if json["buffers"]
        .as_array()
        .is_some_and(|buffers| buffers.iter().any(|buffer| buffer["uri"].is_string()))
    {
        report.warnings.push(
            "This glTF references external buffers. Counts come from the JSON accessors. Keep the companion files beside it if you move the import."
                .into(),
        );
    }
    Ok(report)
}

fn inspect_gltf_value(json: &Value) -> AppResult<InspectReport> {
    let meshes = json["meshes"].as_array().ok_or("The glTF file has no meshes.")?;
    let empty_accessors = Vec::new();
    let accessors = json["accessors"].as_array().unwrap_or(&empty_accessors);
    let mut vertex_count = 0_u64;
    let mut face_count = 0_u64;
    let mut has_normals = false;
    let mut has_indices = false;
    let mut min_pt = [f64::MAX; 3];
    let mut max_pt = [f64::MIN; 3];
    let mut saw_bounds = false;
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if meshes.is_empty() {
        errors.push("The glTF file does not contain a mesh.".into());
    }
    for mesh in meshes {
        let primitives = mesh["primitives"].as_array().cloned().unwrap_or_default();
        if primitives.is_empty() {
            errors.push("A glTF mesh has no primitives.".into());
        }
        for primitive in primitives {
            let position = primitive["attributes"]["POSITION"].as_u64();
            let Some(position) = position else {
                errors.push("A primitive is missing POSITION data.".into());
                continue;
            };
            let Some(accessor) = accessors.get(position as usize) else {
                errors.push("A POSITION accessor is missing.".into());
                continue;
            };
            let count = accessor["count"].as_u64().unwrap_or(0);
            if count == 0 {
                errors.push("A primitive has no vertices.".into());
            }
            vertex_count += count;
            if let (Some(min), Some(max)) = (accessor["min"].as_array(), accessor["max"].as_array()) {
                if min.len() == 3 && max.len() == 3 {
                    saw_bounds = true;
                    for axis in 0..3 {
                        min_pt[axis] = min_pt[axis].min(min[axis].as_f64().unwrap_or(0.0));
                        max_pt[axis] = max_pt[axis].max(max[axis].as_f64().unwrap_or(0.0));
                    }
                }
            } else {
                warnings.push("A POSITION accessor has no bounds. The viewer can still load it.".into());
            }
            if primitive["attributes"]["NORMAL"].is_number() {
                has_normals = true;
            } else {
                warnings.push("A primitive has no normals. You can recompute normals on a copy.".into());
            }
            if let Some(indices) = primitive["indices"].as_u64() {
                has_indices = true;
                match accessors.get(indices as usize).and_then(|item| item["count"].as_u64()) {
                    Some(index_count) => {
                        if index_count % 3 != 0 {
                            errors.push("An index count is not divisible by 3.".into());
                        }
                        face_count += index_count / 3;
                    }
                    None => errors.push("An index accessor is missing.".into()),
                }
            } else {
                face_count += count / 3;
                warnings.push("A primitive is non-indexed.".into());
            }
        }
    }
    if vertex_count == 0 {
        errors.push("No vertices were found.".into());
    }
    if face_count == 0 {
        errors.push("No triangular faces were found.".into());
    }
    Ok(InspectReport {
        format: "gltf".into(),
        byte_length: 0,
        vertex_count,
        face_count,
        bbox_min: saw_bounds.then_some(min_pt),
        bbox_max: saw_bounds.then_some(max_pt),
        has_normals,
        has_indices,
        warnings,
        errors,
        sidecar: None,
    })
}

fn inspect_stl(bytes: &[u8]) -> AppResult<InspectReport> {
    if looks_like_binary_stl(bytes) {
        inspect_binary_stl(bytes)
    } else if bytes.starts_with(b"solid") {
        inspect_ascii_stl(bytes)
    } else {
        Err("The STL file is neither a readable ASCII solid nor a binary STL of the expected length.".into())
    }
}

fn looks_like_binary_stl(bytes: &[u8]) -> bool {
    if bytes.len() < 84 {
        return false;
    }
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    count < 50_000_000 && 84 + count * 50 == bytes.len()
}

fn inspect_binary_stl(bytes: &[u8]) -> AppResult<InspectReport> {
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
    let mut min_pt = [f64::MAX; 3];
    let mut max_pt = [f64::MIN; 3];
    let mut degenerate = 0_u64;
    for index in 0..count as usize {
        let start = 84 + index * 50;
        let mut verts = [[0.0_f64; 3]; 3];
        for vertex in 0..3 {
            for axis in 0..3 {
                let offset = start + 12 + vertex * 12 + axis * 4;
                let value = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as f64;
                if !value.is_finite() {
                    return Err(format!("Triangle {} contains a non-finite coordinate.", index + 1));
                }
                verts[vertex][axis] = value;
                min_pt[axis] = min_pt[axis].min(value);
                max_pt[axis] = max_pt[axis].max(value);
            }
        }
        if triangle_area(&verts[0], &verts[1], &verts[2]) < 1e-12 {
            degenerate += 1;
        }
    }
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    if count == 0 {
        errors.push("The STL contains no triangles.".into());
    }
    if degenerate > 0 {
        warnings.push(format!(
            "{degenerate} degenerate triangles were kept. Source geometry is not discarded."
        ));
    }
    Ok(InspectReport {
        format: "stl".into(),
        byte_length: bytes.len() as u64,
        vertex_count: count as u64 * 3,
        face_count: count as u64,
        bbox_min: (count > 0).then_some(min_pt),
        bbox_max: (count > 0).then_some(max_pt),
        has_normals: true,
        has_indices: false,
        warnings,
        errors,
        sidecar: None,
    })
}

fn inspect_ascii_stl(bytes: &[u8]) -> AppResult<InspectReport> {
    let text = String::from_utf8_lossy(bytes);
    let mut count = 0_u64;
    let mut min_pt = [f64::MAX; 3];
    let mut max_pt = [f64::MIN; 3];
    let mut current = Vec::new();
    let mut degenerate = 0_u64;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("vertex ") {
            let coords = parse_three(rest)?;
            for axis in 0..3 {
                min_pt[axis] = min_pt[axis].min(coords[axis]);
                max_pt[axis] = max_pt[axis].max(coords[axis]);
            }
            current.push(coords);
            if current.len() == 3 {
                count += 1;
                if triangle_area(&current[0], &current[1], &current[2]) < 1e-12 {
                    degenerate += 1;
                }
                current.clear();
            }
        }
    }
    if count == 0 {
        return Err("The ASCII STL does not contain any triangles.".into());
    }
    let mut warnings = vec!["ASCII STL stores unshared vertices, so the vertex count is three times the face count.".into()];
    if degenerate > 0 {
        warnings.push(format!("{degenerate} degenerate triangles were kept."));
    }
    Ok(InspectReport {
        format: "stl".into(),
        byte_length: bytes.len() as u64,
        vertex_count: count * 3,
        face_count: count,
        bbox_min: Some(min_pt),
        bbox_max: Some(max_pt),
        has_normals: true,
        has_indices: false,
        warnings,
        errors: vec![],
        sidecar: None,
    })
}

fn inspect_obj(bytes: &[u8]) -> AppResult<InspectReport> {
    let text = String::from_utf8_lossy(bytes);
    let mut vertices = Vec::new();
    let mut faces = 0_u64;
    let mut has_normals = false;
    let mut min_pt = [f64::MAX; 3];
    let mut max_pt = [f64::MIN; 3];
    let mut errors = Vec::new();
    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            match parse_three(rest) {
                Ok(coords) => {
                    for axis in 0..3 {
                        min_pt[axis] = min_pt[axis].min(coords[axis]);
                        max_pt[axis] = max_pt[axis].max(coords[axis]);
                    }
                    vertices.push(coords);
                }
                Err(err) => errors.push(format!("Line {}: {err}", line_no + 1)),
            }
        } else if line.starts_with("vn ") {
            has_normals = true;
        } else if let Some(rest) = line.strip_prefix("f ") {
            let corners: Vec<&str> = rest.split_whitespace().collect();
            if corners.len() < 3 {
                errors.push(format!("Line {}: a face needs at least three vertices.", line_no + 1));
                continue;
            }
            for corner in &corners {
                let index_token = corner.split('/').next().unwrap_or("");
                match index_token.parse::<i64>() {
                    Ok(index) => {
                        let resolved = if index > 0 {
                            index as usize
                        } else if index < 0 {
                            vertices.len().saturating_sub((-index) as usize).saturating_add(1)
                        } else {
                            0
                        };
                        if resolved == 0 || resolved > vertices.len() {
                            errors.push(format!(
                                "Line {}: vertex index {index} is outside the file.",
                                line_no + 1
                            ));
                        }
                    }
                    Err(_) => errors.push(format!("Line {}: invalid face index.", line_no + 1)),
                }
            }
            faces += corners.len() as u64 - 2;
        }
    }
    if vertices.is_empty() {
        errors.push("The OBJ file has no vertices.".into());
    }
    if faces == 0 {
        errors.push("The OBJ file has no faces.".into());
    }
    let mut warnings = Vec::new();
    if !has_normals {
        warnings.push("The OBJ file has no vertex normals. You can recompute normals on a copy.".into());
    }
    Ok(InspectReport {
        format: "obj".into(),
        byte_length: bytes.len() as u64,
        vertex_count: vertices.len() as u64,
        face_count: faces,
        bbox_min: (!vertices.is_empty()).then_some(min_pt),
        bbox_max: (!vertices.is_empty()).then_some(max_pt),
        has_normals,
        has_indices: true,
        warnings,
        errors,
        sidecar: None,
    })
}

fn parse_three(text: &str) -> AppResult<[f64; 3]> {
    let mut values = [0.0; 3];
    let mut parts = text.split_whitespace();
    for slot in &mut values {
        let token = parts.next().ok_or("Expected three coordinates.")?;
        let value: f64 = token
            .parse()
            .map_err(|_| format!("Could not read coordinate '{token}'."))?;
        if !value.is_finite() {
            return Err(format!("Coordinate '{token}' is not finite."));
        }
        *slot = value;
    }
    Ok(values)
}

fn triangle_area(a: &[f64; 3], b: &[f64; 3], c: &[f64; 3]) -> f64 {
    let ux = b[0] - a[0];
    let uy = b[1] - a[1];
    let uz = b[2] - a[2];
    let vx = c[0] - a[0];
    let vy = c[1] - a[1];
    let vz = c[2] - a[2];
    let cx = uy * vz - uz * vy;
    let cy = uz * vx - ux * vz;
    let cz = ux * vy - uy * vx;
    0.5 * (cx * cx + cy * cy + cz * cz).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_stl_triangle_is_counted() {
        let mut bytes = vec![0_u8; 84 + 50];
        bytes[80..84].copy_from_slice(&1_u32.to_le_bytes());
        write_f32(&mut bytes, 84 + 12, 0.0);
        write_f32(&mut bytes, 84 + 24, 1.0);
        write_f32(&mut bytes, 84 + 28, 0.0);
        write_f32(&mut bytes, 84 + 36, 0.0);
        write_f32(&mut bytes, 84 + 40, 1.0);
        let report = inspect_binary_stl(&bytes).unwrap();
        assert_eq!(report.face_count, 1);
        assert!(report.errors.is_empty());
    }

    #[test]
    fn bundled_schematic_parses() {
        let bytes = include_bytes!("../resources/specimens/tm266-schematic.glb");
        let report = inspect_glb(bytes).unwrap();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.vertex_count, 2337);
        assert_eq!(report.face_count, 4480);
        assert!(report.has_normals);
    }

    fn write_f32(bytes: &mut [u8], offset: usize, value: f32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
}
