use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::inspect::{self, InspectReport};
use crate::models::*;
use crate::paths::{self, AppPaths};
use crate::util::{
    age_bounds, capacity_bounds, clean, file_stamp, finite, json_object, new_id, now,
    optional_finite, sha256_bytes, whitelist, AppResult,
};

pub struct Db {
    pub conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        if path.exists() {
            match connect(path) {
                Ok(db) => Ok(db),
                Err(err) => {
                    let moved = paths::quarantine_database(path)?;
                    let db = connect(path)?;
                    db.set_meta(
                        "recovery",
                        &format!(
                            "The previous database could not be opened ({err}). It was moved to {} and a new database was created. Bundled catalog records were seeded again. Imported files that remain on disk are not deleted, but they are not reattached automatically.",
                            moved.display()
                        ),
                    )?;
                    Ok(db)
                }
            }
        } else {
            connect(path)
        }
    }

    pub fn seed(&self, paths: &AppPaths) -> AppResult<()> {
        seed_catalog(self, paths)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO app_meta(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row("SELECT value FROM app_meta WHERE key = ?1", params![key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|err| err.to_string())
    }

    pub fn bootstrap(&self, paths: &AppPaths) -> AppResult<Bootstrap> {
        Ok(Bootstrap {
            storage: self.storage(paths)?,
            specimens: self.specimens(paths)?,
            taxa: self.taxa()?,
            ranges: self.ranges()?,
            periods: self.periods()?,
            relationships: self.relationships()?,
            phylogeny_views: self.views()?,
            references: self.references(paths)?,
            providers: self.providers()?,
            settings: self.settings_object()?,
            comparisons: self.comparisons()?,
            collections: self.collections()?,
            landmark_definitions: self.landmark_defs()?,
            recent: self.recent()?,
            imports: self.imports()?,
        })
    }

    pub fn storage(&self, paths: &AppPaths) -> AppResult<StorageInfo> {
        let bundled: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM specimens WHERE bundled = 1", [], |row| row.get(0))
            .map_err(|err| err.to_string())?;
        let imported: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM specimens WHERE bundled = 0", [], |row| row.get(0))
            .map_err(|err| err.to_string())?;
        Ok(StorageInfo {
            root: paths.root.display().to_string(),
            database_path: paths.database().display().to_string(),
            bundled_count: bundled,
            imported_count: imported,
            recovery_note: self.meta("recovery")?,
        })
    }

    pub fn specimens(&self, paths: &AppPaths) -> AppResult<Vec<SpecimenDto>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM specimens ORDER BY taxon COLLATE NOCASE, specimen_code COLLATE NOCASE")
            .map_err(|err| err.to_string())?;
        let ids: Vec<String> = stmt
            .query_map([], |row| row.get(0))
            .map_err(|err| err.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| err.to_string())?;
        ids.into_iter()
            .map(|id| self.specimen(paths, &id))
            .collect()
    }

    pub fn specimen(&self, paths: &AppPaths, id: &str) -> AppResult<SpecimenDto> {
        let row = self
            .conn
            .query_row(
                "SELECT id, taxon_id, taxon, common_name, specimen_code, specimen_type,
                        age_min_ma, age_max_ma, age_basis, age_notes,
                        cranial_capacity_min, cranial_capacity_max, cranial_capacity_specimen,
                        cranial_capacity_basis, cranial_capacity_notes,
                        discovery_location, discovery_region, discovery_country, discovery_year, discoverer,
                        clade, phylogeny_json, certainty_notes, morphology_json, license_json, provenance_json,
                        bundled, favorite, created_at, updated_at
                 FROM specimens WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, Option<f64>>(6)?,
                        row.get::<_, Option<f64>>(7)?,
                        row.get::<_, String>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, Option<f64>>(10)?,
                        row.get::<_, Option<f64>>(11)?,
                        row.get::<_, Option<f64>>(12)?,
                        row.get::<_, String>(13)?,
                        row.get::<_, Option<String>>(14)?,
                        row.get::<_, Option<String>>(15)?,
                        row.get::<_, Option<String>>(16)?,
                        row.get::<_, Option<String>>(17)?,
                        row.get::<_, Option<i64>>(18)?,
                        row.get::<_, Option<String>>(19)?,
                        row.get::<_, Option<String>>(20)?,
                        row.get::<_, String>(21)?,
                        row.get::<_, Option<String>>(22)?,
                        row.get::<_, String>(23)?,
                        row.get::<_, String>(24)?,
                        row.get::<_, String>(25)?,
                        row.get::<_, i64>(26)?,
                        row.get::<_, i64>(27)?,
                        row.get::<_, String>(28)?,
                        row.get::<_, String>(29)?,
                    ))
                },
            )
            .map_err(|_| format!("No specimen is stored with id {id}."))?;
        let thumb = paths.thumbnail(&row.0).ok();
        Ok(SpecimenDto {
            id: row.0.clone(),
            taxon_id: row.1,
            taxon: row.2,
            common_name: row.3,
            specimen_code: row.4,
            specimen_type: row.5,
            age_min_ma: row.6,
            age_max_ma: row.7,
            age_basis: row.8,
            age_notes: row.9,
            cranial_capacity_min: row.10,
            cranial_capacity_max: row.11,
            cranial_capacity_specimen: row.12,
            cranial_capacity_basis: row.13,
            cranial_capacity_notes: row.14,
            discovery: DiscoveryDto {
                location: row.15,
                region: row.16,
                country: row.17,
                year: row.18,
                discoverer: row.19,
            },
            clade: row.20,
            phylogeny: parse_json(&row.21),
            certainty_notes: row.22,
            morphology: parse_json(&row.23),
            license: parse_json(&row.24),
            provenance: parse_json(&row.25),
            bundled: row.26 == 1,
            favorite: row.27 == 1,
            tags: self.string_column(
                "SELECT tag FROM specimen_tags WHERE specimen_id = ?1 ORDER BY tag",
                &row.0,
            )?,
            meshes: self.meshes(paths, &row.0)?,
            landmarks: self.landmarks(&row.0)?,
            measurements: self.measurements_for(&row.0)?,
            annotations: self.annotations_for(Some(&row.0))?,
            thumbnail_path: thumb
                .filter(|path| path.exists())
                .map(|path| path.display().to_string()),
            created_at: row.28,
            updated_at: row.29,
        })
    }

    pub fn update_specimen(&self, id: &str, edit: &SpecimenEdit) -> AppResult<()> {
        self.specimen_exists(id)?;
        let taxon = clean(&edit.taxon, 200);
        if taxon.is_empty() {
            return Err("A taxonomic name or “Unspecified” is required.".into());
        }
        let (age_min, age_max) = age_bounds(edit.age_min_ma, edit.age_max_ma)?;
        let age_basis = whitelist(
            &edit.age_basis,
            &["published_range", "measured", "estimated", "unknown", "user_entered"],
            "Age basis",
        )?;
        if (age_min.is_some() || age_max.is_some()) && age_basis == "unknown" {
            return Err("An age range needs a basis, or clear both bounds.".into());
        }
        let (cap_min, cap_max, cap_specimen) = capacity_bounds(
            edit.cranial_capacity_min,
            edit.cranial_capacity_max,
            edit.cranial_capacity_specimen,
        )?;
        let cap_basis = whitelist(
            &edit.cranial_capacity_basis,
            &[
                "measured",
                "published",
                "published_estimate",
                "estimated",
                "taxonomic_average",
                "unknown",
                "user_entered",
            ],
            "Cranial capacity basis",
        )?;
        if (cap_min.is_some() || cap_max.is_some() || cap_specimen.is_some()) && cap_basis == "unknown"
        {
            return Err(
                "A cranial capacity figure needs a basis: measured, published, published_estimate, estimated, taxonomic_average, or user_entered."
                    .into(),
            );
        }
        let morphology = json_object(&edit.morphology_json, "Morphology notes")?;
        let taxon_id = self.taxon_id_for_name(&taxon)?;
        self.conn
            .execute(
                "UPDATE specimens SET
                    taxon_id = ?1, taxon = ?2, common_name = ?3, specimen_code = ?4, specimen_type = ?5,
                    age_min_ma = ?6, age_max_ma = ?7, age_basis = ?8, age_notes = ?9,
                    cranial_capacity_min = ?10, cranial_capacity_max = ?11, cranial_capacity_specimen = ?12,
                    cranial_capacity_basis = ?13, cranial_capacity_notes = ?14,
                    discovery_location = ?15, discovery_region = ?16, discovery_country = ?17,
                    discovery_year = ?18, discoverer = ?19, certainty_notes = ?20,
                    morphology_json = ?21, updated_at = ?22
                 WHERE id = ?23",
                params![
                    taxon_id,
                    taxon,
                    clean_opt(edit.common_name.as_deref(), 200),
                    clean_opt(edit.specimen_code.as_deref(), 120),
                    clean(&edit.specimen_type, 80),
                    age_min,
                    age_max,
                    age_basis,
                    clean_opt(edit.age_notes.as_deref(), 2000),
                    cap_min,
                    cap_max,
                    cap_specimen,
                    cap_basis,
                    clean_opt(edit.cranial_capacity_notes.as_deref(), 2000),
                    clean_opt(edit.discovery_location.as_deref(), 300),
                    clean_opt(edit.discovery_region.as_deref(), 200),
                    clean_opt(edit.discovery_country.as_deref(), 120),
                    edit.discovery_year,
                    clean_opt(edit.discoverer.as_deref(), 300),
                    clean_opt(edit.certainty_notes.as_deref(), 2000),
                    morphology.to_string(),
                    now(),
                    id,
                ],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn set_favorite(&self, id: &str, favorite: bool) -> AppResult<()> {
        self.specimen_exists(id)?;
        self.conn
            .execute(
                "UPDATE specimens SET favorite = ?1, updated_at = ?2 WHERE id = ?3",
                params![favorite, now(), id],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn set_tags(&self, id: &str, tags: &[String]) -> AppResult<()> {
        self.specimen_exists(id)?;
        let tx = self.conn.unchecked_transaction().map_err(|err| err.to_string())?;
        tx.execute("DELETE FROM specimen_tags WHERE specimen_id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        for tag in tags.iter().take(32) {
            let tag = clean(tag, 40);
            if tag.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO specimen_tags(specimen_id, tag) VALUES (?1, ?2)",
                params![id, tag],
            )
            .map_err(|err| err.to_string())?;
        }
        tx.commit().map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn touch_recent(&self, id: &str) -> AppResult<()> {
        self.specimen_exists(id)?;
        self.conn
            .execute(
                "INSERT INTO recent_specimens(specimen_id, viewed_at) VALUES (?1, ?2)
                 ON CONFLICT(specimen_id) DO UPDATE SET viewed_at = excluded.viewed_at",
                params![id, now()],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn delete_specimen(&self, paths: &AppPaths, id: &str) -> AppResult<()> {
        let bundled: i64 = self
            .conn
            .query_row(
                "SELECT bundled FROM specimens WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .map_err(|_| format!("No specimen is stored with id {id}."))?;
        if bundled == 1 {
            return Err(
                "Bundled catalog records stay in the library so the seed data can remain traceable. Edit notes, or import a scan as a separate specimen."
                    .into(),
            );
        }
        let dir = paths.imported_dir(id)?;
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|err| format!("Could not remove imported files: {err}"))?;
        }
        let thumb = paths.thumbnail(id)?;
        if thumb.exists() {
            let _ = fs::remove_file(thumb);
        }
        self.conn
            .execute("DELETE FROM specimens WHERE id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn inspect_file(&self, path: &str, sidecar: Option<&str>) -> AppResult<InspectReport> {
        let _ = self;
        let sidecar = sidecar.map(PathBuf::from);
        inspect::inspect_path(Path::new(path), sidecar.as_deref())
    }

    pub fn import_specimen(&self, paths: &AppPaths, request: &ImportRequest) -> AppResult<ImportOutcome> {
        let source = PathBuf::from(&request.source_path);
        let source_name = source
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "specimen".into());
        let history_id = new_id("import");
        self.conn
            .execute(
                "INSERT INTO import_history(id, source_name, specimen_id, status, message, created_at)
                 VALUES (?1, ?2, NULL, 'started', NULL, ?3)",
                params![history_id, clean(&source_name, 240), now()],
            )
            .map_err(|err| err.to_string())?;
        let outcome = self.import_inner(paths, request, &source, &source_name);
        let (status, specimen_id, message) = match &outcome {
            Ok(outcome) => (
                outcome.status.clone(),
                outcome.specimen_id.clone(),
                if outcome.report.errors.is_empty() {
                    outcome.report.warnings.join(" ")
                } else {
                    outcome.report.errors.join(" ")
                },
            ),
            Err(err) => ("failed".into(), None, err.clone()),
        };
        self.conn
            .execute(
                "UPDATE import_history SET status = ?1, specimen_id = ?2, message = ?3 WHERE id = ?4",
                params![status, specimen_id, clean(&message, 2000), history_id],
            )
            .map_err(|err| err.to_string())?;
        outcome
    }

    fn import_inner(
        &self,
        paths: &AppPaths,
        request: &ImportRequest,
        source: &Path,
        source_name: &str,
    ) -> AppResult<ImportOutcome> {
        let (report, bytes) = inspect::inspect_path_with_bytes(source, None)?;
        if !report.errors.is_empty() {
            return Ok(ImportOutcome {
                status: "invalid".into(),
                specimen_id: None,
                existing_specimen_id: None,
                report,
            });
        }
        let hash = sha256_bytes(&bytes);
        if let Some(existing) = self.mesh_owner(&hash)? {
            if !request.acknowledge_duplicate {
                return Ok(ImportOutcome {
                    status: "duplicate".into(),
                    specimen_id: None,
                    existing_specimen_id: Some(existing),
                    report,
                });
            }
        }
        let scale = finite(request.scale_mm, "Millimeter scale")?;
        if !(1e-6..1_000_000.0).contains(&scale) {
            return Err("Millimeter scale must be greater than zero and less than 1000000.".into());
        }
        let (age_min, age_max) = age_bounds(request.age_min_ma, request.age_max_ma)?;
        let age_basis = whitelist(
            &request.age_basis,
            &["published_range", "measured", "estimated", "unknown", "user_entered"],
            "Age basis",
        )?;
        if (age_min.is_some() || age_max.is_some()) && age_basis == "unknown" {
            return Err("An age range needs a basis, or clear both bounds.".into());
        }
        let taxon = if request.unidentified {
            "Unspecified".into()
        } else {
            let taxon = clean(&request.taxon, 200);
            if taxon.is_empty() {
                return Err("Enter a taxonomic name, or save the specimen as unidentified.".into());
            }
            taxon
        };
        let specimen_type = clean(&request.specimen_type, 80);
        if specimen_type.is_empty() {
            return Err("A specimen type is required.".into());
        }
        let verification = whitelist(
            &request.verification_status,
            &[
                "user_imported_unverified",
                "user_verified_metadata",
                "scan_with_documentation",
                "reconstruction",
                "schematic_illustration",
            ],
            "Verification status",
        )?;
        let morphology = if let Some(raw) = &request.morphology_json {
            json_object(raw, "Morphology notes")?
        } else {
            json!({
                "basis": "user_entered",
                "disclaimer": "Entered during import. Blank fields were not supplied and must not be treated as observations.",
                "diagnostic_features": []
            })
        };
        let id = new_id("spec");
        let mesh_id = new_id("mesh");
        let dir = paths.imported_dir(&id)?;
        fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        let file_name = format!("original.{}", report.format);
        let dest = dir.join(&file_name);
        if let Err(err) = fs::write(&dest, &bytes) {
            let _ = fs::remove_dir_all(&dir);
            return Err(format!("Could not store the original file: {err}"));
        }
        if report.format == "gltf" {
            if let Err(err) = copy_gltf_companions(source, &bytes, &dir) {
                let _ = fs::remove_dir_all(&dir);
                return Err(err);
            }
        }
        let relative = format!("specimens/imported/{id}/{file_name}");
        let taxon_id = self.taxon_id_for_name(&taxon)?;
        let license = json!({
            "license_name": clean_opt(request.license_name.as_deref(), 300),
            "license_url": null,
            "attribution": clean_opt(request.attribution.as_deref(), 1000),
            "redistribution_allowed": request.redistribution_allowed,
            "source_url": clean_opt(request.source_url.as_deref(), 500)
        });
        let reconstruction = whitelist(
            request.reconstruction_status.as_deref().unwrap_or("unspecified"),
            &[
                "original_scan",
                "repaired_scan",
                "mirrored_reconstruction",
                "composite_reconstruction",
                "reference_model",
                "schematic_illustration",
                "unspecified",
            ],
            "Reconstruction status",
        )?;
        let provenance = json!({
            "repository": clean_opt(request.repository.as_deref(), 300),
            "original_creator": clean_opt(request.original_creator.as_deref(), 300),
            "dataset_id": null,
            "accession_number": clean_opt(request.specimen_code.as_deref(), 120),
            "acquisition_date": now(),
            "verification_status": verification,
            "source_file_name": source_name,
            "checksum_sha256": hash,
            "reconstruction_status": reconstruction,
            "reconstruction_note": "This status is the importer's declaration. The application does not authenticate a file as a museum scan."
        });
        let bbox = match (report.bbox_min, report.bbox_max) {
            (Some(min), Some(max)) => Some(json!({"min": min, "max": max})),
            _ => None,
        };
        let tx = self.conn.unchecked_transaction().map_err(|err| err.to_string())?;
        let inserted = tx.execute(
            "INSERT INTO specimens(
                id, taxon_id, taxon, common_name, specimen_code, specimen_type,
                age_min_ma, age_max_ma, age_basis, age_notes,
                cranial_capacity_min, cranial_capacity_max, cranial_capacity_specimen,
                cranial_capacity_basis, cranial_capacity_notes,
                discovery_location, discovery_region, discovery_country, discovery_year, discoverer,
                clade, phylogeny_json, certainty_notes, morphology_json, license_json, provenance_json,
                bundled, favorite, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10,
                NULL, NULL, NULL, 'unknown', 'No cranial capacity was entered at import.',
                NULL, NULL, NULL, NULL, NULL,
                NULL, '{}', 'Imported by the user. Phylogenetic relationships were not inferred.',
                ?11, ?12, ?13, 0, 0, ?14, ?14
             )",
            params![
                id,
                taxon_id,
                taxon,
                clean_opt(request.common_name.as_deref(), 200),
                clean_opt(request.specimen_code.as_deref(), 120),
                specimen_type,
                age_min,
                age_max,
                age_basis,
                clean_opt(request.age_notes.as_deref(), 2000),
                morphology.to_string(),
                license.to_string(),
                provenance.to_string(),
                now(),
            ],
        );
        if let Err(err) = inserted {
            let _ = fs::remove_dir_all(&dir);
            return Err(err.to_string());
        }
        let processing = json!({
            "steps": [{
                "action": "archive_original",
                "note": "The source file was copied. It was not cleaned, decimated, or aligned."
            }]
        })
        .to_string();
        if let Err(err) = tx.execute(
            "INSERT INTO specimen_meshes(
                id, specimen_id, label, relative_path, format, role, scale_mm,
                vertex_count, face_count, bbox_json, orientation_notes, sha256, active, created_at,
                source_filename, reconstruction_status, processing_json
             ) VALUES (?1, ?2, 'Original import', ?3, ?4, 'original', ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?12, ?13, ?14)",
            params![
                mesh_id,
                id,
                relative,
                report.format,
                scale,
                report.vertex_count as i64,
                report.face_count as i64,
                bbox.map(|value| value.to_string()),
                "Original imported file. Later processing writes a separate copy.",
                hash,
                now(),
                source_name,
                reconstruction,
                processing,
            ],
        ) {
            let _ = fs::remove_dir_all(&dir);
            return Err(err.to_string());
        }
        tx.commit().map_err(|err| {
            let _ = fs::remove_dir_all(&dir);
            err.to_string()
        })?;
        Ok(ImportOutcome {
            status: "imported".into(),
            specimen_id: Some(id),
            existing_specimen_id: None,
            report,
        })
    }

    pub fn save_processed(&self, paths: &AppPaths, input: &ProcessedMeshInput) -> AppResult<String> {
        self.specimen_exists(&input.specimen_id)?;
        let format = whitelist(&input.format, &["stl", "obj", "glb", "gltf", "drc"], "Processed format")?;
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            input.bytes_base64.trim(),
        )
        .map_err(|_| "The processed mesh could not be decoded.".to_string())?;
        if bytes.len() > 80_000_000 {
            return Err(
                "The processed copy is larger than 80 MB. Export the file and import it instead. The original was not modified."
                    .into(),
            );
        }
        let report = inspect::inspect_bytes(format, &bytes)?;
        if !report.errors.is_empty() {
            return Err(report.errors.join(" "));
        }
        let scale = match input.scale_mm {
            Some(value) => {
                let s = finite(value, "Millimeter scale")?;
                if !(1e-6..1_000_000.0).contains(&s) {
                    return Err("Millimeter scale must be greater than zero and less than 1000000.".into());
                }
                s
            }
            None => 1.0,
        };
        let label = clean(&input.label, 160);
        if label.is_empty() {
            return Err("A processed copy needs a label.".into());
        }
        let dir = paths.imported_dir(&input.specimen_id)?;
        fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        let file_name = format!("processed-{}.{}", file_stamp(), format);
        let dest = dir.join(&file_name);
        fs::write(&dest, &bytes).map_err(|err| err.to_string())?;
        let relative = format!("specimens/imported/{}/{file_name}", input.specimen_id);
        let mesh_id = new_id("mesh");
        let bbox = match (report.bbox_min, report.bbox_max) {
            (Some(min), Some(max)) => Some(json!({"min": min, "max": max}).to_string()),
            _ => None,
        };
        let result = (|| -> AppResult<()> {
            let tx = self.conn.unchecked_transaction().map_err(|err| err.to_string())?;
            if input.make_active {
                tx.execute(
                    "UPDATE specimen_meshes SET active = 0 WHERE specimen_id = ?1",
                    params![input.specimen_id],
                )
                .map_err(|err| err.to_string())?;
            }
            let parent: Option<String> = tx
                .query_row(
                    "SELECT id FROM specimen_meshes
                     WHERE specimen_id = ?1 AND role IN ('original', 'schematic_illustration')
                     ORDER BY created_at LIMIT 1",
                    params![input.specimen_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|err| err.to_string())?;
            let processing = json!({
                "steps": [{
                    "action": "working_copy",
                    "parentMeshId": parent,
                    "note": "The archived original was not overwritten."
                }]
            })
            .to_string();
            tx.execute(
                "INSERT INTO specimen_meshes(
                    id, specimen_id, label, relative_path, format, role, scale_mm,
                    vertex_count, face_count, bbox_json, orientation_notes, sha256, active, created_at,
                    parent_mesh_id, reconstruction_status, processing_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 'processed', ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'working_copy', ?15)",
                params![
                    mesh_id,
                    input.specimen_id,
                    label,
                    relative,
                    format,
                    scale,
                    (report.format != "drc").then_some(report.vertex_count as i64),
                    (report.format != "drc").then_some(report.face_count as i64),
                    bbox,
                    "Processed copy. The archived original file was not modified.",
                    sha256_bytes(&bytes),
                    input.make_active,
                    now(),
                    parent,
                    processing,
                ],
            )
            .map_err(|err| err.to_string())?;
            tx.commit().map_err(|err| err.to_string())?;
            Ok(())
        })();
        if let Err(err) = result {
            let _ = fs::remove_file(&dest);
            return Err(err);
        }
        Ok(mesh_id)
    }

    pub fn set_active_mesh(&self, specimen_id: &str, mesh_id: &str) -> AppResult<()> {
        let owner: String = self
            .conn
            .query_row(
                "SELECT specimen_id FROM specimen_meshes WHERE id = ?1",
                params![mesh_id],
                |row| row.get(0),
            )
            .map_err(|_| "That mesh version is not in the library.".to_string())?;
        if owner != specimen_id {
            return Err("The mesh version belongs to a different specimen.".into());
        }
        let tx = self.conn.unchecked_transaction().map_err(|err| err.to_string())?;
        tx.execute(
            "UPDATE specimen_meshes SET active = 0 WHERE specimen_id = ?1",
            params![specimen_id],
        )
        .map_err(|err| err.to_string())?;
        tx.execute(
            "UPDATE specimen_meshes SET active = 1 WHERE id = ?1",
            params![mesh_id],
        )
        .map_err(|err| err.to_string())?;
        tx.commit().map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn save_thumbnail(&self, paths: &AppPaths, specimen_id: &str, bytes_base64: &str) -> AppResult<String> {
        self.specimen_exists(specimen_id)?;
        let bytes = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            bytes_base64.trim(),
        )
        .map_err(|_| "The thumbnail could not be decoded.".to_string())?;
        if bytes.len() > 2_000_000 || bytes.len() < 32 {
            return Err("The thumbnail is empty or larger than 2 MB.".into());
        }
        if &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
            return Err("Thumbnails must be PNG files.".into());
        }
        let path = paths.thumbnail(specimen_id)?;
        fs::write(&path, bytes).map_err(|err| err.to_string())?;
        Ok(path.display().to_string())
    }

    pub fn upsert_landmark(&self, input: &LandmarkInput) -> AppResult<()> {
        self.specimen_exists(&input.specimen_id)?;
        let bilateral: i64 = self
            .conn
            .query_row(
                "SELECT bilateral FROM landmark_definitions WHERE name = ?1",
                params![input.name],
                |row| row.get(0),
            )
            .map_err(|_| format!("Unknown landmark '{}'. Landmarks are not placed automatically.", input.name))?;
        let side = whitelist(&input.side, &["midline", "left", "right"], "Landmark side")?;
        if bilateral == 0 && side != "midline" {
            return Err(format!(
                "{} is a midline landmark. Choose midline rather than a side.",
                input.name
            ));
        }
        if bilateral == 1 && side == "midline" {
            return Err(format!(
                "{} is bilateral. Place a left or right point instead of a midline point.",
                input.name
            ));
        }
        let confidence = whitelist(
            &input.confidence,
            &["high", "medium", "low", "unspecified"],
            "Confidence",
        )?;
        for (value, axis) in [(input.x, "x"), (input.y, "y"), (input.z, "z")] {
            finite(value, &format!("Landmark {axis}"))?;
        }
        let description: String = self
            .conn
            .query_row(
                "SELECT description FROM landmark_definitions WHERE name = ?1",
                params![input.name],
                |row| row.get(0),
            )
            .map_err(|err| err.to_string())?;
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM anatomical_landmarks WHERE specimen_id = ?1 AND name = ?2 AND side = ?3",
                params![input.specimen_id, input.name, side],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| err.to_string())?;
        let stamp = now();
        if let Some(id) = existing {
            self.conn
                .execute(
                    "UPDATE anatomical_landmarks
                     SET mesh_id = ?1, x = ?2, y = ?3, z = ?4, placement_method = 'manual',
                         confidence = ?5, reference_note = ?6, updated_at = ?7
                     WHERE id = ?8",
                    params![
                        input.mesh_id,
                        input.x,
                        input.y,
                        input.z,
                        confidence,
                        clean_opt(input.reference_note.as_deref(), 500),
                        stamp,
                        id
                    ],
                )
                .map_err(|err| err.to_string())?;
        } else {
            self.conn
                .execute(
                    "INSERT INTO anatomical_landmarks(
                        id, specimen_id, mesh_id, name, side, x, y, z, description,
                        placement_method, confidence, reference_note, created_at, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'manual', ?10, ?11, ?12, ?12)",
                    params![
                        new_id("lm"),
                        input.specimen_id,
                        input.mesh_id,
                        input.name,
                        side,
                        input.x,
                        input.y,
                        input.z,
                        description,
                        confidence,
                        clean_opt(input.reference_note.as_deref(), 500),
                        stamp
                    ],
                )
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    pub fn delete_landmark(&self, id: &str) -> AppResult<()> {
        let changed = self
            .conn
            .execute("DELETE FROM anatomical_landmarks WHERE id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        if changed == 0 {
            return Err("That landmark is not stored.".into());
        }
        Ok(())
    }

    pub fn create_measurement(&self, input: &MeasurementInput) -> AppResult<MeasurementDto> {
        self.specimen_exists(&input.specimen_id)?;
        if let Some(comparison) = &input.comparison_id {
            self.comparison_exists(comparison)?;
        }
        let kind = whitelist(&input.kind, &["linear", "angle", "polyline", "named"], "Measurement kind")?;
        let basis = whitelist(
            &input.basis,
            &[
                "direct_3d",
                "landmark",
                "polyline_not_geodesic",
                "named_chord",
                "unaligned_shared_view",
            ],
            "Measurement basis",
        )?;
        let unit = whitelist(&input.unit, &["mm", "deg"], "Unit")?;
        if input.points.len() > 64 {
            return Err("A measurement can store at most 64 points.".into());
        }
        for point in &input.points {
            for value in point {
                optional_finite(Some(*value), "Measurement coordinate")?;
            }
        }
        let value = match kind {
            "linear" | "named" => {
                if input.points.len() != 2 {
                    return Err("A linear measurement needs exactly two points.".into());
                }
                if unit != "mm" {
                    return Err("Linear measurements are stored in millimeters.".into());
                }
                crate::geometry::measure_distance(input.points[0], input.points[1])?
            }
            "angle" => {
                if input.points.len() != 3 {
                    return Err("An angle needs three points, with the vertex second.".into());
                }
                if unit != "deg" {
                    return Err("Angles are stored in degrees.".into());
                }
                crate::geometry::measure_angle(input.points[0], input.points[1], input.points[2])?
            }
            "polyline" => {
                if input.points.len() < 2 {
                    return Err("A surface polyline needs at least two points.".into());
                }
                if unit != "mm" {
                    return Err("Polyline lengths are stored in millimeters.".into());
                }
                let mut total = 0.0;
                for pair in input.points.windows(2) {
                    total += crate::geometry::measure_distance(pair[0], pair[1])?;
                }
                total
            }
            _ => return Err("Unsupported measurement.".into()),
        };
        let id = new_id("measure");
        let created = now();
        let name = clean(&input.name, 160);
        if name.is_empty() {
            return Err("A measurement needs a name.".into());
        }
        self.conn
            .execute(
                "INSERT INTO measurements(
                    id, specimen_id, comparison_id, kind, name, value, unit, points_json, basis, notes, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    id,
                    input.specimen_id,
                    input.comparison_id,
                    kind,
                    name,
                    value,
                    unit,
                    serde_json::to_string(&input.points).map_err(|err| err.to_string())?,
                    basis,
                    clean_opt(input.notes.as_deref(), 1000),
                    created
                ],
            )
            .map_err(|err| err.to_string())?;
        Ok(MeasurementDto {
            id,
            comparison_id: input.comparison_id.clone(),
            kind: kind.into(),
            name,
            value: Some(value),
            unit: unit.into(),
            points: json!(input.points),
            basis: basis.into(),
            notes: clean_opt(input.notes.as_deref(), 1000),
            created_at: created,
        })
    }

    pub fn delete_measurement(&self, id: &str) -> AppResult<()> {
        let changed = self
            .conn
            .execute("DELETE FROM measurements WHERE id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        if changed == 0 {
            return Err("That measurement is not stored.".into());
        }
        Ok(())
    }

    pub fn save_annotation(&self, input: &AnnotationInput) -> AppResult<String> {
        let kind = whitelist(
            &input.kind,
            &[
                "text",
                "landmark",
                "surface",
                "measurement",
                "comparison",
                "observation",
                "bookmark",
            ],
            "Annotation kind",
        )?;
        let body = clean(&input.body, 8_000);
        if body.is_empty() {
            return Err("An annotation needs text.".into());
        }
        if let Some(specimen_id) = &input.specimen_id {
            self.specimen_exists(specimen_id)?;
        }
        if let Some(comparison_id) = &input.comparison_id {
            self.comparison_exists(comparison_id)?;
        }
        let position = if let Some(point) = input.position {
            for (value, axis) in point.iter().zip(["x", "y", "z"]) {
                finite(*value, &format!("Annotation {axis}"))?;
            }
            Some(json!(point))
        } else {
            None
        };
        let stamp = now();
        if let Some(id) = &input.id {
            let changed = self
                .conn
                .execute(
                    "UPDATE annotations
                     SET specimen_id = ?1, comparison_id = ?2, kind = ?3, title = ?4, body = ?5,
                         position_json = ?6, updated_at = ?7
                     WHERE id = ?8",
                    params![
                        input.specimen_id,
                        input.comparison_id,
                        kind,
                        clean_opt(input.title.as_deref(), 160),
                        body,
                        position.as_ref().map(|value| value.to_string()),
                        stamp,
                        id
                    ],
                )
                .map_err(|err| err.to_string())?;
            if changed == 0 {
                return Err("That annotation is not stored.".into());
            }
            Ok(id.clone())
        } else {
            let id = new_id("note");
            self.conn
                .execute(
                    "INSERT INTO annotations(
                        id, specimen_id, mesh_id, comparison_id, kind, title, body, position_json, created_at, updated_at
                     ) VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                    params![
                        id,
                        input.specimen_id,
                        input.comparison_id,
                        kind,
                        clean_opt(input.title.as_deref(), 160),
                        body,
                        position.as_ref().map(|value| value.to_string()),
                        stamp
                    ],
                )
                .map_err(|err| err.to_string())?;
            Ok(id)
        }
    }

    pub fn delete_annotation(&self, id: &str) -> AppResult<()> {
        let changed = self
            .conn
            .execute("DELETE FROM annotations WHERE id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        if changed == 0 {
            return Err("That annotation is not stored.".into());
        }
        Ok(())
    }

    pub fn save_comparison(&self, input: &ComparisonInput) -> AppResult<String> {
        let name = clean(&input.name, 160);
        if name.is_empty() {
            return Err("A comparison session needs a name.".into());
        }
        if !input.payload.is_object() {
            return Err("A comparison session must be a JSON object.".into());
        }
        if input.payload.to_string().len() > 1_000_000 {
            return Err("The comparison session is too large to store.".into());
        }
        let stamp = now();
        if let Some(id) = &input.id {
            let changed = self
                .conn
                .execute(
                    "UPDATE comparison_sessions SET name = ?1, payload_json = ?2, updated_at = ?3 WHERE id = ?4",
                    params![name, input.payload.to_string(), stamp, id],
                )
                .map_err(|err| err.to_string())?;
            if changed == 0 {
                return Err("That comparison session is not stored.".into());
            }
            Ok(id.clone())
        } else {
            let id = new_id("cmp");
            self.conn
                .execute(
                    "INSERT INTO comparison_sessions(id, name, payload_json, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?4)",
                    params![id, name, input.payload.to_string(), stamp],
                )
                .map_err(|err| err.to_string())?;
            Ok(id)
        }
    }

    pub fn delete_comparison(&self, id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM comparison_sessions WHERE id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn comparisons(&self) -> AppResult<Vec<ComparisonDto>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, payload_json, created_at, updated_at
                 FROM comparison_sessions ORDER BY updated_at DESC",
            )
            .map_err(|err| err.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(|err| err.to_string())?;
        rows.map(|row| {
            let (id, name, payload, created_at, updated_at) = row.map_err(|err| err.to_string())?;
            Ok(ComparisonDto {
                id,
                name,
                payload: parse_json(&payload),
                created_at,
                updated_at,
            })
        })
        .collect()
    }

    pub fn save_collection(&self, name: &str, description: Option<&str>) -> AppResult<String> {
        let name = clean(name, 120);
        if name.is_empty() {
            return Err("A collection needs a name.".into());
        }
        let id = new_id("col");
        self.conn
            .execute(
                "INSERT INTO collections(id, name, description, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, name, clean_opt(description, 1000), now()],
            )
            .map_err(|err| {
                if err.to_string().contains("UNIQUE") {
                    "A collection with that name already exists.".to_string()
                } else {
                    err.to_string()
                }
            })?;
        Ok(id)
    }

    pub fn set_collection_member(&self, collection_id: &str, specimen_id: &str, include: bool) -> AppResult<()> {
        self.specimen_exists(specimen_id)?;
        if include {
            self.conn
                .execute(
                    "INSERT OR IGNORE INTO collection_items(collection_id, specimen_id) VALUES (?1, ?2)",
                    params![collection_id, specimen_id],
                )
                .map_err(|err| err.to_string())?;
        } else {
            self.conn
                .execute(
                    "DELETE FROM collection_items WHERE collection_id = ?1 AND specimen_id = ?2",
                    params![collection_id, specimen_id],
                )
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    pub fn save_reference(&self, paths: &AppPaths, input: &ReferenceInput) -> AppResult<String> {
        let _ = paths;
        let title = clean(&input.title, 400);
        if title.is_empty() {
            return Err("A reference needs a title.".into());
        }
        let doc_type = whitelist(
            &input.doc_type,
            &[
                "book",
                "journal_article",
                "dataset",
                "museum_record",
                "repository",
                "other",
            ],
            "Reference type",
        )?;
        let notes = clean(
            input
                .reliability_notes
                .as_deref()
                .unwrap_or("Entered locally. Full text is not stored unless a PDF was imported."),
            1000,
        );
        let stamp = now();
        let id = if let Some(id) = &input.id {
            id.clone()
        } else {
            new_id("ref")
        };
        self.conn
            .execute(
                "INSERT INTO reference_docs(
                    id, doc_type, title, authors, year, venue, doi, url, abstract, citation,
                    local_path, full_text, reliability_notes, text_status, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9, NULL, NULL, ?10, 'metadata_only', ?11)
                 ON CONFLICT(id) DO UPDATE SET
                    doc_type = excluded.doc_type, title = excluded.title, authors = excluded.authors,
                    year = excluded.year, venue = excluded.venue, doi = excluded.doi, url = excluded.url,
                    citation = excluded.citation, reliability_notes = excluded.reliability_notes",
                params![
                    id,
                    doc_type,
                    title,
                    clean_opt(input.authors.as_deref(), 500),
                    input.year,
                    clean_opt(input.venue.as_deref(), 300),
                    clean_opt(input.doi.as_deref(), 120),
                    clean_opt(input.url.as_deref(), 500),
                    clean_opt(input.citation.as_deref(), 1000),
                    notes,
                    stamp
                ],
            )
            .map_err(|err| err.to_string())?;
        self.reindex_references()?;
        Ok(id)
    }

    pub fn link_reference(&self, reference_id: &str, specimen_id: Option<&str>, taxon_id: Option<&str>) -> AppResult<()> {
        if specimen_id.is_none() && taxon_id.is_none() {
            return Err("Link the reference to a specimen or a taxon.".into());
        }
        let ref_exists: Option<String> = self
            .conn
            .query_row("SELECT id FROM reference_docs WHERE id = ?1", params![reference_id], |row| row.get(0))
            .optional()
            .map_err(|err| err.to_string())?;
        if ref_exists.is_none() {
            return Err("That reference is not stored.".into());
        }
        if let Some(specimen_id) = specimen_id {
            self.specimen_exists(specimen_id)?;
        }
        let already: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM reference_links
                 WHERE reference_id = ?1 AND specimen_id IS ?2 AND taxon_id IS ?3 LIMIT 1",
                params![reference_id, specimen_id, taxon_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| err.to_string())?;
        if already.is_some() {
            return Ok(());
        }
        self.conn
            .execute(
                "INSERT INTO reference_links(id, reference_id, specimen_id, taxon_id) VALUES (?1, ?2, ?3, ?4)",
                params![new_id("link"), reference_id, specimen_id, taxon_id],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn import_pdf(&self, paths: &AppPaths, input: &PdfImport) -> AppResult<String> {
        let title = clean(&input.title, 400);
        if title.is_empty() {
            return Err("Enter the document title. The file name is not stored as a bibliographic title unless you keep it.".into());
        }
        if let Some(specimen_id) = &input.specimen_id {
            self.specimen_exists(specimen_id)?;
        }
        let source = Path::new(&input.source_path);
        if !source.is_file() {
            return Err("The PDF file does not exist.".into());
        }
        let meta = fs::metadata(source).map_err(|err| err.to_string())?;
        if meta.len() > 80_000_000 {
            return Err("PDFs larger than 80 MB are not imported.".into());
        }
        let bytes = fs::read(source).map_err(|err| err.to_string())?;
        if bytes.len() > 80_000_000 {
            return Err("PDFs larger than 80 MB are not imported.".into());
        }
        if !bytes.starts_with(b"%PDF") {
            return Err("The selected file is not a PDF.".into());
        }
        let id = new_id("ref");
        let dest = paths.root.join("research").join(format!("{id}.pdf"));
        fs::write(&dest, &bytes).map_err(|err| err.to_string())?;
        let extracted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pdf_extract::extract_text(&dest)
        }));
        let (full_text, text_status, extra_note) = match extracted {
            Ok(Ok(text)) if text.trim().is_empty() => (
                None,
                "no_text",
                "No extractable text was found. The PDF is stored locally and is not claimed to be indexed.".to_string(),
            ),
            Ok(Ok(text)) => {
                let trimmed: String = text.chars().take(2_000_000).collect();
                let note = if text.chars().count() > trimmed.chars().count() {
                    "Extracted text was truncated at 2,000,000 characters.".to_string()
                } else {
                    "Local text was extracted for search. It may omit figures, captions, and layout.".to_string()
                };
                (Some(trimmed), "full_text_indexed", note)
            }
            Ok(Err(err)) => (
                None,
                "extraction_failed",
                format!("Text extraction failed ({err}). The PDF is stored. Its contents were not indexed."),
            ),
            Err(_) => (
                None,
                "extraction_failed",
                "Text extraction encountered a malformed PDF structure. The PDF is stored locally, and its contents were not indexed.".to_string(),
            ),
        };
        let relative = format!("research/{id}.pdf");
        let saved = (|| -> AppResult<()> {
            let tx = self.conn.unchecked_transaction().map_err(|err| err.to_string())?;
            tx.execute(
                "INSERT INTO reference_docs(
                    id, doc_type, title, authors, year, venue, doi, url, abstract, citation,
                    local_path, full_text, reliability_notes, text_status, created_at
                 ) VALUES (?1, 'journal_article', ?2, ?3, ?4, ?5, ?6, NULL, NULL, ?2, ?7, ?8, ?9, ?10, ?11)",
                params![
                    id,
                    title,
                    clean_opt(input.authors.as_deref(), 500),
                    input.year,
                    clean_opt(input.venue.as_deref(), 300),
                    clean_opt(input.doi.as_deref(), 120),
                    relative,
                    full_text,
                    extra_note,
                    text_status,
                    now()
                ],
            )
            .map_err(|err| err.to_string())?;
            if let Some(specimen_id) = &input.specimen_id {
                tx.execute(
                    "INSERT INTO reference_links(id, reference_id, specimen_id, taxon_id) VALUES (?1, ?2, ?3, NULL)",
                    params![new_id("link"), id, specimen_id],
                )
                .map_err(|err| err.to_string())?;
            }
            tx.commit().map_err(|err| err.to_string())?;
            Ok(())
        })();
        if let Err(err) = saved {
            let _ = fs::remove_file(&dest);
            return Err(err);
        }
        self.reindex_references()?;
        Ok(id)
    }

    fn fts_query(query: &str) -> String {
        query
            .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
            .filter(|term| !term.is_empty() && *term != "AND" && *term != "OR" && *term != "NOT")
            .take(12)
            .map(|term| format!("\"{}\"", term.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND ")
    }

pub fn search_references(&self, paths: &AppPaths, query: &str) -> AppResult<Vec<ReferenceDto>> {
        let fts = Self::fts_query(query);
        if fts.is_empty() {
            return self.references(paths);
        }
        let mut stmt = self
            .conn
            .prepare("SELECT reference_id FROM reference_fts WHERE reference_fts MATCH ?1 LIMIT 100")
            .map_err(|err| err.to_string())?;
        let ids = stmt
            .query_map(params![fts], |row| row.get::<_, String>(0))
            .map_err(|err| format!("Search could not be parsed. Use letters and numbers. {err}"))?;
        let mut found = Vec::new();
        for id in ids {
            let id = id.map_err(|err| err.to_string())?;
            if let Some(document) = self.reference(paths, &id)? {
                found.push(document);
            }
        }
        Ok(found)
    }

    pub fn references(&self, paths: &AppPaths) -> AppResult<Vec<ReferenceDto>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM reference_docs ORDER BY year IS NULL, year, title")
            .map_err(|err| err.to_string())?;
        let ids: Vec<String> = stmt
            .query_map([], |row| row.get(0))
            .map_err(|err| err.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| err.to_string())?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(item) = self.reference(paths, &id)? {
                out.push(item);
            }
        }
        Ok(out)
    }

    pub fn reference(&self, paths: &AppPaths, id: &str) -> AppResult<Option<ReferenceDto>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, doc_type, title, authors, year, venue, doi, url, abstract, citation,
                        local_path, full_text, reliability_notes, text_status
                 FROM reference_docs WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<i64>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, Option<String>>(10)?,
                        row.get::<_, Option<String>>(11)?,
                        row.get::<_, String>(12)?,
                        row.get::<_, String>(13)?,
                    ))
                },
            )
            .optional()
            .map_err(|err| err.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let absolute = row
            .10
            .as_ref()
            .and_then(|relative| paths.resolve_relative(relative).ok())
            .filter(|path| path.exists())
            .map(|path| path.display().to_string());
        Ok(Some(ReferenceDto {
            id: row.0.clone(),
            doc_type: row.1,
            title: row.2,
            authors: row.3,
            year: row.4,
            venue: row.5,
            doi: row.6,
            url: row.7,
            abstract_text: row.8,
            citation: row.9,
            local_path: row.10,
            absolute_path: absolute,
            has_full_text: row.11.as_ref().is_some_and(|text| !text.is_empty()),
            reliability_notes: row.12,
            text_status: row.13,
            specimen_ids: self.string_column(
                "SELECT specimen_id FROM reference_links WHERE reference_id = ?1 AND specimen_id IS NOT NULL",
                &row.0,
            )?,
            taxon_ids: self.string_column(
                "SELECT taxon_id FROM reference_links WHERE reference_id = ?1 AND taxon_id IS NOT NULL",
                &row.0,
            )?,
        }))
    }

    pub fn providers(&self) -> AppResult<Vec<ProviderDto>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, kind, name, base_url, model, temperature, context_window, timeout_ms,
                        enabled, last_checked, last_ok, last_error, capabilities_json
                 FROM ai_providers ORDER BY name",
            )
            .map_err(|err| err.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ProviderDto {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    name: row.get(2)?,
                    base_url: row.get(3)?,
                    model: row.get(4)?,
                    temperature: row.get(5)?,
                    context_window: row.get(6)?,
                    timeout_ms: row.get(7)?,
                    enabled: row.get::<_, i64>(8)? == 1,
                    last_checked: row.get(9)?,
                    last_ok: row.get::<_, Option<i64>>(10)?.map(|value| value == 1),
                    last_error: row.get(11)?,
                    capabilities: row
                        .get::<_, Option<String>>(12)?
                        .as_deref()
                        .map(parse_json),
                })
            })
            .map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn provider(&self, id: &str) -> AppResult<ProviderDto> {
        self.providers()?
            .into_iter()
            .find(|provider| provider.id == id)
            .ok_or_else(|| "That AI provider is not configured.".to_string())
    }

    pub fn save_provider(&self, input: &ProviderInput) -> AppResult<String> {
        let kind = whitelist(&input.kind, &["lmstudio", "ollama", "openai_compat"], "Provider kind")?;
        let base_url = crate::security::validate_endpoint(&input.base_url)?;
        let temperature = finite(input.temperature, "Temperature")?;
        if !(0.0..=2.0).contains(&temperature) {
            return Err("Temperature must be between 0 and 2.".into());
        }
        if input.timeout_ms < 1000 || input.timeout_ms > 600_000 {
            return Err("Timeout must be between 1 and 600 seconds.".into());
        }
        if let Some(window) = input.context_window {
            if !(256..=2_000_000).contains(&window) {
                return Err("Context window must be between 256 and 2000000 tokens, or blank.".into());
            }
        }
        let name = clean(&input.name, 120);
        if name.is_empty() {
            return Err("The provider needs a name.".into());
        }
        let stamp = now();
        let id = input.id.clone().unwrap_or_else(|| new_id("provider"));
        self.conn
            .execute(
                "INSERT INTO ai_providers(
                    id, kind, name, base_url, model, temperature, context_window, timeout_ms, enabled,
                    created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                    kind = excluded.kind, name = excluded.name, base_url = excluded.base_url,
                    model = excluded.model, temperature = excluded.temperature,
                    context_window = excluded.context_window, timeout_ms = excluded.timeout_ms,
                    enabled = excluded.enabled, updated_at = excluded.updated_at",
                params![
                    id,
                    kind,
                    name,
                    base_url,
                    clean_opt(input.model.as_deref(), 200),
                    temperature,
                    input.context_window,
                    input.timeout_ms,
                    input.enabled,
                    stamp
                ],
            )
            .map_err(|err| err.to_string())?;
        Ok(id)
    }

    pub fn delete_provider(&self, id: &str) -> AppResult<()> {
        if id == "provider-lmstudio" || id == "provider-ollama" {
            return Err(
                "The LM Studio and Ollama entries stay in the list so they can be reconfigured. Clear the model or disable the entry instead."
                    .into(),
            );
        }
        self.conn
            .execute("DELETE FROM ai_providers WHERE id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn mark_provider(&self, id: &str, ok: bool, error: Option<&str>, capabilities: Option<&Value>) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE ai_providers
                 SET last_checked = ?1, last_ok = ?2, last_error = ?3, capabilities_json = ?4, updated_at = ?1
                 WHERE id = ?5",
                params![
                    now(),
                    ok,
                    error.map(|text| clean(text, 500)),
                    capabilities.map(|value| value.to_string()),
                    id
                ],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn new_conversation(&self, provider_id: Option<&str>, model: Option<&str>) -> AppResult<String> {
        let id = new_id("chat");
        let stamp = now();
        self.conn
            .execute(
                "INSERT INTO ai_conversations(id, title, provider_id, model, created_at, updated_at)
                 VALUES (?1, 'New conversation', ?2, ?3, ?4, ?4)",
                params![id, provider_id, model, stamp],
            )
            .map_err(|err| err.to_string())?;
        Ok(id)
    }

    pub fn conversations(&self) -> AppResult<Vec<ConversationDto>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, title, provider_id, model, created_at, updated_at
                 FROM ai_conversations ORDER BY updated_at DESC",
            )
            .map_err(|err| err.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ConversationDto {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    provider_id: row.get(2)?,
                    model: row.get(3)?,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                    messages: Vec::new(),
                })
            })
            .map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn conversation(&self, id: &str) -> AppResult<ConversationDto> {
        let mut conversation = self
            .conversations()?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| "That conversation is not stored.".to_string())?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, role, content, tool_name, created_at
                 FROM ai_messages WHERE conversation_id = ?1 ORDER BY created_at, rowid",
            )
            .map_err(|err| err.to_string())?;
        let messages = stmt
            .query_map(params![id], |row| {
                Ok(MessageDto {
                    id: row.get(0)?,
                    role: row.get(1)?,
                    content: row.get(2)?,
                    tool_name: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })
            .map_err(|err| err.to_string())?;
        conversation.messages = messages.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())?;
        Ok(conversation)
    }

    pub fn add_message(&self, conversation_id: &str, role: &str, content: &str, tool_name: Option<&str>) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO ai_messages(id, conversation_id, role, content, tool_name, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    new_id("msg"),
                    conversation_id,
                    role,
                    content,
                    tool_name,
                    now()
                ],
            )
            .map_err(|err| err.to_string())?;
        if role == "user" {
            let title: String = self
                .conn
                .query_row(
                    "SELECT title FROM ai_conversations WHERE id = ?1",
                    params![conversation_id],
                    |row| row.get(0),
                )
                .unwrap_or_else(|_| "New conversation".into());
            if title == "New conversation" {
                let trimmed = clean(content, 80);
                self.conn
                    .execute(
                        "UPDATE ai_conversations SET title = ?1, updated_at = ?2 WHERE id = ?3",
                        params![trimmed, now(), conversation_id],
                    )
                    .map_err(|err| err.to_string())?;
            } else {
                self.conn
                    .execute(
                        "UPDATE ai_conversations SET updated_at = ?1 WHERE id = ?2",
                        params![now(), conversation_id],
                    )
                    .map_err(|err| err.to_string())?;
            }
        } else {
            self.conn
                .execute(
                    "UPDATE ai_conversations SET updated_at = ?1 WHERE id = ?2",
                    params![now(), conversation_id],
                )
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM ai_conversations WHERE id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn clear_conversation(&self, id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM ai_messages WHERE conversation_id = ?1", params![id])
            .map_err(|err| err.to_string())?;
        self.conn
            .execute(
                "UPDATE ai_conversations SET title = 'New conversation', updated_at = ?1 WHERE id = ?2",
                params![now(), id],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn settings_object(&self) -> AppResult<Value> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value_json FROM user_settings")
            .map_err(|err| err.to_string())?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|err| err.to_string())?;
        let mut object = serde_json::Map::new();
        for row in rows {
            let (key, value) = row.map_err(|err| err.to_string())?;
            object.insert(key, parse_json(&value));
        }
        Ok(Value::Object(object))
    }

    pub fn set_setting(&self, key: &str, value: &Value) -> AppResult<()> {
        let key = clean(key, 80);
        if key.is_empty() {
            return Err("A setting key is required.".into());
        }
        self.conn
            .execute(
                "INSERT INTO user_settings(key, value_json) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
                params![key, value.to_string()],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn backup_to(&self, dest: &Path) -> AppResult<()> {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let mut destination = Connection::open(dest).map_err(|err| err.to_string())?;
        let backup = rusqlite::backup::Backup::new(&self.conn, &mut destination)
            .map_err(|err| err.to_string())?;
        backup
            .step(-1)
            .map_err(|err| format!("Database backup failed: {err}"))?;
        Ok(())
    }

    pub fn restore_from(&mut self, paths: &AppPaths, source: &Path) -> AppResult<()> {
        if !source.is_file() {
            return Err("The backup file does not exist.".into());
        }
        let check = Connection::open(source).map_err(|err| format!("The file is not a readable database: {err}"))?;
        let integrity: String = check
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|err| format!("Could not verify backup integrity: {err}"))?;
        if integrity != "ok" {
            return Err(format!("The backup failed integrity check ({integrity}) and was not restored."));
        }
        let version: Option<i64> = check
            .query_row(
                "SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| "The file is not a Hominin Lab database.".to_string())?;
        if version.is_none() {
            return Err("The file has no Hominin Lab schema version, so it was not restored.".into());
        }
        drop(check);
        let safety = paths.backups().join(format!("pre-restore-{}.db", file_stamp()));
        self.backup_to(&safety)?;
        let source_conn = Connection::open(source).map_err(|err| err.to_string())?;
        {
            let backup = rusqlite::backup::Backup::new(&source_conn, &mut self.conn)
                .map_err(|err| err.to_string())?;
            backup
                .step(-1)
                .map_err(|err| format!("Restore failed: {err}"))?;
        }
        drop(source_conn);
        self.conn
            .execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;")
            .map_err(|err| err.to_string())?;
        apply_migrations(&self.conn)?;
        install_schematics(self, paths)?;
        self.reindex_references()?;
        Ok(())
    }

    pub fn taxa(&self) -> AppResult<Vec<TaxonDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, scientific_name, common_name, rank, parent_id, distribution, description, uncertainty_notes FROM taxa ORDER BY scientific_name",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok(TaxonDto {
                id: row.get(0)?,
                scientific_name: row.get(1)?,
                common_name: row.get(2)?,
                rank: row.get(3)?,
                parent_id: row.get(4)?,
                distribution: row.get(5)?,
                description: row.get(6)?,
                uncertainty_notes: row.get(7)?,
            })
        }).map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn ranges(&self) -> AppResult<Vec<RangeDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, taxon_id, min_ma, max_ma, basis, notes FROM geological_ranges",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok(RangeDto {
                id: row.get(0)?,
                taxon_id: row.get(1)?,
                min_ma: row.get(2)?,
                max_ma: row.get(3)?,
                basis: row.get(4)?,
                notes: row.get(5)?,
            })
        }).map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn periods(&self) -> AppResult<Vec<PeriodDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, min_ma, max_ma, parent_id FROM geological_periods ORDER BY max_ma DESC",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok(PeriodDto {
                id: row.get(0)?,
                name: row.get(1)?,
                min_ma: row.get(2)?,
                max_ma: row.get(3)?,
                parent_id: row.get(4)?,
            })
        }).map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn relationships(&self) -> AppResult<Vec<RelationshipDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, hypothesis_set, source_taxon_id, target_taxon_id, relationship_type, confidence, notes FROM phylogenetic_relationships",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok(RelationshipDto {
                id: row.get(0)?,
                hypothesis_set: row.get(1)?,
                source_taxon_id: row.get(2)?,
                target_taxon_id: row.get(3)?,
                relationship_type: row.get(4)?,
                confidence: row.get(5)?,
                notes: row.get(6)?,
            })
        }).map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn views(&self) -> AppResult<Vec<PhylogenyViewDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, disclaimer, layout_json FROM phylogeny_views",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        }).map_err(|err| err.to_string())?;
        rows.map(|row| {
            let (id, title, disclaimer, layout) = row.map_err(|err| err.to_string())?;
            Ok(PhylogenyViewDto {
                id,
                title,
                disclaimer,
                layout: normalize_phylogeny_layout(parse_json(&layout)),
            })
        }).collect()
    }

    pub fn landmark_defs(&self) -> AppResult<Vec<LandmarkDefDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT name, region, bilateral, description FROM landmark_definitions ORDER BY name",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok(LandmarkDefDto {
                name: row.get(0)?,
                region: row.get(1)?,
                bilateral: row.get::<_, i64>(2)? == 1,
                description: row.get(3)?,
            })
        }).map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn imports(&self) -> AppResult<Vec<ImportHistoryDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, source_name, specimen_id, status, message, created_at
             FROM import_history ORDER BY created_at DESC LIMIT 100",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| {
            Ok(ImportHistoryDto {
                id: row.get(0)?,
                source_name: row.get(1)?,
                specimen_id: row.get(2)?,
                status: row.get(3)?,
                message: row.get(4)?,
                created_at: row.get(5)?,
            })
        }).map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    pub fn collections(&self) -> AppResult<Vec<CollectionDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, description FROM collections ORDER BY name",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))).map_err(|err| err.to_string())?;
        let mut collections = Vec::new();
        for row in rows {
            let (id, name, description) = row.map_err(|err| err.to_string())?;
            collections.push(CollectionDto {
                specimen_ids: self.string_column(
                    "SELECT specimen_id FROM collection_items WHERE collection_id = ?1",
                    &id,
                )?,
                id,
                name,
                description,
            });
        }
        Ok(collections)
    }

    pub fn recent(&self) -> AppResult<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT specimen_id FROM recent_specimens ORDER BY viewed_at DESC LIMIT 12")
            .map_err(|err| err.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get(0))
            .map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|err| err.to_string())
    }

    pub fn mesh_by_id(&self, paths: &AppPaths, mesh_id: &str) -> AppResult<MeshDto> {
        let row = self
            .conn
            .query_row(
                "SELECT id, label, format, role, scale_mm, vertex_count, face_count, bbox_json,
                        orientation_notes, sha256, active, relative_path,
                        source_filename, reconstruction_status, parent_mesh_id
                 FROM specimen_meshes WHERE id = ?1",
                params![mesh_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, f64>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                        row.get::<_, Option<i64>>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, i64>(10)?,
                        row.get::<_, String>(11)?,
                        row.get::<_, Option<String>>(12)?,
                        row.get::<_, String>(13)?,
                        row.get::<_, Option<String>>(14)?,
                    ))
                },
            )
            .map_err(|_| "That mesh is not in the library.".to_string())?;
        let absolute = paths.resolve_relative(&row.11)?;
        Ok(MeshDto {
            id: row.0,
            label: row.1,
            format: row.2,
            role: row.3,
            scale_mm: row.4,
            vertex_count: row.5,
            face_count: row.6,
            bbox: row.7.as_deref().map(parse_json),
            orientation_notes: row.8,
            sha256: row.9,
            active: row.10 == 1,
            absolute_path: absolute.display().to_string(),
            relative_path: row.11,
            source_filename: row.12,
            reconstruction_status: row.13,
            parent_mesh_id: row.14,
        })
    }

    fn meshes(&self, paths: &AppPaths, specimen_id: &str) -> AppResult<Vec<MeshDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, label, format, role, scale_mm, vertex_count, face_count, bbox_json,
                    orientation_notes, sha256, active, relative_path,
                    source_filename, reconstruction_status, parent_mesh_id
             FROM specimen_meshes WHERE specimen_id = ?1 ORDER BY created_at",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map(params![specimen_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, Option<i64>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, i64>(10)?,
                row.get::<_, String>(11)?,
                row.get::<_, Option<String>>(12)?,
                row.get::<_, String>(13)?,
                row.get::<_, Option<String>>(14)?,
            ))
        }).map_err(|err| err.to_string())?;
        let mut meshes = Vec::new();
        for row in rows {
            let row = row.map_err(|err| err.to_string())?;
            let absolute = paths
                .resolve_relative(&row.11)
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            meshes.push(MeshDto {
                id: row.0,
                label: row.1,
                format: row.2,
                role: row.3,
                scale_mm: row.4,
                vertex_count: row.5,
                face_count: row.6,
                bbox: row.7.as_deref().map(parse_json),
                orientation_notes: row.8,
                sha256: row.9,
                active: row.10 == 1,
                absolute_path: absolute,
                relative_path: row.11,
                source_filename: row.12,
                reconstruction_status: row.13,
                parent_mesh_id: row.14,
            });
        }
        Ok(meshes)
    }

    fn landmarks(&self, specimen_id: &str) -> AppResult<Vec<LandmarkDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, side, x, y, z, description, placement_method, confidence, reference_note, landmark_class
             FROM anatomical_landmarks WHERE specimen_id = ?1 ORDER BY name, side",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map(params![specimen_id], |row| {
            let x: Option<f64> = row.get(3)?;
            Ok(LandmarkDto {
                id: row.get(0)?,
                name: row.get(1)?,
                side: row.get(2)?,
                x,
                y: row.get(4)?,
                z: row.get(5)?,
                description: row.get(6)?,
                placement_method: row.get(7)?,
                confidence: row.get(8)?,
                reference_note: row.get(9)?,
                landmark_class: row.get(10)?,
                placed: x.is_some(),
            })
        }).map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
    }

    fn measurements_for(&self, specimen_id: &str) -> AppResult<Vec<MeasurementDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, comparison_id, kind, name, value, unit, points_json, basis, notes, created_at
             FROM measurements WHERE specimen_id = ?1 ORDER BY created_at",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map(params![specimen_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<f64>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, String>(9)?,
            ))
        }).map_err(|err| err.to_string())?;
        rows.map(|row| {
            let row = row.map_err(|err| err.to_string())?;
            Ok(MeasurementDto {
                id: row.0,
                comparison_id: row.1,
                kind: row.2,
                name: row.3,
                value: row.4,
                unit: row.5,
                points: parse_json(&row.6),
                basis: row.7,
                notes: row.8,
                created_at: row.9,
            })
        }).collect()
    }

    fn annotations_for(&self, specimen_id: Option<&str>) -> AppResult<Vec<AnnotationDto>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, comparison_id, kind, title, body, position_json, created_at, updated_at
             FROM annotations WHERE specimen_id IS ?1 OR (?1 IS NOT NULL AND specimen_id = ?1)
             ORDER BY updated_at",
        ).map_err(|err| err.to_string())?;
        let rows = stmt.query_map(params![specimen_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
            ))
        }).map_err(|err| err.to_string())?;
        rows.map(|row| {
            let row = row.map_err(|err| err.to_string())?;
            Ok(AnnotationDto {
                id: row.0,
                comparison_id: row.1,
                kind: row.2,
                title: row.3,
                body: row.4,
                position: row.5.as_deref().map(parse_json),
                created_at: row.6,
                updated_at: row.7,
            })
        }).collect()
    }

    fn string_column(&self, sql: &str, id: &str) -> AppResult<Vec<String>> {
        let mut stmt = self.conn.prepare(sql).map_err(|err| err.to_string())?;
        let rows = stmt
            .query_map(params![id], |row| row.get(0))
            .map_err(|err| err.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|err| err.to_string())
    }

    pub(crate) fn specimen_exists(&self, id: &str) -> AppResult<()> {
        let found: Option<String> = self
            .conn
            .query_row("SELECT id FROM specimens WHERE id = ?1", params![id], |row| row.get(0))
            .optional()
            .map_err(|err| err.to_string())?;
        found.map(|_| ()).ok_or_else(|| format!("No specimen is stored with id {id}."))
    }

    fn comparison_exists(&self, id: &str) -> AppResult<()> {
        let found: Option<String> = self
            .conn
            .query_row("SELECT id FROM comparison_sessions WHERE id = ?1", params![id], |row| row.get(0))
            .optional()
            .map_err(|err| err.to_string())?;
        found.map(|_| ()).ok_or_else(|| "That comparison session is not stored.".to_string())
    }

    fn taxon_id_for_name(&self, name: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT id FROM taxa WHERE scientific_name = ?1 COLLATE NOCASE",
                params![name],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| err.to_string())
    }

    fn mesh_owner(&self, hash: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT specimen_id FROM specimen_meshes WHERE sha256 = ?1 LIMIT 1",
                params![hash],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| err.to_string())
    }

    fn reindex_references(&self) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM reference_fts", [])
            .map_err(|err| err.to_string())?;
        self.conn
            .execute(
                "INSERT INTO reference_fts(reference_id, title, authors, abstract, body)
                 SELECT id, title, COALESCE(authors, ''), COALESCE(abstract, ''), COALESCE(full_text, '')
                 FROM reference_docs",
                [],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }
}

fn apply_migrations(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(include_str!("../../migrations/001_init.sql"))
        .map_err(|err| format!("Database migration failed: {err}"))?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (1, ?1)",
        params![now()],
    )
    .map_err(|err| err.to_string())?;
    let version: i64 = conn
        .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |row| row.get(0))
        .map_err(|err| err.to_string())?;
    if version < 2 {
        let tx = conn.unchecked_transaction().map_err(|err| err.to_string())?;
        tx.execute_batch(include_str!("../../migrations/002_morphometrics.sql"))
            .map_err(|err| format!("Morphometrics migration failed: {err}"))?;
        tx.execute(
            "INSERT INTO schema_migrations(version, applied_at) VALUES (2, ?1)",
            params![now()],
        )
        .map_err(|err| err.to_string())?;
        tx.commit().map_err(|err| err.to_string())?;
    }
    Ok(())
}

fn connect(path: &Path) -> AppResult<Db> {
    let conn = Connection::open(path).map_err(|err| format!("Could not open the database: {err}"))?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;")
        .map_err(|err| err.to_string())?;
    apply_migrations(&conn)?;
    let db = Db { conn };
    let integrity: String = db
        .conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|err| err.to_string())?;
    if integrity != "ok" {
        return Err(format!("Database integrity check failed: {integrity}"));
    }
    db.conn
        .execute(
            "UPDATE import_history
             SET status = 'interrupted',
                 message = trim(COALESCE(message, '') || ' Import was still marked as running when the database opened.')
             WHERE status = 'started'",
            [],
        )
        .map_err(|err| err.to_string())?;
    Ok(db)
}

fn normalize_phylogeny_layout(mut value: Value) -> Value {
    if let Some(nodes) = value.get_mut("nodes").and_then(|v| v.as_array_mut()) {
        for node in nodes {
            if let Some(obj) = node.as_object_mut() {
                if !obj.contains_key("taxonId") {
                    if let Some(id) = obj.get("taxon_id").cloned() {
                        obj.insert("taxonId".into(), id);
                    }
                }
            }
        }
    }
    value
}

fn copy_gltf_companions(source: &Path, bytes: &[u8], dest_dir: &Path) -> AppResult<()> {
    let uris = inspect::gltf_external_uris(bytes)?;
    if uris.is_empty() {
        return Ok(());
    }
    let source_dir = source
        .parent()
        .ok_or("Could not resolve the folder containing the glTF file.")?;
    let mut total_bytes: u64 = 0;
    for uri in uris {
        let src = crate::security::join_under(source_dir, &uri)?;
        if !src.is_file() {
            return Err(format!(
                "The glTF references companion file '{uri}', which was not found beside the glTF."
            ));
        }
        let meta = fs::metadata(&src).map_err(|err| err.to_string())?;
        total_bytes = total_bytes.saturating_add(meta.len());
        if total_bytes > 500_000_000 {
            return Err("glTF companion buffers exceed the 500 MB limit.".into());
        }
        let dst = dest_dir.join(&uri);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        fs::copy(&src, &dst).map_err(|err| format!("Could not copy companion '{uri}': {err}"))?;
    }
    Ok(())
}

fn parse_json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

fn clean_opt(value: Option<&str>, max: usize) -> Option<String> {
    value.map(|text| clean(text, max)).filter(|text| !text.is_empty())
}

fn seed_catalog(db: &Db, paths: &AppPaths) -> AppResult<()> {
    let specimens: Value = serde_json::from_str(include_str!("../../datasets/specimens.json"))
        .map_err(|err| err.to_string())?;
    let taxonomy: Value = serde_json::from_str(include_str!("../../datasets/taxonomy.json"))
        .map_err(|err| err.to_string())?;
    let references: Value = serde_json::from_str(include_str!("../../datasets/references.json"))
        .map_err(|err| err.to_string())?;
    let landmarks: Value = serde_json::from_str(include_str!("../../datasets/landmarks.json"))
        .map_err(|err| err.to_string())?;
    let stamp = now();
    let tx = db.conn.unchecked_transaction().map_err(|err| err.to_string())?;
    for taxon in taxonomy["taxa"].as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO taxa(id, scientific_name, common_name, rank, parent_id, distribution, description, uncertainty_notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                taxon["id"].as_str(),
                taxon["scientific_name"].as_str(),
                taxon["common_name"].as_str(),
                taxon["rank"].as_str(),
                taxon["parent_id"].as_str(),
                taxon["distribution"].as_str(),
                taxon["description"].as_str(),
                taxon["uncertainty_notes"].as_str().unwrap_or("")
            ],
        ).map_err(|err| err.to_string())?;
    }
    for range in taxonomy["ranges"].as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO geological_ranges(id, taxon_id, min_ma, max_ma, basis, notes) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                range["id"].as_str(),
                range["taxon_id"].as_str(),
                range["min_ma"].as_f64(),
                range["max_ma"].as_f64(),
                range["basis"].as_str(),
                range["notes"].as_str().unwrap_or("")
            ],
        ).map_err(|err| err.to_string())?;
    }
    for period in taxonomy["periods"].as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO geological_periods(id, name, min_ma, max_ma, parent_id) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                period["id"].as_str(),
                period["name"].as_str(),
                period["min_ma"].as_f64(),
                period["max_ma"].as_f64(),
                period["parent_id"].as_str()
            ],
        ).map_err(|err| err.to_string())?;
    }
    for edge in taxonomy["relationships"].as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO phylogenetic_relationships(
                id, hypothesis_set, source_taxon_id, target_taxon_id, relationship_type, confidence, notes
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                edge["id"].as_str(),
                edge["hypothesis_set"].as_str(),
                edge["source_taxon_id"].as_str(),
                edge["target_taxon_id"].as_str(),
                edge["relationship_type"].as_str(),
                edge["confidence"].as_str(),
                edge["notes"].as_str().unwrap_or("")
            ],
        ).map_err(|err| err.to_string())?;
    }
    for view in taxonomy["views"].as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO phylogeny_views(id, title, disclaimer, layout_json) VALUES (?1, ?2, ?3, ?4)",
            params![
                view["id"].as_str(),
                view["title"].as_str(),
                view["disclaimer"].as_str(),
                view["layout_json"].to_string()
            ],
        ).map_err(|err| err.to_string())?;
    }
    for landmark in landmarks.as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO landmark_definitions(name, region, bilateral, description) VALUES (?1, ?2, ?3, ?4)",
            params![
                landmark["name"].as_str(),
                landmark["region"].as_str(),
                landmark["bilateral"].as_bool().unwrap_or(false),
                landmark["description"].as_str().unwrap_or("")
            ],
        ).map_err(|err| err.to_string())?;
    }
    for specimen in specimens.as_array().cloned().unwrap_or_default() {
        let phylogeny = json!({
            "clade": specimen["phylogeny"]["clade"].as_str().unwrap_or(""),
            "confirmed_relatives": specimen["phylogeny"]["confirmed_relatives"].clone(),
            "hypothesized_ancestors": specimen["phylogeny"]["hypothesized_ancestors"].clone(),
            "certainty_notes": specimen["phylogeny"]["certainty_notes"].as_str().unwrap_or("")
        });
        tx.execute(
            "INSERT OR IGNORE INTO specimens(
                id, taxon_id, taxon, common_name, specimen_code, specimen_type,
                age_min_ma, age_max_ma, age_basis, age_notes,
                cranial_capacity_min, cranial_capacity_max, cranial_capacity_specimen,
                cranial_capacity_basis, cranial_capacity_notes,
                discovery_location, discovery_region, discovery_country, discovery_year, discoverer,
                clade, phylogeny_json, certainty_notes, morphology_json, license_json, provenance_json,
                bundled, favorite, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19, ?20,
                ?21, ?22, ?23, ?24, ?25, ?26,
                1, 0, ?27, ?27
             )",
            params![
                specimen["id"].as_str(),
                specimen["taxon_id"].as_str(),
                specimen["taxon"].as_str(),
                specimen["common_name"].as_str(),
                specimen["specimen_code"].as_str(),
                specimen["specimen_type"].as_str(),
                specimen["geological_age_ma"]["min"].as_f64(),
                specimen["geological_age_ma"]["max"].as_f64(),
                specimen["age_basis"].as_str().unwrap_or("unknown"),
                specimen["age_notes"].as_str(),
                specimen["cranial_capacity_cc"]["min"].as_f64(),
                specimen["cranial_capacity_cc"]["max"].as_f64(),
                specimen["cranial_capacity_cc"]["specimen_estimate"].as_f64(),
                specimen["cranial_capacity_basis"].as_str().unwrap_or("unknown"),
                specimen["cranial_capacity_notes"].as_str(),
                specimen["discovery"]["location"].as_str(),
                specimen["discovery"]["region"].as_str(),
                specimen["discovery"]["country"].as_str(),
                specimen["discovery"]["year"].as_i64(),
                specimen["discovery"]["discoverer"].as_str(),
                specimen["phylogeny"]["clade"].as_str(),
                phylogeny.to_string(),
                specimen["phylogeny"]["certainty_notes"].as_str(),
                specimen["morphology_notes"].to_string(),
                specimen["license"].to_string(),
                specimen["provenance"].to_string(),
                stamp
            ],
        ).map_err(|err| err.to_string())?;
    }
    for document in references["documents"].as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO reference_docs(
                id, doc_type, title, authors, year, venue, doi, url, abstract, citation,
                local_path, full_text, reliability_notes, text_status, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, NULL, ?11, 'metadata_only', ?12)",
            params![
                document["id"].as_str(),
                document["doc_type"].as_str(),
                document["title"].as_str(),
                document["authors"].as_str(),
                document["year"].as_i64(),
                document["venue"].as_str(),
                document["doi"].as_str(),
                document["url"].as_str(),
                document["abstract"].as_str(),
                document["citation"].as_str(),
                document["reliability_notes"].as_str().unwrap_or(""),
                stamp
            ],
        ).map_err(|err| err.to_string())?;
    }
    for link in references["links"].as_array().cloned().unwrap_or_default() {
        tx.execute(
            "INSERT OR IGNORE INTO reference_links(id, reference_id, specimen_id, taxon_id) VALUES (?1, ?2, ?3, ?4)",
            params![
                link["id"].as_str(),
                link["reference_id"].as_str(),
                link["specimen_id"].as_str(),
                link["taxon_id"].as_str()
            ],
        ).map_err(|err| err.to_string())?;
    }
    tx.execute(
        "INSERT OR IGNORE INTO ai_providers(
            id, kind, name, base_url, model, temperature, context_window, timeout_ms, enabled, created_at, updated_at
         ) VALUES
         ('provider-lmstudio', 'lmstudio', 'LM Studio', 'http://127.0.0.1:1234/v1', NULL, 0.2, NULL, 60000, 1, ?1, ?1),
         ('provider-ollama', 'ollama', 'Ollama', 'http://127.0.0.1:11434/v1', NULL, 0.2, NULL, 60000, 1, ?1, ?1)",
        params![stamp],
    ).map_err(|err| err.to_string())?;
    tx.execute(
        "INSERT OR IGNORE INTO user_settings(key, value_json) VALUES
         ('workspace', '\"museum\"'),
         ('graphics', '\"auto\"'),
         ('graphicsUserSet', 'false'),
         ('activeProviderId', 'null')",
        [],
    ).map_err(|err| err.to_string())?;
    tx.commit().map_err(|err| err.to_string())?;
    db.reindex_references()?;
    install_schematics(db, paths)?;
    db.set_meta("seed_version", "1")?;
    Ok(())
}

fn install_schematics(db: &Db, paths: &AppPaths) -> AppResult<()> {
    const MESHES: &[(&str, &str, &[u8])] = &[
        ("spec-tm266", "tm266-schematic.glb", include_bytes!("../resources/specimens/tm266-schematic.glb")),
        ("spec-knmer1813", "knmer1813-schematic.glb", include_bytes!("../resources/specimens/knmer1813-schematic.glb")),
        ("spec-knmer3733", "knmer3733-schematic.glb", include_bytes!("../resources/specimens/knmer3733-schematic.glb")),
        ("spec-laferassie1", "laferassie1-schematic.glb", include_bytes!("../resources/specimens/laferassie1-schematic.glb")),
    ];
    for (specimen_id, file_name, bytes) in MESHES {
        let dest = paths.bundled_file(file_name);
        let hash = sha256_bytes(bytes);
        if !dest.exists() || sha256_bytes(&fs::read(&dest).unwrap_or_default()) != hash {
            fs::write(&dest, bytes).map_err(|err| format!("Could not write {file_name}: {err}"))?;
        }
        let report = inspect::inspect_glb(bytes)?;
        let relative = format!("specimens/bundled/{file_name}");
        let bbox = json!({
            "min": report.bbox_min,
            "max": report.bbox_max
        });
        let existing: Option<String> = db
            .conn
            .query_row(
                "SELECT id FROM specimen_meshes WHERE specimen_id = ?1 AND role = 'schematic_illustration'",
                params![specimen_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| err.to_string())?;
        if let Some(id) = existing {
            db.conn.execute(
                "UPDATE specimen_meshes
                 SET sha256 = ?1, vertex_count = ?2, face_count = ?3, bbox_json = ?4, relative_path = ?5
                 WHERE id = ?6",
                params![hash, report.vertex_count as i64, report.face_count as i64, bbox.to_string(), relative, id],
            ).map_err(|err| err.to_string())?;
        } else {
            db.conn.execute(
                "INSERT INTO specimen_meshes(
                    id, specimen_id, label, relative_path, format, role, scale_mm,
                    vertex_count, face_count, bbox_json, orientation_notes, sha256, active, created_at
                 ) VALUES (?1, ?2, 'Schematic illustration', ?3, 'glb', 'schematic_illustration', 1,
                           ?4, ?5, ?6, ?7, ?8, 1, ?9)",
                params![
                    new_id("mesh"),
                    specimen_id,
                    relative,
                    report.vertex_count as i64,
                    report.face_count as i64,
                    bbox.to_string(),
                    "+Y up, +Z anterior, +X toward the specimen's left. Illustration axes, not a registered fossil orientation.",
                    hash,
                    now()
                ],
            ).map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> (PathBuf, Db, AppPaths) {
        let root = std::env::temp_dir().join(format!("hominin-db-{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::under(root.clone()).unwrap();
        let db = Db::open(&paths.database()).unwrap();
        db.seed(&paths).unwrap();
        (root, db, paths)
    }

    #[test]
    fn seed_keeps_unknowns_and_schematics() {
        let (root, db, paths) = temp_db();
        let lucy = db.specimen(&paths, "spec-al288-1").unwrap();
        assert!(lucy.meshes.is_empty());
        assert!(lucy.cranial_capacity_specimen.is_none());
        assert_eq!(lucy.provenance["verification_status"], "no_mesh_bundled");
        let neanderthal = db.specimen(&paths, "spec-laferassie1").unwrap();
        assert!(neanderthal.cranial_capacity_specimen.is_none());
        assert_eq!(neanderthal.meshes[0].role, "schematic_illustration");
        assert!(neanderthal.meshes[0].absolute_path.ends_with("laferassie1-schematic.glb"));
        let erectus = db.specimen(&paths, "spec-knmer3733").unwrap();
        assert_eq!(erectus.cranial_capacity_basis, "published_estimate");
        assert_eq!(erectus.cranial_capacity_specimen, Some(848.0));
        let reference = db.reference(&paths, "ref-brunet-2002").unwrap().unwrap();
        assert!(!reference.has_full_text);
        assert_eq!(reference.text_status, "metadata_only");
        let hits = db.search_references(&paths, "Zollikofer").unwrap();
        assert!(hits.iter().any(|item| item.id == "ref-zollikofer-2005"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn import_validates_and_preserves_original() {
        let (root, db, paths) = temp_db();
        let mut bytes = vec![0_u8; 84 + 50];
        bytes[80..84].copy_from_slice(&1_u32.to_le_bytes());
        bytes[96..100].copy_from_slice(&1_f32.to_le_bytes());
        bytes[112..116].copy_from_slice(&1_f32.to_le_bytes());
        let source = root.join("one.stl");
        fs::write(&source, &bytes).unwrap();
        let request = ImportRequest {
            source_path: source.display().to_string(),
            taxon: "Homo erectus".into(),
            common_name: None,
            specimen_code: Some("TEST-1".into()),
            specimen_type: "cranium".into(),
            scale_mm: 1.0,
            age_min_ma: None,
            age_max_ma: None,
            age_basis: "unknown".into(),
            age_notes: None,
            license_name: None,
            attribution: Some("Test file".into()),
            source_url: None,
            redistribution_allowed: false,
            verification_status: "user_imported_unverified".into(),
            morphology_json: None,
            acknowledge_duplicate: false,
            unidentified: false,
            repository: None,
            original_creator: None,
            reconstruction_status: None,
        };
        let first = db.import_specimen(&paths, &request).unwrap();
        assert_eq!(first.status, "imported");
        let original = fs::read(&source).unwrap();
        let stored = db.specimen(&paths, first.specimen_id.as_deref().unwrap()).unwrap();
        let archived = fs::read(&stored.meshes[0].absolute_path).unwrap();
        assert_eq!(original, archived);
        let second = db.import_specimen(&paths, &request).unwrap();
        assert_eq!(second.status, "duplicate");
        assert!(db.delete_specimen(&paths, "spec-tm266").is_err());
        db.delete_specimen(&paths, first.specimen_id.as_deref().unwrap()).unwrap();
        assert!(!Path::new(&stored.meshes[0].absolute_path).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn measurement_is_computed_in_rust() {
        let (root, db, paths) = temp_db();
        let saved = db.create_measurement(&MeasurementInput {
            specimen_id: "spec-knmer1813".into(),
            comparison_id: None,
            kind: "linear".into(),
            name: "Test chord".into(),
            unit: "mm".into(),
            points: vec![[0.0, 0.0, 0.0], [3.0, 4.0, 0.0]],
            basis: "direct_3d".into(),
            notes: None,
        }).unwrap();
        assert_eq!(saved.value, Some(5.0));
        let _ = paths;
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn backup_round_trip() {
        let (root, db, paths) = temp_db();
        let dest = paths.backups().join("one.db");
        db.backup_to(&dest).unwrap();
        let copy = Db::open(&dest).unwrap();
        assert!(copy.specimen(&paths, "spec-tm266").is_ok() || copy.meta("seed_version").unwrap().is_some());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn phylogeny_views_normalize_taxon_id_and_fts_handles_unicode() {
        let (root, db, paths) = temp_db();
        let views = db.views().unwrap();
        assert!(!views.is_empty());
        for view in &views {
            let nodes = view.layout["nodes"].as_array().unwrap();
            assert!(!nodes.is_empty());
            for node in nodes {
                assert!(
                    node["taxonId"].as_str().is_some_and(|s| !s.is_empty()),
                    "missing camelCase taxonId in view {}",
                    view.id
                );
            }
        }
        let ref_id = db
            .save_reference(
                &paths,
                &ReferenceInput {
                    id: None,
                    doc_type: "journal_article".into(),
                    title: "Toumaï cranial morphology study".into(),
                    authors: Some("Musée Lab".into()),
                    year: Some(2024),
                    venue: None,
                    doi: None,
                    url: None,
                    citation: None,
                    reliability_notes: None,
                },
            )
            .unwrap();
        let hits = db.search_references(&paths, "Toumaï").unwrap();
        assert!(hits.iter().any(|item| item.id == ref_id));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn processed_mesh_preserves_original_and_records_counts() {
        let (root, db, paths) = temp_db();
        let mut stl = vec![0_u8; 84 + 50];
        stl[80..84].copy_from_slice(&1_u32.to_le_bytes());
        stl[96..100].copy_from_slice(&10_f32.to_le_bytes());
        stl[112..116].copy_from_slice(&10_f32.to_le_bytes());
        let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &stl);
        let proc_id = db
            .save_processed(
                &paths,
                &ProcessedMeshInput {
                    specimen_id: "spec-tm266".into(),
                    format: "stl".into(),
                    label: "Decimated copy".into(),
                    bytes_base64: encoded,
                    make_active: false,
                    scale_mm: Some(1.0),
                },
            )
            .unwrap();
        let spec = db.specimen(&paths, "spec-tm266").unwrap();
        let processed = spec.meshes.iter().find(|m| m.id == proc_id).unwrap();
        assert_eq!(processed.vertex_count, Some(3));
        assert_eq!(processed.face_count, Some(1));
        assert_eq!(processed.reconstruction_status, "working_copy");
        assert!(processed.parent_mesh_id.is_some());
        assert!(spec.meshes.iter().any(|m| m.role == "schematic_illustration" && m.active));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn corrupt_db_quarantines_and_restore_rejects_garbage() {
        let root = std::env::temp_dir().join(format!("hominin-corrupt-{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::under(root.clone()).unwrap();
        fs::write(paths.database(), b"not a valid sqlite database").unwrap();
        let mut db = Db::open(&paths.database()).unwrap();
        db.seed(&paths).unwrap();
        assert!(db.meta("recovery").unwrap().is_some());

        let bad_backup = paths.backups().join("broken.db");
        fs::write(&bad_backup, b"corrupted bytes").unwrap();
        assert!(db.restore_from(&paths, &bad_backup).is_err());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn gltf_import_copies_companion_bin_and_rejects_negative_age() {
        let (root, db, paths) = temp_db();
        let staging = root.join("staging");
        fs::create_dir_all(&staging).unwrap();
        let mut bin = Vec::new();
        for v in [0.0_f32, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        fs::write(staging.join("mesh.bin"), &bin).unwrap();
        let gltf = serde_json::json!({
            "asset": {"version": "2.0"},
            "buffers": [{"uri": "mesh.bin", "byteLength": bin.len()}],
            "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": bin.len()}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [10, 10, 0]}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}]
        });
        let gltf_path = staging.join("skull.gltf");
        fs::write(&gltf_path, gltf.to_string()).unwrap();

        let bad_age = ImportRequest {
            source_path: gltf_path.display().to_string(),
            taxon: "Homo erectus".into(),
            common_name: None,
            specimen_code: Some("GLTF-1".into()),
            specimen_type: "cranium".into(),
            scale_mm: 1.0,
            age_min_ma: Some(-1.0),
            age_max_ma: Some(1.0),
            age_basis: "estimated".into(),
            age_notes: None,
            license_name: None,
            attribution: None,
            source_url: None,
            redistribution_allowed: false,
            verification_status: "user_imported_unverified".into(),
            morphology_json: None,
            acknowledge_duplicate: false,
            unidentified: false,
            repository: None,
            original_creator: None,
            reconstruction_status: None,
        };
        assert!(db.import_specimen(&paths, &bad_age).is_err());

        let valid = ImportRequest {
            age_min_ma: None,
            age_max_ma: None,
            age_basis: "unknown".into(),
            ..bad_age
        };
        let outcome = db.import_specimen(&paths, &valid).unwrap();
        assert_eq!(outcome.status, "imported");
        let spec_id = outcome.specimen_id.unwrap();
        assert!(paths.imported_dir(&spec_id).unwrap().join("mesh.bin").is_file());
        let _ = fs::remove_dir_all(root);
    }
}
