import { api, apiRaw, qs } from '../../shared/api/http';
import { download } from '../../shared/lib/download';
import type { Account, Role } from '../auth/types';
import type { ApiKey, AuditEntry, SystemInfo } from './types';

export const fetchUsers = async (): Promise<Account[]> =>
  (await api<{ users: Account[] }>('/api/v1/users')).users;

export const createUser = (input: {
  username: string;
  password: string;
  role: Role;
}): Promise<unknown> => api('/api/v1/users', { method: 'POST', body: JSON.stringify(input) });

export const deleteUser = (id: number): Promise<unknown> =>
  api(`/api/v1/users/${id}`, { method: 'DELETE' });

export const fetchApiKeys = async (): Promise<ApiKey[]> =>
  (await api<{ api_keys: ApiKey[] }>('/api/v1/api-keys')).api_keys;

export const createApiKey = async (input: { name: string; role: Role }): Promise<string> =>
  (await api<{ key: string }>('/api/v1/api-keys', { method: 'POST', body: JSON.stringify(input) }))
    .key;

export const revokeApiKey = (id: number): Promise<unknown> =>
  api(`/api/v1/api-keys/${id}`, { method: 'DELETE' });

export interface AuditPage {
  entries: AuditEntry[];
  total: number;
}

export const fetchAuditLog = (page: number, pageSize = 50): Promise<AuditPage> =>
  api<AuditPage>(`/api/v1/audit-log${qs({ limit: pageSize, offset: (page - 1) * pageSize })}`);

export const fetchSystemInfo = (): Promise<SystemInfo> =>
  api<SystemInfo>('/api/v1/admin/system');

export const downloadBackup = (): Promise<void> =>
  download('/api/v1/admin/backup', 'zk-attendance-backup.db');

export const restoreBackup = async (file: File): Promise<void> => {
  await apiRaw('/api/v1/admin/restore?confirm=true', {
    method: 'POST',
    headers: { 'Content-Type': 'application/octet-stream' },
    body: file,
  });
};
