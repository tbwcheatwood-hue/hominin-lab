use std::fs;
use std::path::Path;

use serde_json::json;

use crate::db::Db;
use crate::models::SpecimenDto;
use crate::paths::AppPaths;
use crate::security;
use crate::util::AppResult;

pub fn write_text(paths: &AppPaths, destination: &Path, text: &str) -> AppResult<String> {
    let full = security::assert_export_path(destination, paths)?;
    fs::write(&full, text).map_err(|err| format!("Could not write the export: {err}"))?;
    Ok(full.display().to_string())
}

pub fn write_bytes(paths: &AppPaths, destination: &Path, bytes: &[u8], modified: bool, confirmed: bool) -> AppResult<String> {
    if modified && !confirmed {
        return Err(
            "This export changes scale, alignment, or processing. Confirm that explicit warning before writing the file."
                .into(),
        );
    }
    let full = security::assert_export_path(destination, paths)?;
    fs::write(&full, bytes).map_err(|err| format!("Could not write the export: {err}"))?;
    Ok(full.display().to_string())
}

pub fn specimen_json(db: &Db, paths: &AppPaths, specimen_id: &str, destination: &Path) -> AppResult<String> {
    let specimen = db.specimen(paths, specimen_id)?;
    let text = serde_json::to_string_pretty(&json!({
        "record": specimen,
        "notice": "Null values were unknown or intentionally unstored. Schematic meshes are not fossil scans."
    }))
    .map_err(|err| err.to_string())?;
    write_text(paths, destination, &text)
}

pub fn measurements_csv(db: &Db, paths: &AppPaths, specimen_id: &str, destination: &Path) -> AppResult<String> {
    let specimen = db.specimen(paths, specimen_id)?;
    let mut lines = vec!["name,kind,value,unit,basis,notes,points".to_string()];
    for measurement in &specimen.measurements {
        lines.push(format!(
            "{},{},{},{},{},{},{}",
            cell(&measurement.name),
            cell(&measurement.kind),
            measurement.value.map(|value| value.to_string()).unwrap_or_default(),
            cell(&measurement.unit),
            cell(&measurement.basis),
            cell(measurement.notes.as_deref().unwrap_or("")),
            cell(&measurement.points.to_string())
        ));
    }
    write_text(paths, destination, &lines.join("\n"))
}

pub fn landmarks_csv(db: &Db, paths: &AppPaths, specimen_id: &str, destination: &Path) -> AppResult<String> {
    let specimen = db.specimen(paths, specimen_id)?;
    let mut lines = vec!["name,side,x_mm,y_mm,z_mm,placement_method,confidence,reference_note".to_string()];
    for landmark in &specimen.landmarks {
        lines.push(format!(
            "{},{},{},{},{},{},{},{}",
            cell(&landmark.name),
            cell(&landmark.side),
            landmark.x.map(|value| value.to_string()).unwrap_or_default(),
            landmark.y.map(|value| value.to_string()).unwrap_or_default(),
            landmark.z.map(|value| value.to_string()).unwrap_or_default(),
            cell(&landmark.placement_method),
            cell(landmark.confidence.as_deref().unwrap_or("")),
            cell(landmark.reference_note.as_deref().unwrap_or(""))
        ));
    }
    write_text(paths, destination, &lines.join("\n"))
}

pub fn references_csv(db: &Db, paths: &AppPaths, destination: &Path) -> AppResult<String> {
    let references = db.references(paths)?;
    let mut lines = vec!["title,authors,year,venue,doi,text_status,has_full_text,citation".to_string()];
    for reference in references {
        lines.push(format!(
            "{},{},{},{},{},{},{},{}",
            cell(&reference.title),
            cell(reference.authors.as_deref().unwrap_or("")),
            reference.year.map(|year| year.to_string()).unwrap_or_default(),
            cell(reference.venue.as_deref().unwrap_or("")),
            cell(reference.doi.as_deref().unwrap_or("")),
            cell(&reference.text_status),
            reference.has_full_text,
            cell(reference.citation.as_deref().unwrap_or(""))
        ));
    }
    write_text(paths, destination, &lines.join("\n"))
}

pub fn copy_mesh(db: &Db, paths: &AppPaths, mesh_id: &str, destination: &Path) -> AppResult<String> {
    let mesh = db.mesh_by_id(paths, mesh_id)?;
    let source = paths.resolve_relative(&mesh.relative_path)?;
    let bytes = fs::read(&source).map_err(|err| format!("Could not read the archived mesh: {err}"))?;
    write_bytes(paths, destination, &bytes, false, true)
}

pub fn report_pdf(db: &Db, paths: &AppPaths, specimen_id: &str, destination: &Path) -> AppResult<String> {
    let specimen = db.specimen(paths, specimen_id)?;
    let bytes = pdf_bytes(&report_lines(&specimen));
    write_bytes(paths, destination, &bytes, false, true)
}

fn report_lines(specimen: &SpecimenDto) -> Vec<String> {
    let mut lines = vec![
        "Hominin Lab specimen report".into(),
        "Values left blank were not stored. Published estimates were not measured by this application.".into(),
        String::new(),
        format!("Taxon: {}", specimen.taxon),
        format!("Specimen: {}", specimen.specimen_code.as_deref().unwrap_or("—")),
        format!("Type: {}", specimen.specimen_type),
        format!(
            "Age (Ma): {} to {} [{}]",
            fmt_opt(specimen.age_min_ma),
            fmt_opt(specimen.age_max_ma),
            specimen.age_basis
        ),
        format!("Age notes: {}", specimen.age_notes.as_deref().unwrap_or("None stored.")),
        format!(
            "Cranial capacity (cm3): estimate {} range {}-{} [{}]",
            fmt_opt(specimen.cranial_capacity_specimen),
            fmt_opt(specimen.cranial_capacity_min),
            fmt_opt(specimen.cranial_capacity_max),
            specimen.cranial_capacity_basis
        ),
        format!(
            "Capacity notes: {}",
            specimen.cranial_capacity_notes.as_deref().unwrap_or("None stored.")
        ),
        format!(
            "Mesh role: {}",
            specimen
                .meshes
                .iter()
                .find(|mesh| mesh.active)
                .map(|mesh| mesh.role.as_str())
                .unwrap_or("no mesh")
        ),
        String::new(),
        "Measurements".into(),
    ];
    if specimen.measurements.is_empty() {
        lines.push("No measurements have been saved.".into());
    }
    for measurement in &specimen.measurements {
        lines.push(format!(
            "- {} = {} {} ({}, {})",
            measurement.name,
            fmt_opt(measurement.value),
            measurement.unit,
            measurement.kind,
            measurement.basis
        ));
    }
    lines.push(String::new());
    lines.push("Landmarks".into());
    let placed_landmarks: Vec<_> = specimen.landmarks.iter().filter(|lm| lm.placed).collect();
    if placed_landmarks.is_empty() {
        lines.push("No landmarks have been placed.".into());
    } else {
        for landmark in placed_landmarks {
            lines.push(format!(
                "- {} ({}, {}): ({}, {}, {}) [{}]",
                landmark.name,
                landmark.side,
                landmark.landmark_class,
                fmt_opt(landmark.x),
                fmt_opt(landmark.y),
                fmt_opt(landmark.z),
                landmark.placement_method
            ));
        }
    }
    if !specimen.annotations.is_empty() {
        lines.push(String::new());
        lines.push("Notes".into());
        for note in &specimen.annotations {
            lines.push(format!(
                "- [{}] {}: {}",
                note.kind,
                note.title.as_deref().unwrap_or("Untitled"),
                note.body
            ));
        }
    }
    lines.push(String::new());
    lines.push("Certainty".into());
    lines.push(specimen.certainty_notes.clone().unwrap_or_else(|| "None stored.".into()));
    lines
}

fn fmt_opt(value: Option<f64>) -> String {
    value.map(|item| format!("{item}")).unwrap_or_else(|| "not stored".into())
}

fn cell(value: &str) -> String {
    let escaped = value.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

pub fn pdf_bytes(lines: &[String]) -> Vec<u8> {
    let mut pages: Vec<String> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for line in lines {
        let wrapped = wrap_ascii(line, 95);
        for part in wrapped {
            if current.len() == 46 {
                pages.push(current.join("\n"));
                current = Vec::new();
            }
            current.push(part);
        }
    }
    if current.is_empty() {
        current.push(String::new());
    }
    pages.push(current.join("\n"));
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let mut page_refs = Vec::new();
    let mut page_objects = Vec::new();
    let mut content_objects = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let content_id = 4 + index * 2;
        let page_id = 3 + index * 2;
        page_refs.push(format!("{page_id} 0 R"));
        let stream = pdf_stream(page);
        content_objects.push((content_id, stream));
        page_objects.push((
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {content_id} 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>"
            ),
        ));
    }
    let kids = page_refs.join(" ");
    objects.push(format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()).into_bytes());
    let mut ordered: Vec<Vec<u8>> = vec![objects[0].clone(), objects[1].clone()];
    let mut extras = Vec::new();
    for ((page_id, page), (content_id, content)) in page_objects.into_iter().zip(content_objects) {
        extras.push((page_id, page.into_bytes()));
        extras.push((content_id, content));
    }
    extras.sort_by_key(|item| item.0);
    for (_id, bytes) in extras {
        ordered.push(bytes);
    }
    let mut output = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0];
    for (index, object) in ordered.iter().enumerate() {
        offsets.push(output.len());
        output.extend(format!("{} 0 obj\n", index + 1).bytes());
        output.extend(object);
        output.extend(b"\nendobj\n");
    }
    let xref = output.len();
    output.extend(format!("xref\n0 {}\n", ordered.len() + 1).bytes());
    output.extend(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        output.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    output.extend(
        format!(
            "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
            ordered.len() + 1
        )
        .bytes(),
    );
    output
}

fn pdf_stream(page: &str) -> Vec<u8> {
    let mut body = String::from("BT /F1 10 Tf 54 750 Td 14 TL\n");
    for line in page.split('\n') {
        body.push_str(&format!("({}) Tj T*\n", pdf_escape(line)));
    }
    body.push_str("ET");
    format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()).into_bytes()
}

fn pdf_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' | '(' | ')' => {
                out.push('\\');
                out.push(ch);
            }
            '\u{2013}' => out.push('-'),
            '\u{2014}' => out.push_str("--"),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{00B7}' => out.push_str(" - "),
            '\u{00B3}' => out.push_str("^3"),
            '\u{00B2}' => out.push_str("^2"),
            '\u{00B1}' => out.push_str("+/-"),
            '\u{00D7}' => out.push('x'),
            '\u{00B0}' => out.push_str(" deg"),
            '\u{00E0}' | '\u{00E1}' | '\u{00E2}' | '\u{00E3}' | '\u{00E4}' | '\u{00E5}' => out.push('a'),
            '\u{00C0}' | '\u{00C1}' | '\u{00C2}' | '\u{00C3}' | '\u{00C4}' | '\u{00C5}' => out.push('A'),
            '\u{00E7}' => out.push('c'),
            '\u{00C7}' => out.push('C'),
            '\u{00E8}' | '\u{00E9}' | '\u{00EA}' | '\u{00EB}' => out.push('e'),
            '\u{00C8}' | '\u{00C9}' | '\u{00CA}' | '\u{00CB}' => out.push('E'),
            '\u{00EC}' | '\u{00ED}' | '\u{00EE}' | '\u{00EF}' => out.push('i'),
            '\u{00CC}' | '\u{00CD}' | '\u{00CE}' | '\u{00CF}' => out.push('I'),
            '\u{00F1}' => out.push('n'),
            '\u{00D1}' => out.push('N'),
            '\u{00F2}' | '\u{00F3}' | '\u{00F4}' | '\u{00F5}' | '\u{00F6}' => out.push('o'),
            '\u{00D2}' | '\u{00D3}' | '\u{00D4}' | '\u{00D5}' | '\u{00D6}' => out.push('O'),
            '\u{00F9}' | '\u{00FA}' | '\u{00FB}' | '\u{00FC}' => out.push('u'),
            '\u{00D9}' | '\u{00DA}' | '\u{00DB}' | '\u{00DC}' => out.push('U'),
            ch if (' '..='~').contains(&ch) => out.push(ch),
            _ => out.push('?'),
        }
    }
    out
}

fn wrap_ascii(text: &str, width: usize) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        if word_len > width {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut chunk = String::new();
            for ch in word.chars() {
                chunk.push(ch);
                if chunk.chars().count() == width {
                    lines.push(std::mem::take(&mut chunk));
                }
            }
            if !chunk.is_empty() {
                current = chunk;
            }
            continue;
        }
        let current_len = current.chars().count();
        if current_len + word_len + 1 > width && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_starts_with_header() {
        let bytes = pdf_bytes(&["Hominin Lab".into(), "Sahelanthropus tchadensis".into()]);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.windows(5).any(|window| window == b"%%EOF"));
    }

    #[test]
    fn pdf_transliterates_unicode_and_wraps_long_tokens() {
        let escaped = pdf_escape("Toumaï — 320–380 cm³ · Musée de l’Homme");
        assert!(!escaped.contains('?'), "unexpected replacement in {escaped}");
        assert!(escaped.contains("Toumai"));
        assert!(escaped.contains("320-380 cm^3"));
        assert!(escaped.contains("Musee"));

        let long_word = "a".repeat(200);
        let wrapped = wrap_ascii(&long_word, 95);
        assert_eq!(wrapped.len(), 3);
        assert!(wrapped.iter().all(|line| line.len() <= 95));
    }
}
