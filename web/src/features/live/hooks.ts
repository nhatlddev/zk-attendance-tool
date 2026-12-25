import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { fetchAutoLiveStatus, updateAutoLive } from './api';

export const liveKeys = {
  all: ['live'] as const,
  auto: () => [...liveKeys.all, 'auto'] as const,
};

export const useAutoLiveStatus = () =>
  useQuery({
    queryKey: liveKeys.auto(),
    queryFn: fetchAutoLiveStatus,
    refetchInterval: 10_000,
  });

export const useSetAutoLive = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: updateAutoLive,
    onSuccess: (data) => {
      queryClient.setQueryData(liveKeys.auto(), data);
    },
  });
};
