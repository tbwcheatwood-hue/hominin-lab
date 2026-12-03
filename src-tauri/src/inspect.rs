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

pub const MAX_SPECIMEN_BYTES: u64 = 2_000_000_000;

pub fn inspect_path(path: &Path, sidecar: Option<&Path>) -> AppResult<InspectReport> {
    let (report, _) = inspect_path_with_bytes(path, sidecar)?;
    Ok(report)
}

pub fn inspect_path_with_bytes(path: &Path, sidecar: Option<&Path>) -> AppResult<(InspectReport, Vec<u8>)> {
    if !path.is_file() {
        return Err("The specimen file does not exist or is not a file.".into());
    }
    let meta = fs::metadata(path).map_err(|err| format!("Could not read the specimen metadata: {err}"))?;
    if meta.len() > MAX_SPECIMEN_BYTES {
        return Err("Refusing to import a file larger than 2 GB.".into());
    }
    let bytes = fs::read(path).map_err(|err| format!("Could not read the specimen file: {err}"))?;
    if bytes.len() as u64 > MAX_SPECIMEN_BYTES {
        return Err("Refusing to import a file larger than 2 GB.".into());
    }
    let format = extension(path)?;
    let mut report = inspect_bytes(&format, &bytes)?;
    if let Some(sidecar) = sidecar {
        report.sidecar = Some(read_sidecar(sidecar)?);
    }
    Ok((report, bytes))
}

pub fn inspect_bytes(format: &str, bytes: &[u8]) -> AppResult<InspectReport> {
    let format = format.to_ascii_lowercase();
    let mut report = match format.as_str() {
        "glb" => inspect_glb(bytes)?,
        "gltf" => inspect_gltf(bytes)?,
        "stl" => inspect_stl(bytes)?,
        "obj" => inspect_obj(bytes)?,
        "drc" => {
            if bytes.len() < 5 || &bytes[0..5] != b"DRACO" {
                return Err("The file does not start with a DRACO header.".into());
            }
            InspectReport {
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
            }
        }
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
    Ok(report)
}

pub fn gltf_external_uris(bytes: &[u8]) -> AppResult<Vec<String>> {
    let json: Value = serde_json::from_slice(bytes)
        .map_err(|err| format!("The glTF JSON could not be parsed: {err}"))?;
    let mut uris = Vec::new();
    for section in ["buffers", "images"] {
        if let Some(items) = json[section].as_array() {
            for item in items {
                if let Some(uri) = item["uri"].as_str() {
                    if uri.starts_with("data:") {
                        continue;
                    }
                    if uri.contains("://") {
                        return Err(format!(
                            "Refusing glTF external network URI '{uri}'. Offline imports only accept embedded data URIs or local relative files."
                        ));
                    }
                    crate::security::safe_relative(uri)?;
                    if !uris.iter().any(|existing| existing == uri) {
                        uris.push(uri.to_string());
                    }
                }
            }
        }
    }
    Ok(uris)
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
        Value::Number(number) if number.as_f64().is_some_and(|value| !value.is_finite()) => {
            return Err("Sidecar metadata contains a non-finite number.".into());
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
    let json_end = 20_usize
        .checked_add(json_len)
        .ok_or("The GLB JSON chunk length overflows.")?;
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
            if bin_header.checked_add(8).is_none_or(|end| end > bytes.len()) {
                report.errors.push("The GLB binary chunk header is missing.".into());
            } else {
                let bin_len = u32::from_le_bytes(bytes[bin_header..bin_header + 4].try_into().unwrap()) as u64;
                let bin_type = &bytes[bin_header + 4..bin_header + 8];
                if bin_type != b"BIN\0" {
                    report.errors.push("The second GLB chunk is not a binary chunk.".into());
                } else if bin_len < declared {
                    report.errors.push("The GLB binary chunk is smaller than the declared buffer.".into());
                } else if (bin_header as u64)
                    .checked_add(8)
                    .and_then(|v| v.checked_add(bin_len))
                    .is_none_or(|end| end > bytes.len() as u64)
                {
                    report.errors.push("The GLB binary chunk is truncated.".into());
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
    match gltf_external_uris(bytes) {
        Ok(uris) if !uris.is_empty() => {
            report.warnings.push(
                "This glTF references local companion files (buffers or images). Companion files beside the glTF are copied during import."
                    .into(),
            );
        }
        Ok(_) => {}
        Err(err) => report.errors.push(err),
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
                    let parsed_min: Option<Vec<f64>> = min
                        .iter()
                        .map(|v| v.as_f64().filter(|n| n.is_finite()))
                        .collect();
                    let parsed_max: Option<Vec<f64>> = max
                        .iter()
                        .map(|v| v.as_f64().filter(|n| n.is_finite()))
                        .collect();
                    if let (Some(pmin), Some(pmax)) = (parsed_min, parsed_max) {
                        saw_bounds = true;
                        for axis in 0..3 {
                            min_pt[axis] = min_pt[axis].min(pmin[axis]);
                            max_pt[axis] = max_pt[axis].max(pmax[axis]);
                        }
                    } else {
                        errors.push("A POSITION accessor has non-finite bounds.".into());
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
    } else if starts_with_ascii_solid(bytes) {
        inspect_ascii_stl(bytes)
    } else {
        Err("The STL file is neither a readable ASCII solid nor a binary STL of the expected length.".into())
    }
}

fn starts_with_ascii_solid(bytes: &[u8]) -> bool {
    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let prefix: Vec<u8> = trimmed
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(5)
        .map(|b| b.to_ascii_lowercase())
        .collect();
    prefix == b"solid"
}

fn looks_like_binary_stl(bytes: &[u8]) -> bool {
    if bytes.len() < 84 {
        return false;
    }
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    count < 50_000_000
        && count
            .checked_mul(50)
            .and_then(|tri_bytes| tri_bytes.checked_add(84))
            == Some(bytes.len())
}

fn inspect_binary_stl(bytes: &[u8]) -> AppResult<InspectReport> {
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
    let mut min_pt = [f64::MAX; 3];
    let mut max_pt = [f64::MIN; 3];
    let mut degenerate = 0_u64;
    for index in 0..count as usize {
        let start = 84 + index * 50;
        let mut verts = [[0.0_f64; 3]; 3];
        for (vertex, slot) in verts.iter_mut().enumerate() {
            for axis in 0..3 {
                let offset = start + 12 + vertex * 12 + axis * 4;
                let value = f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as f64;
                if !value.is_finite() {
                    return Err(format!("Triangle {} contains a non-finite coordinate.", index + 1));
                }
                slot[axis] = value;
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
        let mut tokens = line.split_whitespace();
        if tokens
            .next()
            .is_some_and(|head| head.eq_ignore_ascii_case("vertex"))
        {
            let rest = line[6..].trim();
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
    if !current.is_empty() {
        return Err("The ASCII STL ended mid-triangle.".into());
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
        let mut parts = line.split_whitespace();
        let Some(head) = parts.next() else {
            continue;
        };
        if head == "v" {
            let rest = line[1..].trim_start();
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
        } else if head == "vn" {
            has_normals = true;
        } else if head == "f" {
            let corners: Vec<&str> = parts.collect();
            if corners.len() < 3 {
                errors.push(format!("Line {}: a face needs at least three vertices.", line_no + 1));
                continue;
            }
            for corner in &corners {
                let index_token = corner.split('/').next().unwrap_or("");
                match index_token.parse::<i64>() {
                    Ok(index) => {
                        let valid = if index > 0 {
                            (index as u64) <= vertices.len() as u64
                        } else if index < 0 {
                            let abs = index.unsigned_abs();
                            abs >= 1 && abs <= vertices.len() as u64
                        } else {
                            false
                        };
                        if !valid {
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

    #[test]
    fn obj_rejects_out_of_bounds_negative_index_and_handles_tabs() {
        let bad = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -10 -2 -1\n";
        let report = inspect_obj(bad).unwrap();
        assert!(!report.errors.is_empty(), "expected negative OOB index error");

        let good = b"v\t0\t0\t0\nv\t1\t0\t0\nv\t0\t1\t0\nvn\t0\t0\t1\nf\t-3//1\t-2//1\t-1//1\n";
        let ok_report = inspect_obj(good).unwrap();
        assert!(ok_report.errors.is_empty(), "{:?}", ok_report.errors);
        assert_eq!(ok_report.vertex_count, 3);
        assert_eq!(ok_report.face_count, 1);
        assert!(ok_report.has_normals);
    }

    #[test]
    fn ascii_stl_handles_bom_and_rejects_incomplete_triangle() {
        let bom_stl = "\u{FEFF}solid test\n  facet normal 0 0 1\n    outer loop\n      vertex 0 0 0\n      vertex 1 0 0\n      vertex 0 1 0\n    endloop\n  endfacet\nendsolid test\n";
        let ok = inspect_stl(bom_stl.as_bytes()).unwrap();
        assert_eq!(ok.face_count, 1);

        let truncated = b"solid broken\nvertex 0 0 0\nvertex 1 0 0\nendsolid broken\n";
        assert!(inspect_stl(truncated).is_err());
    }

    #[test]
    fn gltf_blocks_remote_urls_and_drc_checks_magic() {
        let remote_gltf = br#"{
            "asset": {"version": "2.0"},
            "buffers": [{"uri": "https://evil.example/mesh.bin", "byteLength": 36}],
            "accessors": [{"count": 3, "type": "VEC3", "componentType": 5126, "min": [0,0,0], "max": [1,1,0]}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}]
        }"#;
        let report = inspect_gltf(remote_gltf).unwrap();
        assert!(!report.errors.is_empty());

        assert!(inspect_bytes("drc", b"not-a-draco-file").is_err());
        assert!(inspect_bytes("drc", b"DRACO\x01\x02").is_ok());
    }
}
