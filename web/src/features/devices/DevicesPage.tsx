import { useState } from 'react';
import { App, Button, Card, Input, Modal, Space, Table, Typography } from 'antd';
import {
  ApiOutlined,
  DesktopOutlined,
  HistoryOutlined,
  RadarChartOutlined,
  ReloadOutlined,
  SyncOutlined,
  ThunderboltOutlined,
} from '@ant-design/icons';
import { useI18n } from '../../i18n';
import PageHeader from '../../shared/components/PageHeader';
import StatusTag from '../../shared/components/StatusTag';
import { useAuth } from '../auth/AuthContext';
import { useDevices, useProbeDevice, useScanDevices, useStatusHistory, useSyncDevices } from './hooks';
import type { StatusEvent, StoredDevice } from './types';

export default function DevicesPage({ goLive }: { goLive: (ip: string) => void }) {
  const { t } = useI18n();
  const { me } = useAuth();
  const { message } = App.useApp();
  const admin = me?.role === 'admin';

  // Local UI state only; server data comes from React Query hooks.
  const [range, setRange] = useState('172.16.1.0/24');
  const [historyDevice, setHistoryDevice] = useState<StoredDevice | null>(null);

  const devices = useDevices();
  const history = useStatusHistory(historyDevice);
  const scan = useScanDevices();
  const probe = useProbeDevice();
  const sync = useSyncDevices();
  const busy = scan.isPending || probe.isPending || sync.isPending;

  const notify = async (run: () => Promise<string>) => {
    try {
      void message.success(await run());
    } catch (error) {
      void message.error((error as Error).message);
    }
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
                <Button
                  type="primary"
                  icon={<RadarChartOutlined />}
                  loading={busy}
                  onClick={() => void notify(async () => t('foundDevices', { n: (await scan.mutateAsync(range)).found }))}
                >
                  {t('scan')}
                </Button>
                <Button
                  icon={<SyncOutlined />}
                  loading={busy}
                  onClick={() =>
                    void notify(async () => {
                      const results = await sync.mutateAsync(undefined);
                      return t('syncResult', {
                        ok: results.filter((r) => r.ok).length,
                        total: results.length,
                        stored: results.reduce((sum, r) => sum + r.stored, 0),
                      });
                    })
                  }
                >
                  {t('syncAll')}
                </Button>
              </>
            )}
          </Space>
          <Table<StoredDevice>
            rowKey={(r) => `${r.ip}:${r.port}`}
            loading={devices.isPending || busy}
            dataSource={devices.data ?? []}
            pagination={false}
            locale={{ emptyText: t('noData') }}
            scroll={{ x: 1000 }}
            columns={[
              { title: t('colDevice'), render: (_, r) => `${r.ip}:${r.port}` },
              { title: t('colName'), dataIndex: 'name' },
              { title: t('colModel'), dataIndex: 'model' },
              { title: t('colStatus'), render: (_, r) => <StatusTag status={r.status} /> },
              { title: t('colLastSeen'), dataIndex: 'last_seen' },
              { title: t('colLastSync'), dataIndex: 'last_sync_at' },
              { title: t('modifiedBy'), dataIndex: 'modified_by' },
              { title: t('colLastError'), dataIndex: 'last_error', ellipsis: true },
              {
                title: t('colActions'),
                render: (_, r) => (
                  <Space>
                    {admin && (
                      <Button size="small" icon={<ApiOutlined />} onClick={() => void notify(async () => { await probe.mutateAsync(r); return t('done'); })}>
                        {t('probe')}
                      </Button>
                    )}
                    {admin && (
                      <Button
                        size="small"
                        icon={<SyncOutlined />}
                        onClick={() =>
                          void notify(async () => {
                            const results = await sync.mutateAsync({ ip: r.ip, port: r.port });
                            return t('syncResult', {
                              ok: results.filter((x) => x.ok).length,
                              total: results.length,
                              stored: results.reduce((sum, x) => sum + x.stored, 0),
                            });
                          })
                        }
                      >
                        {t('syncNow')}
                      </Button>
                    )}
                    <Button size="small" icon={<ThunderboltOutlined />} onClick={() => goLive(r.ip)}>
                      {t('trace')}
                    </Button>
                    <Button size="small" icon={<HistoryOutlined />} onClick={() => setHistoryDevice(r)}>
                      {t('history')}
                    </Button>
                  </Space>
                ),
              },
            ]}
          />
          <Modal
            open={historyDevice !== null}
            onCancel={() => setHistoryDevice(null)}
            footer={null}
            title={t('history')}
            width={720}
          >
            <Table<StatusEvent>
              rowKey="id"
              dataSource={history.data ?? []}
              loading={history.isPending}
              pagination={false}
              size="small"
              columns={[
                { title: t('colTime'), dataIndex: 'ts' },
                { title: t('colStatus'), render: (_, r) => <StatusTag status={r.status} /> },
                { title: t('colDetail'), dataIndex: 'detail' },
              ]}
            />
            {!history.isPending && !history.data?.length && (
              <Typography.Text type="secondary">{t('noData')}</Typography.Text>
            )}
          </Modal>
        </Space>
      </Card>
    </>
  );
}
