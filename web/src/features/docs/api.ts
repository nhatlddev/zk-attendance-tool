import { api } from '../../shared/api/http';

export interface HealthResponse {
  status: string;
  version: string;
}

export const fetchHealth = (): Promise<HealthResponse> => api<HealthResponse>('/health');

export interface TryItRequest {
  method: string;
  path: string;
  body?: unknown;
}

export const runTryIt = ({ method, path, body }: TryItRequest): Promise<unknown> =>
  api(path, { method, body: body === undefined ? undefined : JSON.stringify(body) });
