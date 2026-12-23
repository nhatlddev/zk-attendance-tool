export type Role = 'admin' | 'viewer';

export interface Account {
  id: number;
  username: string;
  role: Role;
  created_at: string;
  disabled: boolean;
}

export interface SetupStatusResponse {
  needs_setup: boolean;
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
