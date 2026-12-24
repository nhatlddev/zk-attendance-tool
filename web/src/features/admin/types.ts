import type { DatabaseBackend, DatabaseSource, Role } from '../auth/types';

/** GET /api/v1/admin/system: version + active database backend. */
export interface SystemInfo {
  version: string;
  database_backend: DatabaseBackend;
  database_source: DatabaseSource;
  schema_version: number;
}

export interface ApiKey {
  id: number;
  name: string;
  role: Role;
  created_at: string;
  modified_at: string;
  created_by: string;
  modified_by: string;
  last_used_at: string | null;
  revoked: boolean;
}

export interface AuditEntry {
  id: number;
  ts: string;
  actor: string;
  action: string;
  detail: string;
  created_at: string;
  modified_at: string;
  created_by: string;
  modified_by: string;
}
