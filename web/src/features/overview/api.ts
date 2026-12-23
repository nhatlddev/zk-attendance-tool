import { api } from '../../shared/api/http';
import type { Overview } from './types';

export const fetchOverview = (): Promise<Overview> => api<Overview>('/api/v1/stats/overview');
