import { useMutation, useQuery } from '@tanstack/react-query';
import { fetchSetupStatus, selectDatabase, testDatabase } from './api';

export const authKeys = {
  all: ['auth'] as const,
  setupStatus: () => [...authKeys.all, 'setup-status'] as const,
};

/**
 * Setup status for the wizard's database step (current backend,
 * source, env-locked). Fetched while the welcome step is shown so
 * the choice can be preselected without a wait.
 */
export function useSetupStatus() {
  return useQuery({
    queryKey: authKeys.setupStatus(),
    queryFn: fetchSetupStatus,
    retry: false,
    staleTime: 0,
  });
}

/**
 * Database test/select are imperative one-shots: mutations fit.
 * Callers must `reset()` after awaiting so the mutation cache does
 * not retain the submitted password.
 */
export const useTestDatabase = () => useMutation({ mutationFn: testDatabase });
export const useSelectDatabase = () => useMutation({ mutationFn: selectDatabase });
