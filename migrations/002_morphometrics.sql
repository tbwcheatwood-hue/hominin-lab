ALTER TABLE specimen_meshes ADD COLUMN source_filename TEXT;
ALTER TABLE specimen_meshes ADD COLUMN reconstruction_status TEXT NOT NULL DEFAULT 'unspecified';
ALTER TABLE specimen_meshes ADD COLUMN parent_mesh_id TEXT;
ALTER TABLE specimen_meshes ADD COLUMN processing_json TEXT NOT NULL DEFAULT '{}';

ALTER TABLE anatomical_landmarks ADD COLUMN landmark_class TEXT NOT NULL DEFAULT 'fixed';
ALTER TABLE anatomical_landmarks ADD COLUMN template_key TEXT;
ALTER TABLE anatomical_landmarks ADD COLUMN frame TEXT NOT NULL DEFAULT 'specimen_mesh';

UPDATE specimen_meshes
SET reconstruction_status = 'schematic_illustration'
WHERE role = 'schematic_illustration';

CREATE TABLE IF NOT EXISTS landmark_templates (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  version INTEGER NOT NULL,
  notes TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS template_landmarks (
  id TEXT PRIMARY KEY,
  template_id TEXT NOT NULL REFERENCES landmark_templates(id) ON DELETE CASCADE,
  landmark_key TEXT NOT NULL,
  name TEXT NOT NULL,
  side TEXT NOT NULL,
  class TEXT NOT NULL,
  required INTEGER NOT NULL,
  description TEXT,
  UNIQUE (template_id, landmark_key)
);

CREATE TABLE IF NOT EXISTS morphometric_analyses (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT NOT NULL,
  parameters_json TEXT NOT NULL,
  result_json TEXT NOT NULL,
  specimen_ids_json TEXT NOT NULL,
  algorithm TEXT NOT NULL,
  sample_size INTEGER NOT NULL,
  warning TEXT,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_analyses_kind ON morphometric_analyses(kind, created_at);

CREATE TABLE IF NOT EXISTS analysis_sessions (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
