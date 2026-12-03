use chrono::Utc;
use sha2::{Digest, Sha256};

pub type AppResult<T> = Result<T, String>;

pub fn now() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn file_stamp() -> String {
    let short = &uuid::Uuid::new_v4().simple().to_string()[..8];
    format!("{}-{short}", Utc::now().format("%Y-%m-%dT%H-%M-%S"))
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4().simple())
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn clean(input: &str, max: usize) -> String {
    input
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .take(max)
        .collect()
}

pub fn finite(value: f64, label: &str) -> AppResult<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{label} must be a finite number"))
    }
}

pub fn optional_finite(value: Option<f64>, label: &str) -> AppResult<Option<f64>> {
    match value {
        Some(v) => Ok(Some(finite(v, label)?)),
        None => Ok(None),
    }
}

pub fn age_bounds(min_ma: Option<f64>, max_ma: Option<f64>) -> AppResult<(Option<f64>, Option<f64>)> {
    let min_ma = optional_finite(min_ma, "Younger age bound")?;
    let max_ma = optional_finite(max_ma, "Older age bound")?;
    for value in [min_ma, max_ma].into_iter().flatten() {
        if value < 0.0 {
            return Err("Age bounds (Ma) cannot be negative.".into());
        }
        if value > 4600.0 {
            return Err("Age bounds are outside the age of the Earth.".into());
        }
    }
    if let (Some(min_ma), Some(max_ma)) = (min_ma, max_ma) {
        if max_ma < min_ma {
            return Err(
                "The older bound (Ma) must be greater than or equal to the younger bound (Ma)."
                    .into(),
            );
        }
    }
    Ok((min_ma, max_ma))
}

pub fn capacity_bounds(
    min_cc: Option<f64>,
    max_cc: Option<f64>,
    specimen: Option<f64>,
) -> AppResult<(Option<f64>, Option<f64>, Option<f64>)> {
    let min_cc = optional_finite(min_cc, "Cranial capacity minimum")?;
    let max_cc = optional_finite(max_cc, "Cranial capacity maximum")?;
    let specimen = optional_finite(specimen, "Cranial capacity estimate")?;
    if let (Some(min_cc), Some(max_cc)) = (min_cc, max_cc) {
        if max_cc < min_cc {
            return Err("Cranial capacity maximum is lower than the minimum.".into());
        }
    }
    for value in [min_cc, max_cc, specimen].into_iter().flatten() {
        if !(0.0..=4000.0).contains(&value) {
            return Err(
                "Cranial capacity must be between 0 and 4000 cm³, or left blank.".into(),
            );
        }
    }
    Ok((min_cc, max_cc, specimen))
}

pub fn whitelist<'a>(value: &'a str, allowed: &[&str], label: &str) -> AppResult<&'a str> {
    if allowed.contains(&value) {
        Ok(value)
    } else {
        Err(format!("{label} must be one of: {}", allowed.join(", ")))
    }
}

pub fn json_object(text: &str, label: &str) -> AppResult<serde_json::Value> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|err| format!("{label} is not valid JSON: {err}"))?;
    if value.is_object() {
        Ok(value)
    } else {
        Err(format!("{label} must be a JSON object"))
    }
}
