export type Role = 'admin' | 'viewer';
export interface Account { id: number; username: string; role: Role; created_at: string; disabled: boolean }
export interface SetupStatusResponse { needs_setup: boolean }
export interface LoginResponse { token: string; user: Account }
export interface MeResponse { actor: string; role: Role; user: Account | null }
export interface StoredDevice { ip: string; port: number; name: string | null; model: string | null; serial: string | null; firmware: string | null; users_count: number | null; records_count: number | null; status: string; first_seen: string; last_seen: string; last_sync_at: string | null; last_error: string | null }
export interface StoredRecord { device_ip: string; device_port: number; user_id_on_device: string; user_name: string | null; timestamp: string; status: number; punch: number; source: string; created_at: string }
export interface Overview { devices_total: number; devices_online: number; employees_total: number; punches_today: number; punches_this_month: number; recent_punches: StoredRecord[]; devices: StoredDevice[] }
export interface Employee { device_ip: string; device_port: number; user_id_on_device: string; name: string; privilege: number; updated_at: string }
export interface MonthlyRow { user_id_on_device: string; user_name: string | null; device_ip: string; device_port: number; punch_count: number; days_present: number; first_punch: string; last_punch: string }
export interface ApiKey { id: number; name: string; role: Role; created_at: string; last_used_at: string | null; revoked: boolean }
export interface AuditEntry { id: number; ts: string; actor: string; action: string; detail: string }
export interface Page<T> { count: number; total: number; limit: number; offset: number; [k: string]: unknown; items?: T[] }
export interface StatusEvent { id: number; device_ip: string; device_port: number; status: string; ts: string; detail: string }
export interface SyncResult { ip: string; port: number; ok: boolean; downloaded: number; stored: number; error: string | null }
