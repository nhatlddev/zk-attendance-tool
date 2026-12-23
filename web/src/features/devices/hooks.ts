import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { overviewKeys } from '../overview/hooks';
import { fetchDevices, fetchStatusHistory, probeDevice, scanDevices, syncDevices } from './api';
import type { StoredDevice } from './types';

export const deviceKeys = {
  all: ['devices'] as const,
  list: () => [...deviceKeys.all, 'list'] as const,
  history: (ip: string, port: number) => [...deviceKeys.all, 'history', ip, port] as const,
};

export function useDevices() {
  return useQuery({ queryKey: deviceKeys.list(), queryFn: fetchDevices });
}

/** Device mutations change stored devices and overview stats. */
function useDeviceMutation<TArgs, TResult>(mutationFn: (args: TArgs) => Promise<TResult>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: deviceKeys.all });
      void queryClient.invalidateQueries({ queryKey: overviewKeys.all });
    },
  });
}

export const useScanDevices = () => useDeviceMutation((range: string) => scanDevices(range));
export const useProbeDevice = () =>
  useDeviceMutation((device: StoredDevice) => probeDevice({ ip: device.ip, port: device.port }));
export const useSyncDevices = () =>
  useDeviceMutation((target?: { ip: string; port: number }) => syncDevices(target));

export function useStatusHistory(device: StoredDevice | null) {
  return useQuery({
    queryKey: deviceKeys.history(device?.ip ?? '', device?.port ?? 0),
    queryFn: () => fetchStatusHistory(device as StoredDevice),
    enabled: device !== null,
  });
}
