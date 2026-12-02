PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS taxa (
  id TEXT PRIMARY KEY,
  scientific_name TEXT NOT NULL,
  common_name TEXT,
  rank TEXT NOT NULL,
  parent_id TEXT REFERENCES taxa(id),
  distribution TEXT,
  description TEXT,
  uncertainty_notes TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS specimens (
  id TEXT PRIMARY KEY,
  taxon_id TEXT REFERENCES taxa(id),
  taxon TEXT NOT NULL,
  common_name TEXT,
  specimen_code TEXT,
  specimen_type TEXT NOT NULL,
  age_min_ma REAL,
  age_max_ma REAL,
  age_basis TEXT NOT NULL,
  age_notes TEXT,
  cranial_capacity_min REAL,
  cranial_capacity_max REAL,
  cranial_capacity_specimen REAL,
  cranial_capacity_basis TEXT NOT NULL,
  cranial_capacity_notes TEXT,
  discovery_location TEXT,
  discovery_region TEXT,
  discovery_country TEXT,
  discovery_year INTEGER,
  discoverer TEXT,
  clade TEXT,
  phylogeny_json TEXT NOT NULL DEFAULT '{}',
  certainty_notes TEXT,
  morphology_json TEXT NOT NULL,
  license_json TEXT NOT NULL,
  provenance_json TEXT NOT NULL,
  bundled INTEGER NOT NULL DEFAULT 0,
  favorite INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS specimen_meshes (
  id TEXT PRIMARY KEY,
  specimen_id TEXT NOT NULL REFERENCES specimens(id) ON DELETE CASCADE,
  label TEXT NOT NULL,
  relative_path TEXT NOT NULL,
  format TEXT NOT NULL,
  role TEXT NOT NULL,
  scale_mm REAL NOT NULL DEFAULT 1,
  vertex_count INTEGER,
  face_count INTEGER,
  bbox_json TEXT,
  orientation_notes TEXT,
  sha256 TEXT,
  active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS landmark_definitions (
  name TEXT PRIMARY KEY,
  region TEXT NOT NULL,
  bilateral INTEGER NOT NULL,
  description TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS anatomical_landmarks (
  id TEXT PRIMARY KEY,
  specimen_id TEXT NOT NULL REFERENCES specimens(id) ON DELETE CASCADE,
  mesh_id TEXT REFERENCES specimen_meshes(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  side TEXT NOT NULL DEFAULT 'midline',
  x REAL,
  y REAL,
  z REAL,
  description TEXT,
  placement_method TEXT NOT NULL,
  confidence TEXT,
  reference_note TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (specimen_id, name, side)
);

CREATE TABLE IF NOT EXISTS measurements (
  id TEXT PRIMARY KEY,
  specimen_id TEXT NOT NULL REFERENCES specimens(id) ON DELETE CASCADE,
  comparison_id TEXT,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  value REAL,
  unit TEXT NOT NULL,
  points_json TEXT NOT NULL,
  basis TEXT NOT NULL,
  notes TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS phylogenetic_relationships (
  id TEXT PRIMARY KEY,
  hypothesis_set TEXT NOT NULL,
  source_taxon_id TEXT NOT NULL REFERENCES taxa(id),
  target_taxon_id TEXT NOT NULL REFERENCES taxa(id),
  relationship_type TEXT NOT NULL,
  confidence TEXT NOT NULL,
  notes TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS phylogeny_views (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  disclaimer TEXT NOT NULL,
  layout_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS geological_periods (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  min_ma REAL NOT NULL,
  max_ma REAL NOT NULL,
  parent_id TEXT REFERENCES geological_periods(id)
);

CREATE TABLE IF NOT EXISTS geological_ranges (
  id TEXT PRIMARY KEY,
  taxon_id TEXT NOT NULL REFERENCES taxa(id) ON DELETE CASCADE,
  min_ma REAL,
  max_ma REAL,
  basis TEXT NOT NULL,
  notes TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reference_docs (
  id TEXT PRIMARY KEY,
  doc_type TEXT NOT NULL,
  title TEXT NOT NULL,
  authors TEXT,
  year INTEGER,
  venue TEXT,
  doi TEXT,
  url TEXT,
  abstract TEXT,
  citation TEXT,
  local_path TEXT,
  full_text TEXT,
  reliability_notes TEXT NOT NULL,
  text_status TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reference_links (
  id TEXT PRIMARY KEY,
  reference_id TEXT NOT NULL REFERENCES reference_docs(id) ON DELETE CASCADE,
  specimen_id TEXT REFERENCES specimens(id) ON DELETE CASCADE,
  taxon_id TEXT REFERENCES taxa(id) ON DELETE CASCADE
);

CREATE VIRTUAL TABLE IF NOT EXISTS reference_fts USING fts5(
  reference_id UNINDEXED,
  title,
  authors,
  abstract,
  body
);

CREATE TABLE IF NOT EXISTS annotations (
  id TEXT PRIMARY KEY,
  specimen_id TEXT REFERENCES specimens(id) ON DELETE CASCADE,
  mesh_id TEXT REFERENCES specimen_meshes(id) ON DELETE SET NULL,
  comparison_id TEXT,
  kind TEXT NOT NULL,
  title TEXT,
  body TEXT NOT NULL,
  position_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS collections (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  description TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS collection_items (
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  specimen_id TEXT NOT NULL REFERENCES specimens(id) ON DELETE CASCADE,
  PRIMARY KEY (collection_id, specimen_id)
);

CREATE TABLE IF NOT EXISTS specimen_tags (
  specimen_id TEXT NOT NULL REFERENCES specimens(id) ON DELETE CASCADE,
  tag TEXT NOT NULL,
  PRIMARY KEY (specimen_id, tag)
);

CREATE TABLE IF NOT EXISTS import_history (
  id TEXT PRIMARY KEY,
  source_name TEXT NOT NULL,
  specimen_id TEXT,
  status TEXT NOT NULL,
  message TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_providers (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  base_url TEXT NOT NULL,
  model TEXT,
  temperature REAL NOT NULL DEFAULT 0.2,
  context_window INTEGER,
  timeout_ms INTEGER NOT NULL DEFAULT 60000,
  enabled INTEGER NOT NULL DEFAULT 1,
  last_checked TEXT,
  last_ok INTEGER,
  last_error TEXT,
  capabilities_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_conversations (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  provider_id TEXT,
  model TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_messages (
  id TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES ai_conversations(id) ON DELETE CASCADE,
  role TEXT NOT NULL,
  content TEXT NOT NULL,
  tool_name TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_settings (
  key TEXT PRIMARY KEY,
  value_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS comparison_sessions (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS recent_specimens (
  specimen_id TEXT PRIMARY KEY REFERENCES specimens(id) ON DELETE CASCADE,
  viewed_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_specimens_taxon ON specimens(taxon);
CREATE INDEX IF NOT EXISTS idx_meshes_specimen ON specimen_meshes(specimen_id);
CREATE INDEX IF NOT EXISTS idx_landmarks_specimen ON anatomical_landmarks(specimen_id);
CREATE INDEX IF NOT EXISTS idx_measurements_specimen ON measurements(specimen_id);
CREATE INDEX IF NOT EXISTS idx_annotations_specimen ON annotations(specimen_id);
CREATE INDEX IF NOT EXISTS idx_relationships_set ON phylogenetic_relationships(hypothesis_set);
CREATE INDEX IF NOT EXISTS idx_messages_conv ON ai_messages(conversation_id);
CREATE INDEX IF NOT EXISTS idx_meshes_sha ON specimen_meshes(sha256);
