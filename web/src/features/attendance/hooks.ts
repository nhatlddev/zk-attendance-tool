import { keepPreviousData, useMutation, useQuery } from '@tanstack/react-query';
import { exportAttendance, fetchAttendance, fetchMonthly } from './api';
import type { AttendanceFilters } from './types';

export const attendanceKeys = {
  all: ['attendance'] as const,
  list: (filters: AttendanceFilters, page: number, pageSize: number) =>
    [...attendanceKeys.all, 'list', filters, page, pageSize] as const,
  monthly: (month: string) => [...attendanceKeys.all, 'monthly', month] as const,
};

export function useAttendance(filters: AttendanceFilters, page: number, pageSize: number) {
  return useQuery({
    queryKey: attendanceKeys.list(filters, page, pageSize),
    queryFn: () => fetchAttendance(filters, page, pageSize),
    placeholderData: keepPreviousData,
  });
}

export function useMonthly(month: string) {
  return useQuery({
    queryKey: attendanceKeys.monthly(month),
    queryFn: () => fetchMonthly(month),
    placeholderData: keepPreviousData,
  });
}

export function useExportAttendance() {
  return useMutation({
    mutationFn: ({ kind, filters }: { kind: 'csv' | 'xlsx'; filters: AttendanceFilters }) =>
      exportAttendance(kind, filters),
  });
}
