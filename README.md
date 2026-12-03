# Hominin Lab

Offline-first desktop laboratory for hominin cranial comparison. The interface is React and Three.js. The catalog, mesh archive, measurements, morphometrics, and AI tool calls live in a Rust core behind Tauri v2. After installation, the museum, library, measurements, timeline, and notes do not need a network. Network use is limited to AI endpoints you configure and test yourself.

These photographs are of the Linux build running on this machine, with the seeded catalog. They are the application window, not mockups. Morphometrics is in the same build; a separate photograph of that workspace was not taken. Number keys 1–9 switch workspaces when focus is not in a text field.

## Museum

The museum opens on the last selected specimen. Here that is La Ferrassie 1. The mesh on screen is the bundled schematic. The side panel says so: the cranium is an illustration, the published age is a range, and no cranial capacity is stored for this specimen. The Older and Later controls walk the catalog by the stored age bounds. That order is not a lineage.

![Museum workspace showing the La Ferrassie 1 schematic and its catalog panel](docs/images/museum.png)

## Laboratory

The laboratory is the inspection bench for one specimen. Render mode, light, color, opacity, roughness, exposure, and sagittal/transverse/coronal section planes (bounded to the loaded mesh) change the view of the current mesh. Working copies produced by cluster decimation are stored alongside the archived original so you can switch mesh versions without overwriting source bytes. Exports write a new file — including unmodified archived copies, current STL, measurements/landmarks CSV, metadata JSON, and PDF reports — and do not replace the archived original. Specimen metadata, placed landmarks, measurements, and surface notes can be edited or removed directly in the panel. Named measurements appear only after the landmarks they need have been placed by hand. The app does not invent orbital breadth, nasal height, or any other chord from a single point.

![Laboratory workspace with the schematic warning and export actions](docs/images/laboratory.png)

## Comparative

Comparison starts empty. Add up to four specimens from the menu to open a view; slots can be toggled visible, switched between render modes, manually transformed, or removed. Side by side and overlay are both available, and the cameras can stay synchronized. Alignment is a view matrix. Centroid alignment, Kabsch alignment, and spatially indexed point-to-point ICP compute that matrix. In overlay mode, nearest-point color mapping evaluates distances in the active aligned world coordinates. Saved comparison sessions can be reloaded or deleted. The original file stays archived. A distance from ICP is a nearest-point residual after that temporary fit. It is not a claim that two fossils are homologous or related.

![Comparative workspace before a second specimen is added](docs/images/comparative.png)

## Evolution

The timeline draws each taxon from its stored older and younger bounds directly beneath the aligned geological epoch header. The labels in this session are Late Miocene, Pliocene, and Pleistocene. A bar is a range, not a point date, and the chart is not a family tree. The Phylogeny tab renders all three labeled views (`taxonomic_classification`, `branching_hypothesis`, `alternative_exclusions`) with selectable taxon nodes. Those views are alternatives stored as data. The application does not collapse them into one ancestor-descendant tree.

![Evolution timeline with stored age ranges for the five seeded taxa](docs/images/evolution.png)

## Research

Seed references are bibliographic records. The list marks each one metadata-only. You can enter additional local metadata records, import local PDFs (with offline text extraction and Unicode full-text search), export the reference table as CSV, and add or remove local observation notes. Full text, page images, and a PDF are absent until you import a file yourself. Saving a note or bibliographic entry stores it locally and does not fetch the paper.

![Research library of metadata-only references](docs/images/research.png)

## AI Docent

The docent is attached to the selected specimen and receives the active workspace and viewer state through read-only tools. The default provider in this session is LM Studio at `http://127.0.0.1:1234/v1`. Test connection and List models run only when you ask. Conversations persist in SQLite and can be resumed, cleared, or deleted from the sidebar. If the provider is down, this page reports the error. The museum and the other workspaces keep working. Tool calls are read-only. If a morphometric result has not been stored, the tool says so, and the prompt tells the model not to invent scores, significance, or ancestry.

![AI Docent with LM Studio selected and La Ferrassie 1 attached](docs/images/docent.png)

## Library

The seeded catalog has five records. Four crania have schematic meshes: TM 266-01-060-1, KNM-ER 1813, KNM-ER 3733, and La Ferrassie 1. AL 288-1 (Lucy) is a catalog record with no mesh. The fossil is a partial skeleton and the cranium is fragmentary, so the app does not substitute a complete skull. Specimens can be filtered by search text, type, or user-defined collections, tagged or untagged, and switched between archived original and working-copy meshes. Import copies a GLB, GLTF (including local relative companion buffers, rejecting remote URLs), STL, OBJ, or Draco (`.drc`) file into the application data directory; an optional sidecar JSON can be dropped alongside a mesh or attached during inspection. A later decimation or export does not modify the archived original copy. Reconstruction status on import is the importer’s declaration. The app does not inspect a file and decide that it is an original scan.

![Library catalog, including Lucy with no mesh](docs/images/library.png)

## Settings

Graphics reads what WebGL and the browser actually expose (releasing the probe context immediately): the renderer string, the maximum texture size, `navigator.deviceMemory`, and `navigator.hardwareConcurrency` when those values exist. Video memory is not estimated. Quality presets change the canvas pixel ratio across all 3D workspaces, and viewports render on demand rather than spinning continuously while idle. Screen-space ambient occlusion is not implemented. Studio, raking, and neutral lights are the inspection lighting.

Storage shows the live database path for this operating-system account. Backup copies that database with unique timestamped filenames. Restore verifies `PRAGMA integrity_check` and schema presence before writing a pre-restore safety copy, restoring, and applying any needed migrations. A database that fails to open is quarantined and a fresh one is created; the recovery note is shown here. Custom OpenAI-compatible endpoints can be saved, edited explicitly, or removed; the built-in LM Studio and Ollama entries stay available to reconfigure.

![Settings with the reported WebGL strings, local database path, and AI endpoints](docs/images/settings.png)

## What the bundled collection is

The four generated crania are orientation models for the viewer. Their mesh role is `schematic_illustration`. Measurements taken on them describe the illustration.

Cranial capacities and ages are stored only where a cited source was entered.

| Specimen | Age stored as | Capacity |
| --- | --- | --- |
| TM 266-01-060-1 | 6.8–7.2 Ma | Published estimate 320–380 cm³ (Zollikofer et al. 2005). No specimen estimate. |
| AL 288-1 | 3.18–3.22 Ma | Not stored. No mesh is bundled. |
| KNM-ER 1813 | 1.85–1.95 Ma | Specimen estimate 510 cm³, from the published estimate. |
| KNM-ER 3733 | 1.63–1.78 Ma | Published estimate 848 cm³. |
| La Ferrassie 1 | 0.043–0.07 Ma | Not stored. |

Seed references point at Brunet et al. 2002, Zollikofer et al. 2005, Lebatard et al. 2008, Johanson and Taieb 1976, Leakey 1974, Leakey 1976, and Holloway, Broadfield, and Yuan 2004. They are citations, not the papers.

Meshes are generated by `scripts/generate_schematics.py`. Orientation is +Y up, +Z anterior, +X the specimen’s left, with `scale_mm` 1. Each schematic GLB is a coarse closed surface of about 2,300 vertices. It is not a fossil scan.

## Morphometrics

The Morphometrics workspace runs on landmarks you place and on analyses already stored in SQLite. It does not auto-place landmarks.

- **Provenance.** An imported mesh records the source filename, a checksum, the repository and creator you type, and a reconstruction status you choose. A processed copy points at its parent mesh. The original bytes stay put.
- **Templates.** The bundled cranial template (`template-cranial-fixed`) copies the landmark definitions. Bilateral landmarks are stored as left and right keys. Class defaults to fixed.
- **Missing landmarks.** A landmark that was not placed is missing. Partial Procrustes uses only landmarks present on every selected specimen. Missing coordinates are not estimated and are not filled with a mean.
- **Procrustes.** Partial GPA (`partial-gpa-1`) centers each configuration, divides by centroid size, rotates to the current mean with reflection rejected, and iterates. Centroid size is reported beside the shape distances. Shape distance is the distance after size removal. Two specimens are the minimum. There is no p-value.
- **Shape space.** PCA (`pca-svd-1`) needs a stored GPA and at least three specimens. The scatter is PC1 against PC2. A component selector and slider rebuild the landmark configuration as the mean plus or minus a multiple of the chosen component, limited to three standard deviations. That configuration is labeled as a statistical shape. It is not a fossil and not an ancestor. Samples under five specimens carry a warning. The app does not report a p-value for a small sample.
- **Curves.** Sliding (`curve-tangent-slide-1`) moves a curve or surface semilandmark along a multi-segment curve you pick on the mesh. A fixed landmark is refused. Saving a slide stores the previous coordinates and refreshes the specimen state.
- **Surfaces.** Nearest-point distance (`grid-nearest-1`) samples up to 8,000 points on a grid (2,500 vertices per mesh in the UI). The reported mean, RMS, and maximum are geometric residuals. They are not a biological difference. Signed distance is computed when target vertex normals are present and consistent. A mesh without normals is warned about in inspection.
- **History.** Each run is a row in `morphometric_analyses` and can be reopened in Procrustes, Shape, or Surface views. JSON export writes that stored result. The AI tools read the latest stored row of the requested kind, or they return an explicit “not stored” payload.

There is no thin-plate-spline warp of a fossil mesh. Curve sliding is a tangent projection along the curve you picked, not a full bending-energy slide. Regional segmentation is not a separate mesh partitioner.

## Run

Linux packages used by the webview: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, and a functioning display. Windows needs WebView2 and the MSVC linker. macOS uses WKWebView. This tree has been compiled and smoke-tested on Linux only (`npx tauri build --no-bundle`); Windows and macOS installers have not been produced here. Note that `src-tauri/tauri.conf.json` currently keeps the identifier `lab.hominin.app` to preserve existing local data directories, which Tauri flags as conflicting with macOS `.app` bundle conventions if macOS bundling is enabled later.

```bash
npm install
npm test
npm run build
npm run tauri dev
```

Rust tests and static checks:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

`src-tauri/Cargo.toml` declares its own `[workspace]` so Cargo does not fold this app into a parent workspace. The 37 Rust tests cover centroid size, GPA rotation/scale invariance (including 180°-rotated pairs), missing landmarks that are not imputed, PCA and deformation, multi-segment curve sliding, signed surface distances, spatially indexed ICP, mesh format inspection (GLB/glTF/STL/OBJ/Draco), PDF transliteration/wrapping, path and symlink traversal protection, database corruption quarantine, processed working copies, phylogeny view normalization, and Unicode FTS search. The 17 TypeScript tests cover named measurements, geological timeline scaling, expanding-shell nearest-point distances, world-vs-local mesh sampling, alignment-aware heatmaps, cluster decimation, GPU resource disposal, and graphics preset resolution.

## Data location

SQLite and files live under the operating-system application data directory for `lab.hominin.app`, not a hardcoded path:

- `database/hominin_lab.db`
- `specimens/bundled` and `specimens/imported/<id>/original.*`
- `thumbnails`, `cache`, `annotations`, `research`, `exports`, `ai`, `settings`, `backups`

rusqlite is the only database writer. `tauri-plugin-sql` is registered and is not granted to the webview, so the UI cannot open a second connection. Migrations run at startup: the original schema, then the morphometrics tables (`landmark_templates`, `template_landmarks`, `morphometric_analyses`, `analysis_sessions`) and the mesh-provenance columns.

Meshes are loaded through Tauri’s asset protocol from the application data directory. The webview is not given general filesystem or SQL permissions. The Draco decoder used by the viewer is the local copy in `public/draco/`.

## AI

Default providers are LM Studio at `http://127.0.0.1:1234/v1` and Ollama at `http://127.0.0.1:11434/v1`. The webview may call only those two localhost prefixes. Additional OpenAI-compatible URLs, including LAN and Tailscale addresses, are called from Rust after you save them. The app does not probe providers at startup.

Morphometric tools available to the docent are read-only views of stored rows: landmark configuration, Procrustes result, centroid size, Procrustes distance, PCA scores, explained variance, shape-space position, surface deviation, measurement summary, analysis session, and a comparison of stored morphological features. Procrustes distance is shape after size removal. A deformed PCA shape is not a fossil. Nothing in a tool result is a significance test.

## Graphics

The viewer is real WebGL. It does not invent a video-memory figure, and it does not claim a feature the renderer did not report. Presets are `low`, `balanced`, `high`, and `ultra`. An unknown or automatic preference stays on balanced rather than jumping to the highest pixel ratio.
