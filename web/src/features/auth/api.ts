import { api } from '../../shared/api/http';
import type { LoginResponse, MeResponse, SetupStatusResponse } from './types';

export const fetchSetupStatus = (): Promise<SetupStatusResponse> =>
  api<SetupStatusResponse>('/api/v1/auth/setup-status');

export const fetchMe = (): Promise<MeResponse> => api<MeResponse>('/api/v1/auth/me');

const credentials = (username: string, password: string): RequestInit => ({
  method: 'POST',
  body: JSON.stringify({ username, password }),
});

export const loginRequest = (username: string, password: string): Promise<LoginResponse> =>
  api<LoginResponse>('/api/v1/auth/login', credentials(username, password));

export const setupRequest = (username: string, password: string): Promise<LoginResponse> =>
  api<LoginResponse>('/api/v1/auth/setup', credentials(username, password));

export const logoutRequest = (): Promise<unknown> =>
  api('/api/v1/auth/logout', { method: 'POST' });
