import { QueryClient } from '@tanstack/react-query';
import { ApiError } from '../shared/api/http';

/**
 * Server-state cache. Defaults tuned for a LAN appliance:
 * data is fresh for 30s, 4xx errors are never retried (they will
 * not fix themselves), transient failures retry twice, and
 * refetch-on-focus keeps device status honest when returning
 * to the tab.
 */
export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        gcTime: 5 * 60_000,
        retry: (failureCount, error) =>
          !(error instanceof ApiError && error.isClientError) && failureCount < 2,
        refetchOnWindowFocus: true,
      },
      mutations: { retry: false },
    },
  });
}
