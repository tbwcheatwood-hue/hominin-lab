use std::collections::HashMap;

use nalgebra::{Matrix3, Matrix4, Vector3};

use crate::util::{finite, AppResult};

type KabschFit = ([f64; 16], f64, [f64; 3], Option<String>);

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alignment {
    pub matrix: [f64; 16],
    pub scale: f64,
    pub translation: [f64; 3],
    pub rms: f64,
    pub point_count: usize,
    pub status: String,
    pub warning: Option<String>,
}

pub fn measure_distance(a: [f64; 3], b: [f64; 3]) -> AppResult<f64> {
    let a = finite_point(a, "Point A")?;
    let b = finite_point(b, "Point B")?;
    Ok((Vector3::from(a) - Vector3::from(b)).norm())
}

pub fn measure_angle(a: [f64; 3], vertex: [f64; 3], c: [f64; 3]) -> AppResult<f64> {
    let a = Vector3::from(finite_point(a, "Point A")?);
    let vertex = Vector3::from(finite_point(vertex, "Vertex")?);
    let c = Vector3::from(finite_point(c, "Point C")?);
    let left = a - vertex;
    let right = c - vertex;
    let denom = left.norm() * right.norm();
    if denom < 1e-9 {
        return Err("The angle is undefined because two points coincide.".into());
    }
    let cosine = (left.dot(&right) / denom).clamp(-1.0, 1.0);
    Ok(cosine.acos().to_degrees())
}

pub fn align(method: &str, source: &[[f64; 3]], target: &[[f64; 3]], uniform_scale: bool) -> AppResult<Alignment> {
    match method {
        "centroid" => align_centroid(source, target),
        "kabsch" => align_kabsch(source, target, uniform_scale),
        "icp" => align_icp(source, target),
        _ => Err("Alignment method must be centroid, kabsch, or icp.".into()),
    }
}

fn align_centroid(source: &[[f64; 3]], target: &[[f64; 3]]) -> AppResult<Alignment> {
    if source.is_empty() {
        return Err("Centroid alignment needs at least one source point.".into());
    }
    let source_c = centroid(source)?;
    let target_c = if target.is_empty() {
        Vector3::zeros()
    } else {
        centroid(target)?
    };
    let translation = target_c - source_c;
    let matrix = rigid_matrix(Matrix3::identity(), 1.0, translation);
    let moved = apply_all(source, &matrix);
    let rms = if target.is_empty() {
        0.0
    } else {
        (centroid(&moved)? - target_c).norm()
    };
    Ok(Alignment {
        matrix,
        scale: 1.0,
        translation: translation.into(),
        rms,
        point_count: source.len(),
        status: "centroid".into(),
        warning: Some(
            "Only the centroids were matched. Orientation and size were not changed.".into(),
        ),
    })
}

fn align_kabsch(source: &[[f64; 3]], target: &[[f64; 3]], uniform_scale: bool) -> AppResult<Alignment> {
    if source.len() != target.len() {
        return Err("Landmark alignment needs the same landmarks, in the same order, on both specimens.".into());
    }
    if source.len() < 3 {
        return Err("Landmark alignment needs at least three corresponding landmarks.".into());
    }
    let (matrix, scale, translation, warning) = kabsch(source, target, uniform_scale)?;
    let rms = rms_error(source, target, &matrix);
    Ok(Alignment {
        matrix,
        scale,
        translation,
        rms,
        point_count: source.len(),
        status: if uniform_scale { "kabsch_scaled" } else { "kabsch" }.into(),
        warning,
    })
}

fn align_icp(source: &[[f64; 3]], target: &[[f64; 3]]) -> AppResult<Alignment> {
    if source.len() < 3 || target.len() < 3 {
        return Err("ICP needs at least three points on each specimen.".into());
    }
    if source.len() > 5000 || target.len() > 5000 {
        return Err("ICP accepts at most 5000 sampled points per specimen.".into());
    }
    for point in source {
        finite_point(*point, "Source ICP point")?;
    }
    for point in target {
        finite_point(*point, "Target ICP point")?;
    }
    let grid = SpatialGrid::build(target);
    let mut current = source.to_vec();
    let mut total = Matrix4::<f64>::identity();
    for _ in 0..30 {
        let mut src = Vec::with_capacity(current.len());
        let mut dst = Vec::with_capacity(current.len());
        for point in &current {
            src.push(*point);
            dst.push(grid.nearest(point));
        }
        let (matrix, _, _, _) = kabsch(&src, &dst, false)?;
        let step = matrix4_from_column_major(&matrix);
        current = apply_all(&current, &matrix);
        total = step * total;
        let delta = (step - Matrix4::<f64>::identity()).norm();
        if delta < 1e-6 {
            break;
        }
    }
    let matrix = column_major_from_matrix4(&total);
    let moved = apply_all(source, &matrix);
    let mut sum = 0.0;
    for point in &moved {
        let nearest = grid.nearest(point);
        sum += (Vector3::from(*point) - Vector3::from(nearest)).norm_squared();
    }
    let rms = (sum / moved.len() as f64).sqrt();
    Ok(Alignment {
        matrix,
        scale: 1.0,
        translation: [matrix[12], matrix[13], matrix[14]],
        rms,
        point_count: source.len(),
        status: "icp_nearest_point".into(),
        warning: Some(
            "Point-to-point ICP on a sample. The RMS is a nearest-point residual, not homology, and it is not a measure of evolutionary relatedness. The original mesh file was not modified."
                .into(),
        ),
    })
}

fn kabsch(
    source: &[[f64; 3]],
    target: &[[f64; 3]],
    uniform_scale: bool,
) -> AppResult<KabschFit> {
    let source_c = centroid(source)?;
    let target_c = centroid(target)?;
    let mut covariance = Matrix3::zeros();
    let mut sigma = 0.0;
    for (source_point, target_point) in source.iter().zip(target.iter()) {
        let x = Vector3::from(*source_point) - source_c;
        let y = Vector3::from(*target_point) - target_c;
        covariance += y * x.transpose();
        sigma += x.norm_squared();
    }
    let svd = covariance.svd(true, true);
    let u = svd.u.ok_or("Could not decompose the landmark covariance.")?;
    let v_t = svd.v_t.ok_or("Could not decompose the landmark covariance.")?;
    let mut correction = Matrix3::identity();
    let mut warning = None;
    if u.determinant() * v_t.determinant() < 0.0 {
        correction[(2, 2)] = -1.0;
    }
    let rotation = u * correction * v_t;
    if rotation.determinant() < 0.0 {
        return Err("Landmark alignment produced a reflection and was rejected.".into());
    }
    let singular = svd.singular_values;
    let trace = singular[0] + singular[1] + correction[(2, 2)] * singular[2];
    if singular[0] > 0.0 && singular[2] / singular[0] < 1e-4 {
        warning = Some(
            "The landmarks are nearly collinear, so rotation around that axis is weakly determined."
                .into(),
        );
    }
    let scale = if uniform_scale {
        if sigma < 1e-12 {
            return Err("Uniform scale is undefined because the source landmarks coincide.".into());
        }
        trace / sigma
    } else {
        1.0
    };
    if !scale.is_finite() || scale <= 0.0 {
        return Err("The scale estimated from the landmarks was not usable.".into());
    }
    let translation = target_c - scale * rotation * source_c;
    Ok((
        rigid_matrix(rotation, scale, translation),
        scale,
        translation.into(),
        warning,
    ))
}

fn rigid_matrix(rotation: Matrix3<f64>, scale: f64, translation: Vector3<f64>) -> [f64; 16] {
    let mut matrix = Matrix4::identity();
    let scaled = rotation * scale;
    for row in 0..3 {
        for column in 0..3 {
            matrix[(row, column)] = scaled[(row, column)];
        }
    }
    matrix[(0, 3)] = translation.x;
    matrix[(1, 3)] = translation.y;
    matrix[(2, 3)] = translation.z;
    column_major_from_matrix4(&matrix)
}

fn column_major_from_matrix4(matrix: &Matrix4<f64>) -> [f64; 16] {
    let mut out = [0.0; 16];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = matrix[(row, column)];
        }
    }
    out
}

fn matrix4_from_column_major(matrix: &[f64; 16]) -> Matrix4<f64> {
    let mut out = Matrix4::identity();
    for column in 0..4 {
        for row in 0..4 {
            out[(row, column)] = matrix[column * 4 + row];
        }
    }
    out
}

fn apply_all(points: &[[f64; 3]], matrix: &[f64; 16]) -> Vec<[f64; 3]> {
    points.iter().copied().map(|point| apply_point(matrix, point)).collect()
}

pub(crate) fn apply_point(matrix: &[f64; 16], point: [f64; 3]) -> [f64; 3] {
    [
        matrix[0] * point[0] + matrix[4] * point[1] + matrix[8] * point[2] + matrix[12],
        matrix[1] * point[0] + matrix[5] * point[1] + matrix[9] * point[2] + matrix[13],
        matrix[2] * point[0] + matrix[6] * point[1] + matrix[10] * point[2] + matrix[14],
    ]
}

fn rms_error(source: &[[f64; 3]], target: &[[f64; 3]], matrix: &[f64; 16]) -> f64 {
    let mut sum = 0.0;
    for (source_point, target_point) in source.iter().zip(target.iter()) {
        let moved = apply_point(matrix, *source_point);
        sum += (Vector3::from(moved) - Vector3::from(*target_point)).norm_squared();
    }
    (sum / source.len() as f64).sqrt()
}

fn centroid(points: &[[f64; 3]]) -> AppResult<Vector3<f64>> {
    let mut sum = Vector3::zeros();
    for point in points {
        sum += Vector3::from(finite_point(*point, "Alignment point")?);
    }
    Ok(sum / points.len() as f64)
}

struct SpatialGrid<'a> {
    points: &'a [[f64; 3]],
    cell: f64,
    buckets: HashMap<(i32, i32, i32), Vec<usize>>,
}

impl<'a> SpatialGrid<'a> {
    fn build(points: &'a [[f64; 3]]) -> Self {
        let mut min_pt = [f64::MAX; 3];
        let mut max_pt = [f64::MIN; 3];
        for p in points {
            for axis in 0..3 {
                min_pt[axis] = min_pt[axis].min(p[axis]);
                max_pt[axis] = max_pt[axis].max(p[axis]);
            }
        }
        let span = (0..3)
            .map(|axis| (max_pt[axis] - min_pt[axis]).abs())
            .fold(0.0_f64, f64::max);
        let divisions = (points.len() as f64).cbrt().max(1.0);
        let cell = if span > 1e-6 {
            (span / divisions).clamp(1e-3, 1_000.0)
        } else {
            1.0
        };
        let mut buckets: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
        for (index, p) in points.iter().enumerate() {
            buckets.entry(Self::key(*p, cell)).or_default().push(index);
        }
        Self { points, cell, buckets }
    }

    fn key(point: [f64; 3], cell: f64) -> (i32, i32, i32) {
        let clamp = |v: f64| (v / cell).floor().clamp(-1_000_000.0, 1_000_000.0) as i32;
        (clamp(point[0]), clamp(point[1]), clamp(point[2]))
    }

    fn nearest(&self, point: &[f64; 3]) -> [f64; 3] {
        let origin = Self::key(*point, self.cell);
        let mut best = self.points[0];
        let mut best_sq = f64::MAX;
        let mut found = false;
        for radius in 1..=4 {
            for x in (origin.0 - radius)..=(origin.0 + radius) {
                for y in (origin.1 - radius)..=(origin.1 + radius) {
                    for z in (origin.2 - radius)..=(origin.2 + radius) {
                        if radius > 1
                            && (x - origin.0).abs().max((y - origin.1).abs()).max((z - origin.2).abs()) != radius
                        {
                            continue;
                        }
                        if let Some(bucket) = self.buckets.get(&(x, y, z)) {
                            for &idx in bucket {
                                let candidate = self.points[idx];
                                let dx = point[0] - candidate[0];
                                let dy = point[1] - candidate[1];
                                let dz = point[2] - candidate[2];
                                let d2 = dx * dx + dy * dy + dz * dz;
                                if d2 < best_sq {
                                    best_sq = d2;
                                    best = candidate;
                                    found = true;
                                }
                            }
                        }
                    }
                }
            }
            let bound = radius as f64 * self.cell;
            if found && best_sq <= bound * bound {
                return best;
            }
        }
        for candidate in self.points {
            let dx = point[0] - candidate[0];
            let dy = point[1] - candidate[1];
            let dz = point[2] - candidate[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 < best_sq {
                best_sq = d2;
                best = *candidate;
            }
        }
        best
    }
}

fn finite_point(point: [f64; 3], label: &str) -> AppResult<[f64; 3]> {
    for (value, axis) in point.iter().zip(["x", "y", "z"]) {
        finite(*value, &format!("{label} {axis}"))?;
    }
    Ok(point)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_and_angle() {
        let distance = measure_distance([0.0, 0.0, 0.0], [3.0, 4.0, 0.0]).unwrap();
        assert!((distance - 5.0).abs() < 1e-9);
        let angle = measure_angle([1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]).unwrap();
        assert!((angle - 90.0).abs() < 1e-6);
    }

    #[test]
    fn kabsch_recovers_rotation_and_translation() {
        let source = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let target = [[10.0, 2.0, -3.0], [10.0, 3.0, -3.0], [9.0, 2.0, -3.0], [10.0, 2.0, -2.0]];
        let aligned = align("kabsch", &source, &target, false).unwrap();
        assert!(aligned.rms < 1e-6, "rms {}", aligned.rms);
        let moved = apply_point(&aligned.matrix, source[1]);
        assert!((moved[0] - target[1][0]).abs() < 1e-6);
        assert!((moved[1] - target[1][1]).abs() < 1e-6);
    }

    #[test]
    fn kabsch_scale_is_optional() {
        let source = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let target = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let fixed = align("kabsch", &source, &target, false).unwrap();
        assert!((fixed.scale - 1.0).abs() < 1e-9);
        let scaled = align("kabsch", &source, &target, true).unwrap();
        assert!((scaled.scale - 2.0).abs() < 1e-6);
        assert!(scaled.rms < 1e-6);
    }

    #[test]
    fn centroid_does_not_rotate() {
        let source = [[1.0, 0.0, 0.0], [3.0, 0.0, 0.0]];
        let target = [[0.0, 5.0, 0.0], [0.0, 7.0, 0.0]];
        let aligned = align("centroid", &source, &target, false).unwrap();
        assert!((aligned.matrix[0] - 1.0).abs() < 1e-9);
        let moved = apply_point(&aligned.matrix, source[0]);
        assert!((moved[0] - (-1.0)).abs() < 1e-6);
        assert!((moved[1] - 6.0).abs() < 1e-6);
        assert!(moved[2].abs() < 1e-6);
    }

    #[test]
    fn icp_finds_a_translation() {
        let source = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let target: Vec<[f64; 3]> = source.iter().map(|p| [p[0] + 0.2, p[1] - 0.1, p[2] + 0.05]).collect();
        let aligned = align("icp", &source, &target, false).unwrap();
        assert!(aligned.rms < 0.05, "rms {}", aligned.rms);
    }

    #[test]
    fn icp_rejects_non_finite_points() {
        let source = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let target = [[0.0, 0.0, 0.0], [f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert!(align("icp", &source, &target, false).is_err());
    }
}
