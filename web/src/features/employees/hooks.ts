import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { fetchEmployees } from './api';

export const employeeKeys = {
  all: ['employees'] as const,
  list: (search: string, page: number) => [...employeeKeys.all, 'list', search, page] as const,
};

export function useEmployees(search: string, page: number) {
  return useQuery({
    queryKey: employeeKeys.list(search, page),
    queryFn: () => fetchEmployees(search, page),
    placeholderData: keepPreviousData,
  });
}
