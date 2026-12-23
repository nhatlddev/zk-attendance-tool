import { api, qs } from '../../shared/api/http';
import type { Employee } from './types';

export interface EmployeesPage {
  employees: Employee[];
  total: number;
}

export const fetchEmployees = (
  search: string,
  page: number,
  pageSize = 50,
): Promise<EmployeesPage> =>
  api<EmployeesPage>(
    `/api/v1/stored/employees${qs({ search, limit: pageSize, offset: (page - 1) * pageSize })}`,
  );
