import { useMutation, useQuery } from '@tanstack/react-query';
import { fetchHealth, runTryIt, type TryItRequest } from './api';

export const docsKeys = {
  all: ['docs'] as const,
  health: (actor: string, apiKey: string) => [...docsKeys.all, 'health', actor, apiKey] as const,
};

/** Health rechecks whenever the signed-in actor or API key changes. */
export function useHealth(actor: string, apiKey: string) {
  return useQuery({
    queryKey: docsKeys.health(actor, apiKey),
    queryFn: fetchHealth,
    retry: false,
    staleTime: 0,
  });
}

/** Try-it panels are imperative by nature: a mutation fits. */
export function useTryIt() {
  return useMutation({ mutationFn: (request: TryItRequest) => runTryIt(request) });
}
