import { api } from '../../shared/api/http';
import type {
  DatabaseChoiceInput,
  DatabaseChoiceResponse,
  LoginResponse,
  MeResponse,
  SetupStatusResponse,
} from './types';

export const fetchSetupStatus = (): Promise<SetupStatusResponse> =>
  api<SetupStatusResponse>('/api/v1/auth/setup-status');

/** Probe a database choice without saving it (setup only). */
export const testDatabase = (input: DatabaseChoiceInput): Promise<DatabaseChoiceResponse> =>
  api<DatabaseChoiceResponse>('/api/v1/setup/database/test', {
    method: 'POST',
    body: JSON.stringify(input),
  });

/** Persist the database choice and switch the server to it (setup only). */
export const selectDatabase = (input: DatabaseChoiceInput): Promise<DatabaseChoiceResponse> =>
  api<DatabaseChoiceResponse>('/api/v1/setup/database', {
    method: 'POST',
    body: JSON.stringify(input),
  });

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
