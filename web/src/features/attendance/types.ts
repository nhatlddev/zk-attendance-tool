export interface StoredRecord {
  device_ip: string;
  device_port: number;
  user_id_on_device: string;
  user_name: string | null;
  timestamp: string;
  status: number;
  punch: number;
  source: string;
  created_at: string;
  modified_at: string;
  created_by: string;
  modified_by: string;
}

export interface MonthlyDay {
  date: string;
  first_punch: string;
  last_punch: string;
  punch_count: number;
}

export interface MonthlyRow {
  user_id_on_device: string;
  user_name: string | null;
  punch_count: number;
  days_present: number;
  first_punch: string;
  last_punch: string;
  days: MonthlyDay[];
}

export interface AttendanceFilters {
  from: string;
  to: string;
  ip?: string;
  search: string;
}
