import { lazy } from 'react';

export type Page =
  | 'overview'
  | 'devices'
  | 'live'
  | 'attendance'
  | 'employees'
  | 'admin'
  | 'docs';

export type Route = Page | 'login' | 'setup';

/**
 * Lazy page chunks + idle/hover prefetch registry. Prefetching every
 * chunk while idle is what removed the first-tab-switch flash.
 */
const loaders = {
  login: () => import('../features/auth/LoginPage'),
  setup: () => import('../features/auth/SetupPage'),
  overview: () => import('../features/overview/OverviewPage'),
  devices: () => import('../features/devices/DevicesPage'),
  live: () => import('../features/live/LivePage'),
  attendance: () => import('../features/attendance/AttendancePage'),
  employees: () => import('../features/employees/EmployeesPage'),
  admin: () => import('../features/admin/AdminPage'),
  docs: () => import('../features/docs/DocsPage'),
} as const;

export const LoginPage = lazy(loaders.login);
export const SetupPage = lazy(loaders.setup);
export const OverviewPage = lazy(loaders.overview);
export const DevicesPage = lazy(loaders.devices);
export const LivePage = lazy(loaders.live);
export const AttendancePage = lazy(loaders.attendance);
export const EmployeesPage = lazy(loaders.employees);
export const AdminPage = lazy(loaders.admin);
export const DocsPage = lazy(loaders.docs);

const prefetched = new Set<Route>();

export function prefetchRoute(route: Route): void {
  if (prefetched.has(route)) return;
  prefetched.add(route);
  void loaders[route]().catch(() => prefetched.delete(route));
}

export function prefetchAllRoutes(): void {
  (Object.keys(loaders) as Route[]).forEach(prefetchRoute);
}
