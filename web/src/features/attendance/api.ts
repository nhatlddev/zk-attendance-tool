import { api, qs } from '../../shared/api/http';
import { download } from '../../shared/lib/download';
import type { AttendanceFilters, MonthlyRow, StoredRecord } from './types';

export interface AttendancePage {
  records: StoredRecord[];
  total: number;
}

export const fetchAttendance = (
  filters: AttendanceFilters,
  page: number,
  pageSize = 50,
): Promise<AttendancePage> =>
  api<AttendancePage>(
    `/api/v1/stored/attendance${qs({ ...filters, limit: pageSize, offset: (page - 1) * pageSize })}`,
  );

export const fetchMonthly = async (month: string): Promise<MonthlyRow[]> =>
  (await api<{ rows: MonthlyRow[] }>(`/api/v1/reports/monthly${qs({ month })}`)).rows;

export const exportAttendance = (kind: 'csv' | 'xlsx', filters: AttendanceFilters): Promise<void> =>
  download(`/api/v1/export/attendance.${kind}${qs({ ...filters })}`, `attendance.${kind}`);
