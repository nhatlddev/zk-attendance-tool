import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  createApiKey,
  createUser,
  deleteUser,
  downloadBackup,
  fetchApiKeys,
  fetchAuditLog,
  fetchSystemInfo,
  fetchUsers,
  restoreBackup,
  revokeApiKey,
} from './api';

export const adminKeys = {
  all: ['admin'] as const,
  users: () => [...adminKeys.all, 'users'] as const,
  apiKeys: () => [...adminKeys.all, 'api-keys'] as const,
  audit: (page: number, pageSize: number) => [...adminKeys.all, 'audit', page, pageSize] as const,
  system: () => [...adminKeys.all, 'system'] as const,
};

export const useUsers = () => useQuery({ queryKey: adminKeys.users(), queryFn: fetchUsers });
export const useApiKeys = () => useQuery({ queryKey: adminKeys.apiKeys(), queryFn: fetchApiKeys });
export const useAuditLog = (page: number, pageSize: number) =>
  useQuery({
    queryKey: adminKeys.audit(page, pageSize),
    queryFn: () => fetchAuditLog(page, pageSize),
    placeholderData: keepPreviousData,
  });

function useAdminMutation<TArgs, TResult>(
  mutationFn: (args: TArgs) => Promise<TResult>,
  invalidateKey: readonly unknown[],
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: invalidateKey });
      void queryClient.invalidateQueries({ queryKey: [...adminKeys.all, 'audit'] });
    },
  });
}

export const useCreateUser = () => useAdminMutation(createUser, adminKeys.users());
export const useDeleteUser = () => useAdminMutation(deleteUser, adminKeys.users());
export const useCreateApiKey = () => useAdminMutation(createApiKey, adminKeys.apiKeys());
export const useRevokeApiKey = () => useAdminMutation(revokeApiKey, adminKeys.apiKeys());
export const useSystemInfo = () =>
  useQuery({ queryKey: adminKeys.system(), queryFn: fetchSystemInfo, retry: false });

export const useDownloadBackup = () => useMutation({ mutationFn: downloadBackup });
export const useRestoreBackup = () => useMutation({ mutationFn: restoreBackup });
