use std::collections::HashMap;

use nalgebra::DMatrix;
use rusqlite::params;
use serde_json::{json, Value};

use crate::db::Db;
use crate::geometry::{self, apply_point};
use crate::util::{finite, new_id, now, whitelist, AppResult};

const GPA_ALGORITHM: &str = "partial-gpa-1";
const PCA_ALGORITHM: &str = "pca-svd-1";
const SLIDE_ALGORITHM: &str = "curve-tangent-slide-1";
const SURFACE_ALGORITHM: &str = "grid-nearest-1";

#[derive(Clone)]
pub(crate) struct Placed {
    key: String,
    point: [f64; 3],
}

pub fn centroid_size(points: &[[f64; 3]]) -> AppResult<f64> {
    if points.len() < 3 {
        return Err("Centroid size needs at least three landmarks.".into());
    }
    let center = mean_points(points)?;
    let mut sum = 0.0;
    for point in points {
        let dx = point[0] - center[0];
        let dy = point[1] - center[1];
        let dz = point[2] - center[2];
        sum += dx * dx + dy * dy + dz * dz;
    }
    Ok(sum.sqrt())
}

pub(crate) fn generalized_procrustes(
    specimen_ids: &[String],
    configurations: &[Vec<Placed>],
    tolerance: f64,
    max_iterations: usize,
) -> AppResult<Value> {
    if specimen_ids.len() != configurations.len() || specimen_ids.len() < 2 {
        return Err("Procrustes analysis needs at least two specimens.".into());
    }
    if specimen_ids.len() > 48 {
        return Err("This build analyzes at most 48 specimens at once.".into());
    }
    {
        let mut seen = std::collections::HashSet::new();
        for id in specimen_ids {
            if !seen.insert(id) {
                return Err("Select each specimen only once for Procrustes analysis.".into());
            }
        }
    }
    for config in configurations {
        for placed in config {
            for value in placed.point {
                finite(value, "Landmark coordinate")?;
            }
        }
    }
    let mut keys: Vec<String> = configurations
        .iter()
        .flat_map(|config| config.iter().map(|point| point.key.clone()))
        .collect();
    keys.sort();
    keys.dedup();
    let shared: Vec<String> = keys
        .iter()
        .filter(|key| configurations.iter().all(|config| config.iter().any(|point| point.key == **key)))
        .cloned()
        .collect();
    let missing: Vec<Value> = specimen_ids
        .iter()
        .zip(configurations.iter())
        .map(|(id, config)| {
            let absent: Vec<&String> = keys.iter().filter(|key| !config.iter().any(|point| point.key == **key)).collect();
            json!({"specimenId": id, "landmarks": absent})
        })
        .filter(|item| !item["landmarks"].as_array().unwrap().is_empty())
        .collect();
    if shared.len() < 3 {
        return Err(
            "Fewer than three landmarks are present on every selected specimen. Missing landmarks were not estimated."
                .into(),
        );
    }
    let mut raw = Vec::new();
    let mut sizes = Vec::new();
    for config in configurations {
        let points = shared
            .iter()
            .map(|key| config.iter().find(|point| point.key == *key).unwrap().point)
            .collect::<Vec<_>>();
        let size = centroid_size(&points)?;
        if size < 1e-8 {
            return Err("A configuration has coincident landmarks, so its centroid size is zero.".into());
        }
        sizes.push(size);
        raw.push(points);
    }
    let mut aligned: Vec<Vec<[f64; 3]>> = raw
        .iter()
        .zip(sizes.iter())
        .map(|(points, size)| normalize(points, *size))
        .collect::<AppResult<Vec<_>>>()?;
    // Start from the first normalized configuration as the initial reference so
    // opposite/180-degree rotated configurations cannot cancel out in the initial mean.
    let mut consensus = aligned[0].clone();
    let mut converged = false;
    let mut iterations = 0;
    for step in 1..=max_iterations {
        iterations = step;
        let mut next = Vec::with_capacity(aligned.len());
        for shape in &aligned {
            let fit = geometry::align("kabsch", shape, &consensus, false)?;
            let moved = shape
                .iter()
                .copied()
                .map(|point| apply_point(&fit.matrix, point))
                .collect::<Vec<_>>();
            next.push(recenter(&moved)?);
        }
        let updated = average(&next)?;
        let change = procrustes_distance(&consensus, &updated);
        aligned = next;
        consensus = updated;
        if change < tolerance {
            converged = true;
            break;
        }
    }
    let residuals: Vec<Value> = specimen_ids
        .iter()
        .zip(aligned.iter())
        .map(|(id, shape)| {
            json!({
                "specimenId": id,
                "procrustesDistanceToConsensus": procrustes_distance(shape, &consensus)
            })
        })
        .collect();
    let mut pairwise = Vec::new();
    for left in 0..aligned.len() {
        for right in (left + 1)..aligned.len() {
            pairwise.push(json!({
                "a": specimen_ids[left],
                "b": specimen_ids[right],
                "procrustesDistance": procrustes_distance(&aligned[left], &aligned[right])
            }));
        }
    }
    let warning = sample_warning(specimen_ids.len());
    Ok(json!({
        "algorithm": GPA_ALGORITHM,
        "tolerance": tolerance,
        "maxIterations": max_iterations,
        "iterations": iterations,
        "converged": converged,
        "sharedLandmarks": shared,
        "missing": missing,
        "centroidSizes": specimen_ids.iter().zip(sizes.iter()).map(|(id, size)| json!({
            "specimenId": id,
            "centroidSize": size,
            "unit": "coordinate units of the placed landmarks, millimeters when the mesh scale is millimeters"
        })).collect::<Vec<_>>(),
        "residuals": residuals,
        "pairwise": pairwise,
        "consensus": points_json(&shared, &consensus),
        "aligned": specimen_ids.iter().zip(aligned.iter()).map(|(id, shape)| json!({
            "specimenId": id,
            "points": points_json(&shared, shape)
        })).collect::<Vec<_>>(),
        "sampleSize": specimen_ids.len(),
        "warning": warning,
        "shapeNote": "Each configuration was centered and divided by its centroid size before rotation. The reported distances are shape distances. Centroid size is the separate size measure.",
        "ancestryNote": "A smaller Procrustes distance means the shared landmarks are more similar after size is removed. It is not evidence of ancestry or taxonomic identity."
    }))
}

pub fn principal_components(gpa: &Value) -> AppResult<Value> {
    let aligned = gpa["aligned"].as_array().ok_or("The Procrustes result has no aligned coordinates.")?;
    if aligned.len() < 3 {
        return Err(
            "PCA needs at least three specimens. No components were invented for a smaller sample.".into(),
        );
    }
    let keys: Vec<String> = gpa["sharedLandmarks"]
        .as_array()
        .ok_or("The Procrustes result does not list shared landmarks.")?
        .iter()
        .filter_map(|value| value.as_str().map(str::to_string))
        .collect();
    let mut matrix_rows = Vec::new();
    let mut ids = Vec::new();
    for shape in aligned {
        let id = shape["specimenId"].as_str().unwrap_or("").to_string();
        let mut row = Vec::new();
        for key in &keys {
            let point = shape["points"]
                .as_array()
                .and_then(|points| points.iter().find(|item| item["key"].as_str() == Some(key)))
                .and_then(|item| item["position"].as_array())
                .ok_or_else(|| format!("Aligned coordinates are missing {key}."))?;
            if point.iter().any(|value| value.is_null()) {
                return Err(format!("PCA refused {id} because {key} is missing. It was not imputed."));
            }
            for value in point {
                row.push(value.as_f64().ok_or("An aligned coordinate is not a number.")?);
            }
        }
        ids.push(id);
        matrix_rows.push(row);
    }
    let n = matrix_rows.len();
    let p = matrix_rows[0].len();
    let mut mean = vec![0.0; p];
    for row in &matrix_rows {
        for (index, value) in row.iter().enumerate() {
            mean[index] += value;
        }
    }
    for value in &mut mean {
        *value /= n as f64;
    }
    let mut centered = DMatrix::zeros(n, p);
    for (row_index, row) in matrix_rows.iter().enumerate() {
        for (column, value) in row.iter().enumerate() {
            centered[(row_index, column)] = value - mean[column];
        }
    }
    let svd = centered.svd(true, true);
    let u = svd.u.ok_or("PCA could not decompose the shape matrix.")?;
    let v_t = svd.v_t.ok_or("PCA could not decompose the shape matrix.")?;
    let singular = svd.singular_values;
    let mut eigenvalues = Vec::new();
    for value in singular.iter() {
        eigenvalues.push(value * value / (n as f64 - 1.0));
    }
    let total: f64 = eigenvalues.iter().copied().filter(|value| *value > 0.0).sum();
    if total < 1e-14 {
        return Ok(json!({
            "algorithm": PCA_ALGORITHM,
            "sampleSize": n,
            "landmarkCount": keys.len(),
            "components": [],
            "scores": ids.iter().map(|id| json!({"specimenId": id, "scores": []})).collect::<Vec<_>>(),
            "mean": mean_json(&keys, &mean),
            "warning": "The aligned shapes have no detectable shape variance. No principal component was reported.",
            "representationNote": "A principal-component shape is a statistical summary. It is not a fossil and it is not an ancestor."
        }));
    }
    let mut components = Vec::new();
    let mut cumulative = 0.0;
    let limit = (n - 1).min(singular.len());
    for index in 0..limit {
        let eigenvalue = eigenvalues[index];
        if eigenvalue <= total * 1e-10 {
            continue;
        }
        let explained = eigenvalue / total;
        cumulative += explained;
        let mut loadings = Vec::new();
        for (landmark_index, key) in keys.iter().enumerate() {
            let offset = landmark_index * 3;
            loadings.push(json!({
                "key": key,
                "vector": [v_t[(index, offset)], v_t[(index, offset + 1)], v_t[(index, offset + 2)]]
            }));
        }
        components.push(json!({
            "index": index + 1,
            "eigenvalue": eigenvalue,
            "explained": explained,
            "cumulative": cumulative,
            "loadings": loadings
        }));
    }
    let mut scores = Vec::new();
    for row in 0..n {
        let mut row_scores = Vec::new();
        for index in 0..components.len() {
            row_scores.push(u[(row, index)] * singular[index]);
        }
        scores.push(json!({"specimenId": ids[row], "scores": row_scores}));
    }
    Ok(json!({
        "algorithm": PCA_ALGORITHM,
        "sampleSize": n,
        "landmarkCount": keys.len(),
        "components": components,
        "scores": scores,
        "mean": mean_json(&keys, &mean),
        "warning": sample_warning(n),
        "significance": "No p-value was computed. Explained variance is descriptive.",
        "representationNote": "A principal-component shape is a statistical summary of aligned landmarks. It is not a fossil and it is not an ancestor."
    }))
}

pub fn deform(pca: &Value, component: usize, standard_deviations: f64) -> AppResult<Value> {
    if !(-3.0..=3.0).contains(&standard_deviations) {
        return Err("Deformation is limited to three standard deviations either side of the mean.".into());
    }
    let components = pca["components"].as_array().ok_or("This analysis has no principal components.")?;
    let selected = components
        .iter()
        .find(|item| item["index"].as_u64() == Some(component as u64))
        .ok_or("That component was not stored.")?;
    let eigenvalue = selected["eigenvalue"].as_f64().unwrap_or(0.0);
    let scale = standard_deviations * eigenvalue.sqrt();
    let mean = pca["mean"].as_array().ok_or("The mean shape was not stored.")?;
    let loadings = selected["loadings"].as_array().ok_or("The component has no loadings.")?;
    let mut points = Vec::new();
    for landmark in mean {
        let key = landmark["key"].as_str().unwrap_or("");
        let position = landmark["position"].as_array().ok_or("The mean landmark has no position.")?;
        let loading = loadings
            .iter()
            .find(|item| item["key"].as_str() == Some(key))
            .and_then(|item| item["vector"].as_array())
            .ok_or("A loading is missing.")?;
        let moved = [
            position[0].as_f64().unwrap_or(0.0) + scale * loading[0].as_f64().unwrap_or(0.0),
            position[1].as_f64().unwrap_or(0.0) + scale * loading[1].as_f64().unwrap_or(0.0),
            position[2].as_f64().unwrap_or(0.0) + scale * loading[2].as_f64().unwrap_or(0.0),
        ];
        points.push(json!({"key": key, "position": moved}));
    }
    Ok(json!({
        "component": component,
        "standardDeviations": standard_deviations,
        "points": points,
        "label": format!("Statistical landmark shape at {standard_deviations:+.2} SD on PC{component}. This is not a fossil and it is not an ancestor.")
    }))
}

pub fn slide_along_curve(current: [f64; 3], target: [f64; 3], curve: &[[f64; 3]]) -> AppResult<[f64; 3]> {
    if curve.len() < 2 {
        return Err("A sliding curve needs at least two points.".into());
    }
    for value in current {
        finite(value, "Landmark coordinate")?;
    }
    for value in target {
        finite(value, "Target coordinate")?;
    }
    for point in curve {
        for value in point {
            finite(*value, "Curve point")?;
        }
    }
    let lengths: Vec<f64> = curve
        .windows(2)
        .map(|seg| segment_length(seg[0], seg[1]))
        .collect();
    if lengths.iter().any(|len| *len < 1e-8) {
        return Err("The sliding curve has a zero-length segment.".into());
    }
    let (mut seg_idx, mut t) = nearest_segment_param(current, curve);
    let last_seg = lengths.len() - 1;
    for _ in 0..24 {
        let start = curve[seg_idx];
        let end = curve[seg_idx + 1];
        let len = lengths[seg_idx];
        let position = point_on_segment(start, end, t);
        let tangent = [
            (end[0] - start[0]) / len,
            (end[1] - start[1]) / len,
            (end[2] - start[2]) / len,
        ];
        let residual = [
            target[0] - position[0],
            target[1] - position[1],
            target[2] - position[2],
        ];
        let mut step = residual[0] * tangent[0] + residual[1] * tangent[1] + residual[2] * tangent[2];
        if step.abs() < 1e-7 {
            break;
        }
        // Walk along the piecewise-linear curve across segment joints instead of sticking at vertices.
        let mut moved = false;
        while step > 1e-9 {
            let remaining = (1.0 - t) * lengths[seg_idx];
            if step <= remaining {
                t += step / lengths[seg_idx];
                moved = true;
                break;
            }
            if seg_idx == last_seg {
                if (1.0 - t) > 1e-9 {
                    moved = true;
                }
                t = 1.0;
                break;
            }
            step -= remaining;
            seg_idx += 1;
            t = 0.0;
            moved = true;
        }
        while step < -1e-9 {
            let remaining = t * lengths[seg_idx];
            if -step <= remaining {
                t += step / lengths[seg_idx];
                moved = true;
                break;
            }
            if seg_idx == 0 {
                if t > 1e-9 {
                    moved = true;
                }
                t = 0.0;
                break;
            }
            step += remaining;
            seg_idx -= 1;
            t = 1.0;
            moved = true;
        }
        if !moved {
            break;
        }
    }
    Ok(point_on_segment(curve[seg_idx], curve[seg_idx + 1], t))
}

pub fn surface_distances(
    source: &[[f64; 3]],
    target: &[[f64; 3]],
    normals: Option<&[[f64; 3]]>,
    cell: f64,
) -> AppResult<Value> {
    if source.is_empty() || target.is_empty() {
        return Err("Surface comparison needs points on both meshes.".into());
    }
    if source.len() > 8000 || target.len() > 8000 {
        return Err("Surface comparison accepts at most 8000 sampled points per mesh.".into());
    }
    if !cell.is_finite() || !(0.05..100.0).contains(&cell) {
        return Err("The spatial cell size must be between 0.05 and 100.".into());
    }
    for point in source {
        for value in point {
            finite(*value, "Source surface point")?;
        }
    }
    for point in target {
        for value in point {
            finite(*value, "Target surface point")?;
        }
    }
    if let Some(norms) = normals {
        for normal in norms {
            for value in normal {
                finite(*value, "Surface normal")?;
            }
        }
    }
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (index, point) in target.iter().enumerate() {
        grid.entry(cell_of(*point, cell)).or_default().push(index);
    }
    let mut distances = Vec::with_capacity(source.len());
    let mut signed = Vec::new();
    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    let mut max = 0.0_f64;
    let mut signed_sum = 0.0;
    let use_sign = normals
        .map(|values| {
            values.len() == target.len()
                && values.iter().all(|n| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) > 1e-12)
        })
        .unwrap_or(false);
    for point in source {
        let (nearest, distance) = nearest_grid(*point, target, &grid, cell);
        distances.push(distance);
        sum += distance;
        sum_sq += distance * distance;
        max = max.max(distance);
        if use_sign {
            let normal = normals.unwrap()[nearest];
            let delta = [point[0] - target[nearest][0], point[1] - target[nearest][1], point[2] - target[nearest][2]];
            let sign = if delta[0] * normal[0] + delta[1] * normal[1] + delta[2] * normal[2] >= 0.0 { 1.0 } else { -1.0 };
            let value = sign * distance;
            signed.push(value);
            signed_sum += value;
        }
    }
    let count = source.len() as f64;
    Ok(json!({
        "algorithm": SURFACE_ALGORITHM,
        "count": source.len(),
        "cell": cell,
        "meanUnsigned": sum / count,
        "rms": (sum_sq / count).sqrt(),
        "maxUnsigned": max,
        "meanSigned": if use_sign { Some(signed_sum / count) } else { None },
        "signed": use_sign,
        "distances": distances,
        "signedDistances": if use_sign { Some(signed) } else { None },
        "unit": "same units as the sampled coordinates",
        "limitation": "Nearest-point distance depends on alignment, sample density, holes, and reconstruction. It is not by itself a biological shape difference or a statement of relatedness."
    }))
}

impl Db {
    pub fn ensure_landmark_template(&self) -> AppResult<()> {
        let exists: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM landmark_templates WHERE id = 'template-cranial-fixed'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if exists > 0 {
            return Ok(());
        }
        self.conn
            .execute(
                "INSERT INTO landmark_templates(id, name, version, notes, created_at)
                 VALUES ('template-cranial-fixed', 'Cranial fixed landmarks', 1, ?1, ?2)",
                params![
                    "Fourteen laboratory landmarks. Bilateral points are separate left and right keys. Missing landmarks are not filled in. This template contains no semilandmarks.",
                    now()
                ],
            )
            .map_err(|err| err.to_string())?;
        let mut statement = self
            .conn
            .prepare("SELECT name, bilateral, description FROM landmark_definitions ORDER BY name")
            .map_err(|err| err.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?))
            })
            .map_err(|err| err.to_string())?;
        for row in rows {
            let (name, bilateral, description) = row.map_err(|err| err.to_string())?;
            let sides: &[&str] = if bilateral == 1 { &["left", "right"] } else { &["midline"] };
            for side in sides {
                self.conn
                    .execute(
                        "INSERT INTO template_landmarks(id, template_id, landmark_key, name, side, class, required, description)
                         VALUES (?1, 'template-cranial-fixed', ?2, ?3, ?4, 'fixed', 0, ?5)",
                        params![new_id("tlm"), format!("{name}|{side}"), name, side, description],
                    )
                    .map_err(|err| err.to_string())?;
            }
        }
        Ok(())
    }

    pub fn list_templates(&self) -> AppResult<Vec<Value>> {
        self.ensure_landmark_template()?;
        let mut statement = self
            .conn
            .prepare("SELECT id, name, version, notes FROM landmark_templates ORDER BY name")
            .map_err(|err| err.to_string())?;
        let rows = statement
            .query_map([], |row| Ok(json!({"id": row.get::<_, String>(0)?, "name": row.get::<_, String>(1)?, "version": row.get::<_, i64>(2)?, "notes": row.get::<_, String>(3)?})))
            .map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn analyze_gpa(
        &self,
        specimen_ids: &[String],
        template_id: Option<&str>,
        tolerance: f64,
        max_iterations: usize,
    ) -> AppResult<Value> {
        self.ensure_landmark_template()?;
        let mut configs = self.landmark_configs(specimen_ids)?;
        if let Some(template_id) = template_id {
            let allowed = self.template_keys(template_id)?;
            for config in &mut configs {
                config.retain(|point| allowed.contains(&point.key));
            }
        }
        let mut result = generalized_procrustes(specimen_ids, &configs, tolerance, max_iterations)?;
        let id = self.store_analysis("gpa", "Generalized Procrustes analysis", &json!({
            "tolerance": tolerance,
            "maxIterations": max_iterations,
            "templateId": template_id
        }), &result, specimen_ids, GPA_ALGORITHM)?;
        result["id"] = json!(id);
        Ok(result)
    }

    pub fn analyze_pca(&self, gpa_id: &str) -> AppResult<Value> {
        let gpa = self.analysis(gpa_id)?;
        if gpa["kind"].as_str() != Some("gpa") {
            return Err("PCA has to start from a stored Procrustes analysis.".into());
        }
        let mut result = principal_components(&gpa["result"])?;
        let ids: Vec<String> = gpa["specimenIds"].as_array().unwrap_or(&Vec::new()).iter().filter_map(|value| value.as_str().map(str::to_string)).collect();
        result["gpaAnalysisId"] = json!(gpa_id);
        let id = self.store_analysis("pca", "Principal component analysis", &json!({"gpaAnalysisId": gpa_id}), &result, &ids, PCA_ALGORITHM)?;
        result["id"] = json!(id);
        Ok(result)
    }

    pub fn set_landmark_class(&self, specimen_id: &str, name: &str, side: &str, class: &str) -> AppResult<()> {
        let class = whitelist(class, &["fixed", "curve_semilandmark", "surface_semilandmark"], "Landmark class")?;
        let side = whitelist(side, &["midline", "left", "right"], "Landmark side")?;
        let changed = self
            .conn
            .execute(
                "UPDATE anatomical_landmarks SET landmark_class = ?1, updated_at = ?2
                 WHERE specimen_id = ?3 AND name = ?4 AND side = ?5",
                params![class, now(), specimen_id, name, side],
            )
            .map_err(|err| err.to_string())?;
        if changed == 0 {
            return Err("Place the landmark before changing its class. A class was not created without coordinates.".into());
        }
        Ok(())
    }

    pub fn slide_landmark(
        &self,
        specimen_id: &str,
        name: &str,
        side: &str,
        curve: &[[f64; 3]],
        target: [f64; 3],
        commit: bool,
    ) -> AppResult<Value> {
        let side = whitelist(side, &["midline", "left", "right"], "Landmark side")?;
        let (class, current): (String, [f64; 3]) = self
            .conn
            .query_row(
                "SELECT landmark_class, x, y, z FROM anatomical_landmarks
                 WHERE specimen_id = ?1 AND name = ?2 AND side = ?3 AND x IS NOT NULL",
                params![specimen_id, name, side],
                |row| Ok((row.get(0)?, [row.get(1)?, row.get(2)?, row.get(3)?])),
            )
            .map_err(|_| "That landmark is not placed on this specimen.".to_string())?;
        if class == "fixed" {
            return Err("Fixed anatomical landmarks are not slid. Mark it as a curve semilandmark first.".into());
        }
        let moved = slide_along_curve(current, target, curve)?;
        if commit {
            self.conn
                .execute(
                    "UPDATE anatomical_landmarks
                     SET x = ?1, y = ?2, z = ?3, placement_method = 'curve_slide',
                         reference_note = ?4, updated_at = ?5
                     WHERE specimen_id = ?6 AND name = ?7 AND side = ?8",
                    params![
                        moved[0],
                        moved[1],
                        moved[2],
                        format!("Previous coordinate was {:.4}, {:.4}, {:.4}. Algorithm {SLIDE_ALGORITHM}.", current[0], current[1], current[2]),
                        now(),
                        specimen_id,
                        name,
                        side
                    ],
                )
                .map_err(|err| err.to_string())?;
        }
        Ok(json!({
            "specimenId": specimen_id,
            "name": name,
            "side": side,
            "previous": current,
            "proposed": moved,
            "committed": commit,
            "algorithm": SLIDE_ALGORITHM,
            "note": "Only this semilandmark moved, and only along the supplied curve. Other landmarks were not changed."
        }))
    }

    pub fn store_surface(&self, specimen_ids: &[String], result: &Value) -> AppResult<String> {
        self.store_analysis(
            "surface",
            "Surface nearest-point comparison",
            &json!({"cell": result["cell"], "count": result["count"]}),
            result,
            specimen_ids,
            SURFACE_ALGORITHM,
        )
    }

    pub fn list_analyses(&self) -> AppResult<Vec<Value>> {
        let mut statement = self
            .conn
            .prepare(
                "SELECT id, kind, name, algorithm, sample_size, warning, created_at
                 FROM morphometric_analyses ORDER BY created_at DESC LIMIT 40",
            )
            .map_err(|err| err.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "kind": row.get::<_, String>(1)?,
                    "name": row.get::<_, String>(2)?,
                    "algorithm": row.get::<_, String>(3)?,
                    "sampleSize": row.get::<_, i64>(4)?,
                    "warning": row.get::<_, Option<String>>(5)?,
                    "createdAt": row.get::<_, String>(6)?
                }))
            })
            .map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn analysis(&self, id: &str) -> AppResult<Value> {
        let (kind, result, specimens, algorithm, warning): (String, String, String, String, Option<String>) = self
            .conn
            .query_row(
                "SELECT kind, result_json, specimen_ids_json, algorithm, warning FROM morphometric_analyses WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .map_err(|_| "That analysis is not stored.".to_string())?;
        Ok(json!({
            "id": id,
            "kind": kind,
            "algorithm": algorithm,
            "warning": warning,
            "specimenIds": serde_json::from_str::<Value>(&specimens).unwrap_or(json!([])),
            "result": serde_json::from_str::<Value>(&result).unwrap_or(json!({}))
        }))
    }

    pub fn latest_analysis(&self, kind: &str) -> AppResult<Option<Value>> {
        let id: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM morphometric_analyses WHERE kind = ?1 ORDER BY created_at DESC LIMIT 1",
                params![kind],
                |row| row.get(0),
            )
            .ok();
        match id {
            Some(id) => Ok(Some(self.analysis(&id)?)),
            None => Ok(None),
        }
    }

    fn template_keys(&self, template_id: &str) -> AppResult<std::collections::HashSet<String>> {
        let mut statement = self
            .conn
            .prepare("SELECT landmark_key FROM template_landmarks WHERE template_id = ?1")
            .map_err(|err| err.to_string())?;
        let rows = statement
            .query_map(params![template_id], |row| row.get::<_, String>(0))
            .map_err(|err| err.to_string())?;
        let mut keys = std::collections::HashSet::new();
        for row in rows {
            keys.insert(row.map_err(|err| err.to_string())?);
        }
        if keys.is_empty() {
            return Err("That landmark template has no landmarks.".into());
        }
        Ok(keys)
    }

    fn landmark_configs(&self, specimen_ids: &[String]) -> AppResult<Vec<Vec<Placed>>> {
        let mut configs = Vec::new();
        for id in specimen_ids {
            self.specimen_exists(id)?;
            let mut statement = self
                .conn
                .prepare(
                    "SELECT name, side, x, y, z FROM anatomical_landmarks
                     WHERE specimen_id = ?1 AND x IS NOT NULL AND y IS NOT NULL AND z IS NOT NULL
                     ORDER BY name, side",
                )
                .map_err(|err| err.to_string())?;
            let rows = statement
                .query_map(params![id], |row| {
                    Ok(Placed {
                        key: format!("{}|{}", row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                        point: [row.get(2)?, row.get(3)?, row.get(4)?],
                    })
                })
                .map_err(|err| err.to_string())?;
            let mut placed = Vec::new();
            for row in rows {
                placed.push(row.map_err(|err| err.to_string())?);
            }
            configs.push(placed);
        }
        Ok(configs)
    }

    fn store_analysis(
        &self,
        kind: &str,
        name: &str,
        parameters: &Value,
        result: &Value,
        specimen_ids: &[String],
        algorithm: &str,
    ) -> AppResult<String> {
        let id = new_id("analysis");
        let warning = result["warning"].as_str().map(str::to_string);
        self.conn
            .execute(
                "INSERT INTO morphometric_analyses(
                    id, kind, name, parameters_json, result_json, specimen_ids_json,
                    algorithm, sample_size, warning, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    id,
                    kind,
                    name,
                    parameters.to_string(),
                    result.to_string(),
                    serde_json::to_string(specimen_ids).unwrap_or_else(|_| "[]".into()),
                    algorithm,
                    specimen_ids.len() as i64,
                    warning,
                    now()
                ],
            )
            .map_err(|err| err.to_string())?;
        Ok(id)
    }
}

fn normalize(points: &[[f64; 3]], size: f64) -> AppResult<Vec<[f64; 3]>> {
    let center = mean_points(points)?;
    Ok(points
        .iter()
        .map(|point| {
            [
                (point[0] - center[0]) / size,
                (point[1] - center[1]) / size,
                (point[2] - center[2]) / size,
            ]
        })
        .collect())
}

fn recenter(points: &[[f64; 3]]) -> AppResult<Vec<[f64; 3]>> {
    let center = mean_points(points)?;
    Ok(points
        .iter()
        .map(|point| [point[0] - center[0], point[1] - center[1], point[2] - center[2]])
        .collect())
}

fn average(shapes: &[Vec<[f64; 3]>]) -> AppResult<Vec<[f64; 3]>> {
    let count = shapes.len() as f64;
    let width = shapes.first().map(|shape| shape.len()).unwrap_or(0);
    let mut mean = vec![[0.0, 0.0, 0.0]; width];
    for shape in shapes {
        for (index, point) in shape.iter().enumerate() {
            mean[index][0] += point[0] / count;
            mean[index][1] += point[1] / count;
            mean[index][2] += point[2] / count;
        }
    }
    recenter(&mean)
}

fn mean_points(points: &[[f64; 3]]) -> AppResult<[f64; 3]> {
    if points.is_empty() {
        return Err("There are no landmarks to average.".into());
    }
    let mut sum = [0.0, 0.0, 0.0];
    for point in points {
        sum[0] += point[0];
        sum[1] += point[1];
        sum[2] += point[2];
    }
    let count = points.len() as f64;
    Ok([sum[0] / count, sum[1] / count, sum[2] / count])
}

fn procrustes_distance(left: &[[f64; 3]], right: &[[f64; 3]]) -> f64 {
    left.iter()
        .zip(right.iter())
        .map(|(a, b)| {
            let dx = a[0] - b[0];
            let dy = a[1] - b[1];
            let dz = a[2] - b[2];
            dx * dx + dy * dy + dz * dz
        })
        .sum::<f64>()
        .sqrt()
}

fn points_json(keys: &[String], points: &[[f64; 3]]) -> Vec<Value> {
    keys.iter()
        .zip(points.iter())
        .map(|(key, point)| json!({"key": key, "position": point}))
        .collect()
}

fn mean_json(keys: &[String], mean: &[f64]) -> Vec<Value> {
    keys.iter()
        .enumerate()
        .map(|(index, key)| {
            let offset = index * 3;
            json!({"key": key, "position": [mean[offset], mean[offset + 1], mean[offset + 2]]})
        })
        .collect()
}

fn sample_warning(count: usize) -> Option<String> {
    if count < 5 {
        Some(format!(
            "The sample has {count} configurations. No significance test or confidence interval was computed."
        ))
    } else {
        None
    }
}

fn nearest_segment_param(point: [f64; 3], curve: &[[f64; 3]]) -> (usize, f64) {
    let mut best_seg = 0;
    let mut best_t = 0.0;
    let mut best_distance = f64::MAX;
    for (idx, segment) in curve.windows(2).enumerate() {
        let t = project_parameter(point, segment[0], segment[1]);
        let candidate = point_on_segment(segment[0], segment[1], t);
        let dx = candidate[0] - point[0];
        let dy = candidate[1] - point[1];
        let dz = candidate[2] - point[2];
        let distance = dx * dx + dy * dy + dz * dz;
        if distance < best_distance {
            best_distance = distance;
            best_seg = idx;
            best_t = t;
        }
    }
    (best_seg, best_t)
}

fn project_parameter(point: [f64; 3], start: [f64; 3], end: [f64; 3]) -> f64 {
    let length_sq = segment_length(start, end).powi(2);
    if length_sq < 1e-12 {
        return 0.0;
    }
    let raw = ((point[0] - start[0]) * (end[0] - start[0])
        + (point[1] - start[1]) * (end[1] - start[1])
        + (point[2] - start[2]) * (end[2] - start[2]))
        / length_sq;
    raw.clamp(0.0, 1.0)
}

fn point_on_segment(start: [f64; 3], end: [f64; 3], parameter: f64) -> [f64; 3] {
    let parameter = parameter.clamp(0.0, 1.0);
    [
        start[0] + (end[0] - start[0]) * parameter,
        start[1] + (end[1] - start[1]) * parameter,
        start[2] + (end[2] - start[2]) * parameter,
    ]
}

fn segment_length(start: [f64; 3], end: [f64; 3]) -> f64 {
    let dx = end[0] - start[0];
    let dy = end[1] - start[1];
    let dz = end[2] - start[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn cell_of(point: [f64; 3], cell: f64) -> (i32, i32, i32) {
    let clamp = |v: f64| (v / cell).floor().clamp(-1_000_000.0, 1_000_000.0) as i32;
    (clamp(point[0]), clamp(point[1]), clamp(point[2]))
}

fn nearest_grid(
    point: [f64; 3],
    target: &[[f64; 3]],
    grid: &HashMap<(i32, i32, i32), Vec<usize>>,
    cell: f64,
) -> (usize, f64) {
    let origin = cell_of(point, cell);
    let mut best_index = 0;
    let mut best = f64::MAX;
    for radius in 1..=6 {
        let mut found = false;
        for x in (origin.0 - radius)..=(origin.0 + radius) {
            for y in (origin.1 - radius)..=(origin.1 + radius) {
                for z in (origin.2 - radius)..=(origin.2 + radius) {
                    if (x - origin.0).abs().max((y - origin.1).abs()).max((z - origin.2).abs()) != radius && radius > 1 {
                        continue;
                    }
                    if let Some(bucket) = grid.get(&(x, y, z)) {
                        for index in bucket {
                            let candidate = target[*index];
                            let dx = point[0] - candidate[0];
                            let dy = point[1] - candidate[1];
                            let dz = point[2] - candidate[2];
                            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
                            if distance < best {
                                best = distance;
                                best_index = *index;
                                found = true;
                            }
                        }
                    }
                }
            }
        }
        if found && best <= radius as f64 * cell {
            return (best_index, best);
        }
    }
    for (index, candidate) in target.iter().enumerate() {
        let dx = point[0] - candidate[0];
        let dy = point[1] - candidate[1];
        let dz = point[2] - candidate[2];
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        if distance < best {
            best = distance;
            best_index = index;
        }
    }
    (best_index, best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> Vec<[f64; 3]> {
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
    }

    fn placed(points: &[[f64; 3]]) -> Vec<Placed> {
        points
            .iter()
            .enumerate()
            .map(|(index, point)| Placed { key: format!("p{index}|midline"), point: *point })
            .collect()
    }

    #[test]
    fn centroid_size_of_right_triangle() {
        let size = centroid_size(&triangle()).unwrap();
        assert!((size - (4.0_f64 / 3.0).sqrt()).abs() < 1e-9, "{size}");
    }

    #[test]
    fn gpa_removes_rotation_and_reports_size() {
        let rotated = vec![[10.0, 5.0, 0.0], [10.0, 6.0, 0.0], [9.0, 5.0, 0.0]];
        let ids = vec!["a".into(), "b".into()];
        let result = generalized_procrustes(&ids, &[placed(&triangle()), placed(&rotated)], 1e-10, 30).unwrap();
        let distance = result["pairwise"][0]["procrustesDistance"].as_f64().unwrap();
        assert!(distance < 1e-6, "{distance}");
        assert!(result["converged"].as_bool().unwrap());
        assert!(result["centroidSizes"][0]["centroidSize"].as_f64().unwrap() > 0.0);
        assert!(result["warning"].as_str().unwrap().contains("No significance"));
    }

    #[test]
    fn missing_landmark_is_not_imputed() {
        let mut partial = placed(&triangle());
        partial.pop();
        let ids = vec!["a".into(), "b".into()];
        let error = generalized_procrustes(&ids, &[placed(&triangle()), partial], 1e-8, 10).unwrap_err();
        assert!(error.contains("not estimated"));
    }

    #[test]
    fn scaled_copy_has_negligible_shape_distance() {
        let scaled: Vec<[f64; 3]> = triangle().iter().map(|point| [point[0] * 3.0, point[1] * 3.0, point[2] * 3.0]).collect();
        let ids = vec!["a".into(), "b".into()];
        let result = generalized_procrustes(&ids, &[placed(&triangle()), placed(&scaled)], 1e-10, 20).unwrap();
        let distance = result["pairwise"][0]["procrustesDistance"].as_f64().unwrap();
        assert!(distance < 1e-6, "{distance}");
        let left = result["centroidSizes"][0]["centroidSize"].as_f64().unwrap();
        let right = result["centroidSizes"][1]["centroidSize"].as_f64().unwrap();
        assert!((right / left - 3.0).abs() < 1e-6);
    }

    #[test]
    fn pca_of_one_axis_of_shape_change() {
        let shapes = [
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.6, 0.2]],
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.2]],
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.4, 0.2]],
        ];
        let ids: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        let configs: Vec<_> = shapes.iter().map(|shape| placed(shape)).collect();
        let gpa = generalized_procrustes(&ids, &configs, 1e-10, 40).unwrap();
        let pca = principal_components(&gpa).unwrap();
        let explained = pca["components"][0]["explained"].as_f64().unwrap();
        assert!(explained > 0.9, "{explained}");
        let deformed = deform(&pca, 1, 1.0).unwrap();
        assert!(deformed["label"].as_str().unwrap().contains("not a fossil"));
        assert_eq!(deformed["points"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn curve_slide_moves_toward_target_and_stays_on_curve() {
        let curve = vec![[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
        let moved = slide_along_curve([1.0, 0.2, 0.0], [4.0, 2.0, 0.0], &curve).unwrap();
        assert!((moved[0] - 4.0).abs() < 0.05, "{moved:?}");
        assert!(moved[1].abs() < 1e-6);
        assert!(moved[2].abs() < 1e-6);
    }

    #[test]
    fn signed_surface_distance_matches_a_known_offset() {
        let target = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]];
        let source: Vec<[f64; 3]> = target.iter().map(|point| [point[0], point[1], point[2] + 2.0]).collect();
        let normals = vec![[0.0, 0.0, 1.0]; 4];
        let result = surface_distances(&source, &target, Some(&normals), 1.0).unwrap();
        assert!((result["meanUnsigned"].as_f64().unwrap() - 2.0).abs() < 1e-6);
        assert!((result["meanSigned"].as_f64().unwrap() - 2.0).abs() < 1e-6);
    }

    #[test]
    fn gpa_handles_180_degree_rotated_pair_without_cancellation() {
        let a = vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.5]];
        let b: Vec<[f64; 3]> = a.iter().map(|p| [-p[0], -p[1], p[2]]).collect();
        let ids = vec!["a".into(), "b".into()];
        let result = generalized_procrustes(&ids, &[placed(&a), placed(&b)], 1e-10, 30).unwrap();
        let dist = result["pairwise"][0]["procrustesDistance"].as_f64().unwrap();
        assert!(dist < 1e-6, "expected zero shape distance after 180-deg rotation, got {dist}");
    }

    #[test]
    fn gpa_rejects_duplicate_specimen_ids() {
        let ids = vec!["a".into(), "a".into()];
        assert!(generalized_procrustes(&ids, &[placed(&triangle()), placed(&triangle())], 1e-8, 20).is_err());
    }

    #[test]
    fn curve_slide_crosses_polyline_segment_joints() {
        let curve = vec![[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
        let moved = slide_along_curve([1.0, 0.2, 0.0], [8.0, 1.5, 0.0], &curve).unwrap();
        assert!((moved[0] - 8.0).abs() < 0.05, "stuck at joint: {moved:?}");
        assert!(moved[1].abs() < 1e-6);
        assert!(moved[2].abs() < 1e-6);

        let moved_back = slide_along_curve([9.0, 0.0, 0.0], [2.0, 0.5, 0.0], &curve).unwrap();
        assert!((moved_back[0] - 2.0).abs() < 0.05, "stuck reversing joint: {moved_back:?}");
    }

    #[test]
    fn surface_distances_rejects_non_finite_coordinates() {
        let target = vec![[0.0, 0.0, 0.0]];
        let bad_source = vec![[f64::NAN, 0.0, 0.0]];
        assert!(surface_distances(&bad_source, &target, None, 1.0).is_err());
    }
}
