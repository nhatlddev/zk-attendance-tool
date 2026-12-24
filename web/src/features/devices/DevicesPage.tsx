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
import { ApiError } from '../../shared/api/http';
import JobProgress from '../../shared/components/JobProgress';
import PageHeader from '../../shared/components/PageHeader';
import StatusTag from '../../shared/components/StatusTag';
import TimestampText from '../../shared/components/TimestampText';
import type { Job, JobKind } from '../../shared/lib/job';
import { useTablePagination } from '../../shared/lib/pagination';
import { useAuth } from '../auth/AuthContext';
import { startBackfillJob, startProbeJob, startScanJob, startSyncJob } from './api';
import DeviceDetailsDrawer from './components/DeviceDetailsDrawer';
import { useDevices, useJobRunner } from './hooks';
import type { DeviceTarget, ScanJobResult, StoredDevice, SyncJobResult, SyncResult } from './types';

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

  // Scan/probe/sync/backfill run as background jobs with a progress
  // panel; the same result toasts as the old synchronous flow fire
  // when the job settles.
  const runner = useJobRunner({
    onDone: (job) => {
      if (job.kind === 'scan') {
        const result = job.result as ScanJobResult | null;
        void message.success(t('foundDevices', { n: result?.found ?? 0 }));
      } else if (job.kind === 'sync') {
        const results = (job.result as SyncJobResult | null)?.results ?? [];
        void message.success(
          t('syncResult', {
            ok: results.filter((r) => r.ok).length,
            total: results.length,
            stored: results.reduce((sum, r) => sum + r.stored, 0),
          }),
        );
      } else if (job.kind === 'backfill') {
        const result = job.result as SyncResult | null;
        if (result && !result.ok) {
          void message.error(result.error ?? t('error'));
        } else {
          void message.success(
            t('backfillResult', {
              downloaded: result?.downloaded ?? 0,
              stored: result?.stored ?? 0,
            }),
          );
        }
      } else {
        void message.success(t('done'));
      }
    },
    onFailed: (job) => {
      void message.error(job.error ?? job.message ?? t('error'));
    },
    onPollError: (error) => {
      void message.error(error.message);
    },
  });
  const { busy } = runner;
  const runningJob = runner.running ? runner.job : null;

  const startJob = async (starter: () => Promise<Job>) => {
    try {
      await runner.start(starter);
    } catch (error) {
      // 409 = this device already has a sync/backfill job running.
      if (error instanceof ApiError && error.status === 409) {
        void message.warning(t('jobConflict'));
      } else {
        void message.error((error as Error).message);
      }
    }
  };

  const isRunning = (kind: JobKind, target?: DeviceTarget) =>
    runningJob?.kind === kind &&
    (target === undefined ||
      (runningJob.device?.ip === target.ip && runningJob.device?.port === target.port));

  const confirmBackfill = (device: StoredDevice) => {
    modal.confirm({
      title: t('backfillTitle', { device: `${device.ip}:${device.port}` }),
      content: t('backfillConfirm', {
        records: (device.records_count ?? 0).toLocaleString(),
      }),
      okText: t('backfill'),
      cancelText: t('cancel'),
      onOk: () => startJob(() => startBackfillJob({ ip: device.ip, port: device.port })),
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
                <Input value={range} onChange={(e) => setRange(e.target.value)} style={{ width: 200 }} aria-label={t('scanRange')} disabled={busy} />
                <Tooltip title={t('scanHint')}>
                  <Button
                    type="primary"
                    icon={<RadarChartOutlined />}
                    loading={isRunning('scan')}
                    disabled={busy}
                    onClick={() => void startJob(() => startScanJob(range))}
                  >
                    {t('scan')}
                  </Button>
                </Tooltip>
                <Tooltip title={t('syncAllHint')}>
                  <Button
                    icon={<SyncOutlined />}
                    loading={isRunning('sync') && runningJob?.device === null}
                    disabled={busy}
                    onClick={() => void startJob(() => startSyncJob())}
                  >
                    {t('syncAll')}
                  </Button>
                </Tooltip>
              </>
            )}
          </Space>
          {runner.job && <JobProgress job={runner.job} />}
          <Table<StoredDevice>
            rowKey={(r) => `${r.ip}:${r.port}`}
            loading={devices.isPending}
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
                        <Button
                          size="small"
                          icon={<ApiOutlined />}
                          loading={isRunning('probe', r)}
                          disabled={busy}
                          onClick={() => void startJob(() => startProbeJob({ ip: r.ip, port: r.port }))}
                        >
                          {t('probe')}
                        </Button>
                      </Tooltip>
                    )}
                    {admin && (
                      <Tooltip title={t('backfillHint')}>
                        <Button
                          size="small"
                          icon={<DownloadOutlined />}
                          loading={isRunning('backfill', r)}
                          disabled={busy}
                          onClick={() => confirmBackfill(r)}
                        >
                          {t('backfill')}
                        </Button>
                      </Tooltip>
                    )}
                    {admin && (
                      <Tooltip title={t('syncHint')}>
                        <Button
                          size="small"
                          icon={<SyncOutlined />}
                          loading={isRunning('sync', r)}
                          disabled={busy}
                          onClick={() => void startJob(() => startSyncJob({ ip: r.ip, port: r.port }))}
                        >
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
