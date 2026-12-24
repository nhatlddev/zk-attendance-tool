export type Role = 'admin' | 'viewer';

export interface Account {
  id: number;
  username: string;
  role: Role;
  created_at: string;
  modified_at: string;
  created_by: string;
  modified_by: string;
  disabled: boolean;
}

export type DatabaseBackend = 'sqlite' | 'postgres';
export type DatabaseSource = 'env' | 'config' | 'default';
export type SslMode = 'disable' | 'prefer' | 'require';

/** Current database selection reported by setup-status. */
export interface DatabaseStatus {
  backend: DatabaseBackend;
  source: DatabaseSource;
  /** True when an env var forces the backend: wizard is read-only. */
  locked: boolean;
}

export interface SetupStatusResponse {
  needs_setup: boolean;
  database?: DatabaseStatus;
}

/**
 * Database choice sent to the setup endpoints. The password is only
 * ever held in form state and this request body — never persisted
 * or logged on the client.
 */
export interface DatabaseChoiceInput {
  backend: DatabaseBackend;
  path?: string;
  host?: string;
  port?: number;
  database?: string;
  username?: string;
  password?: string;
  sslmode?: SslMode;
}

export interface DatabaseChoiceResponse {
  status: string;
  backend: DatabaseBackend;
  /** False when the chosen database already has an admin account. */
  needs_setup: boolean;
  describe: string;
}

export interface LoginResponse {
  token: string;
  user: Account;
}

export interface MeResponse {
  actor: string;
  role: Role;
  user: Account | null;
}
