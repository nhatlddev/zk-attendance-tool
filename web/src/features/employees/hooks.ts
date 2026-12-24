import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { fetchEmployees } from './api';

export const employeeKeys = {
  all: ['employees'] as const,
  list: (search: string, page: number, pageSize: number) =>
    [...employeeKeys.all, 'list', search, page, pageSize] as const,
};

export function useEmployees(search: string, page: number, pageSize: number) {
  return useQuery({
    queryKey: employeeKeys.list(search, page, pageSize),
    queryFn: () => fetchEmployees(search, page, pageSize),
    placeholderData: keepPreviousData,
  });
}
