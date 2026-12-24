import { useState } from 'react';
import { App, Button, Card, Input, Space, Table, Tooltip } from 'antd';
import {
  ApiOutlined,
  DesktopOutlined,
  DownloadOutlined,
  InfoCircleOutlined,
  RadarChartOutlined,
  ReloadOutlined,
  SyncOutlined,
  ThunderboltOutlined,
} from '@ant-design/icons';
import { useI18n } from '../../i18n';
import PageHeader from '../../shared/components/PageHeader';
import StatusTag from '../../shared/components/StatusTag';
import TimestampText from '../../shared/components/TimestampText';
import { useTablePagination } from '../../shared/lib/pagination';
import { useAuth } from '../auth/AuthContext';
import DeviceDetailsDrawer from './components/DeviceDetailsDrawer';
import { useBackfillDevice, useDevices, useProbeDevice, useScanDevices, useSyncDevices } from './hooks';
import type { StoredDevice } from './types';

export default function DevicesPage({ goLive }: { goLive: (ip: string) => void }) {
  const { t } = useI18n();
  const { me } = useAuth();
  const { message, modal } = App.useApp();
  const admin = me?.role === 'admin';

  // Local UI state only; server data comes from React Query hooks.
  const [range, setRange] = useState('172.16.1.0/24');
  const [detailsDevice, setDetailsDevice] = useState<StoredDevice | null>(null);
  const pagination = useTablePagination(t);

  const devices = useDevices();
  const scan = useScanDevices();
  const probe = useProbeDevice();
  const sync = useSyncDevices();
  const backfill = useBackfillDevice();
  const busy = scan.isPending || probe.isPending || sync.isPending || backfill.isPending;

  const notify = async (run: () => Promise<string>) => {
    try {
      void message.success(await run());
    } catch (error) {
      void message.error((error as Error).message);
    }
  };

  const syncDevices = (target?: { ip: string; port: number }) =>
    notify(async () => {
      const results = await sync.mutateAsync(target);
      return t('syncResult', {
        ok: results.filter((r) => r.ok).length,
        total: results.length,
        stored: results.reduce((sum, r) => sum + r.stored, 0),
      });
    });

  const confirmBackfill = (device: StoredDevice) => {
    modal.confirm({
      title: t('backfillTitle', { device: `${device.ip}:${device.port}` }),
      content: t('backfillConfirm', {
        records: (device.records_count ?? 0).toLocaleString(),
      }),
      okText: t('backfill'),
      cancelText: t('cancel'),
      onOk: () =>
        notify(async () => {
          const result = await backfill.mutateAsync({ ip: device.ip, port: device.port });
          if (!result.ok) throw new Error(result.error ?? t('done'));
          return t('backfillResult', {
            downloaded: result.downloaded,
            stored: result.stored,
          });
        }),
    });
  };

  return (
    <>
      <PageHeader icon={<DesktopOutlined />} title={t('navDevices')} subtitle={t('devicesSub')} />
      <Card>
        <Space direction="vertical" style={{ width: '100%' }} size="middle">
          <Space wrap>
            <Button icon={<ReloadOutlined />} onClick={() => void devices.refetch()}>
              {t('refresh')}
            </Button>
            {admin && (
              <>
                <Input value={range} onChange={(e) => setRange(e.target.value)} style={{ width: 200 }} aria-label={t('scanRange')} />
                <Tooltip title={t('scanHint')}>
                  <Button
                    type="primary"
                    icon={<RadarChartOutlined />}
                    loading={busy}
                    onClick={() => void notify(async () => t('foundDevices', { n: (await scan.mutateAsync(range)).found }))}
                  >
                    {t('scan')}
                  </Button>
                </Tooltip>
                <Tooltip title={t('syncAllHint')}>
                  <Button icon={<SyncOutlined />} loading={busy} onClick={() => void syncDevices()}>
                    {t('syncAll')}
                  </Button>
                </Tooltip>
              </>
            )}
          </Space>
          <Table<StoredDevice>
            rowKey={(r) => `${r.ip}:${r.port}`}
            loading={devices.isPending || busy}
            dataSource={devices.data ?? []}
            pagination={pagination.paginationProps()}
            locale={{ emptyText: t('noData') }}
            scroll={{ x: 1100 }}
            columns={[
              { title: t('colDevice'), render: (_, r) => `${r.ip}:${r.port}` },
              { title: t('colName'), dataIndex: 'name' },
              { title: t('colModel'), dataIndex: 'model' },
              { title: t('colStatus'), render: (_, r) => <StatusTag status={r.status} /> },
              { title: t('colLastSeen'), render: (_, r) => <TimestampText value={r.last_seen} /> },
              { title: t('colLastSync'), render: (_, r) => <TimestampText value={r.last_sync_at} /> },
              { title: t('modifiedBy'), dataIndex: 'modified_by' },
              { title: t('colLastError'), dataIndex: 'last_error', ellipsis: true },
              {
                title: t('colActions'),
                render: (_, r) => (
                  <Space wrap>
                    <Button size="small" icon={<InfoCircleOutlined />} onClick={() => setDetailsDevice(r)}>
                      {t('details')}
                    </Button>
                    {admin && (
                      <Tooltip title={t('probeHint')}>
                        <Button size="small" icon={<ApiOutlined />} onClick={() => void notify(async () => { await probe.mutateAsync(r); return t('done'); })}>
                          {t('probe')}
                        </Button>
                      </Tooltip>
                    )}
                    {admin && (
                      <Tooltip title={t('backfillHint')}>
                        <Button
                          size="small"
                          icon={<DownloadOutlined />}
                          loading={
                            backfill.isPending &&
                            backfill.variables?.ip === r.ip &&
                            backfill.variables?.port === r.port
                          }
                          onClick={() => confirmBackfill(r)}
                        >
                          {t('backfill')}
                        </Button>
                      </Tooltip>
                    )}
                    {admin && (
                      <Tooltip title={t('syncHint')}>
                        <Button size="small" icon={<SyncOutlined />} onClick={() => void syncDevices({ ip: r.ip, port: r.port })}>
                          {t('syncNow')}
                        </Button>
                      </Tooltip>
                    )}
                    <Button size="small" icon={<ThunderboltOutlined />} onClick={() => goLive(r.ip)}>
                      {t('trace')}
                    </Button>
                  </Space>
                ),
              },
            ]}
          />
        </Space>
      </Card>
      <DeviceDetailsDrawer device={detailsDevice} onClose={() => setDetailsDevice(null)} />
    </>
  );
}
