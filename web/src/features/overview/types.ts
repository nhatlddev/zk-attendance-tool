import type { StoredRecord } from '../attendance/types';
import type { StoredDevice } from '../devices/types';

export interface Overview {
  devices_total: number;
  devices_online: number;
  employees_total: number;
  punches_today: number;
  punches_this_month: number;
  recent_punches: StoredRecord[];
  devices: StoredDevice[];
}
