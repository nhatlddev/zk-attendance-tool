import { useCallback, useEffect, useState } from 'react';
import { Button, Card, Input, Modal, Space, Table, Typography, App } from 'antd';
import { ApiOutlined, DesktopOutlined, HistoryOutlined, RadarChartOutlined, ReloadOutlined, SyncOutlined, ThunderboltOutlined } from '@ant-design/icons';
import PageHeader from '../components/PageHeader';
import { api, qs } from '../api/client'; import type { StatusEvent, StoredDevice, SyncResult } from '../api/types';
import { useI18n } from '../i18n'; import { useAuth } from '../auth/AuthContext'; import StatusTag from '../components/StatusTag';
export default function Devices({ goLive }: { goLive: (ip: string) => void }) {
  const { t } = useI18n(); const { me } = useAuth(); const { message } = App.useApp(); const admin = me?.role === 'admin';
  const [rows, setRows] = useState<StoredDevice[]>([]); const [loading, setLoading] = useState(false); const [range, setRange] = useState('172.16.1.0/24');
  const [history, setHistory] = useState<StatusEvent[] | null>(null);
  const load = useCallback(async () => { setLoading(true); try { setRows((await api<{ devices: StoredDevice[] }>('/api/v1/stored/devices')).devices); } finally { setLoading(false); } }, []);
  useEffect(() => { void load(); }, [load]);
  const act = async (fn: () => Promise<string>) => { setLoading(true); try { void message.success(await fn()); await load(); } catch (e) { void message.error((e as Error).message); } finally { setLoading(false); } };
  const scan = () => act(async () => { const d = await api<{ found: number }>(`/api/v1/devices${qs({ range })}`); return t('foundDevices', { n: d.found }); });
  const sync = (body?: object) => act(async () => { const d = await api<{ results: SyncResult[] }>('/api/v1/devices/sync', { method: 'POST', body: JSON.stringify(body ?? {}) });
    return t('syncResult', { ok: d.results.filter((r) => r.ok).length, total: d.results.length, stored: d.results.reduce((s, r) => s + r.stored, 0) }); });
  const probe = (r: StoredDevice) => act(async () => { await api('/api/v1/devices/probe', { method: 'POST', body: JSON.stringify({ ip: r.ip, port: r.port }) }); return t('done'); });
  const showHistory = async (r: StoredDevice) => { const d = await api<{ events: StatusEvent[] }>(`/api/v1/stored/devices/${r.ip}/status-history${qs({ port: r.port, limit: 50 })}`); setHistory(d.events); };
  return <><PageHeader icon={<DesktopOutlined />} title={t('navDevices')} subtitle={t('devicesSub')} /><Card><Space direction="vertical" style={{ width: '100%' }} size="middle">
    <Space wrap>
      <Button icon={<ReloadOutlined />} onClick={() => void load()}>{t('refresh')}</Button>
      {admin && <><Input value={range} onChange={(e) => setRange(e.target.value)} style={{ width: 200 }} aria-label={t('scanRange')} />
        <Button type="primary" icon={<RadarChartOutlined />} loading={loading} onClick={() => void scan()}>{t('scan')}</Button>
        <Button icon={<SyncOutlined />} loading={loading} onClick={() => void sync()}>{t('syncAll')}</Button></>}
    </Space>
    <Table rowKey={(r) => `${r.ip}:${r.port}`} loading={loading} dataSource={rows} pagination={false} locale={{ emptyText: t('noData') }} scroll={{ x: 1000 }}
      columns={[
        { title: t('colDevice'), render: (_: unknown, r: StoredDevice) => `${r.ip}:${r.port}` },
        { title: t('colName'), dataIndex: 'name' }, { title: t('colModel'), dataIndex: 'model' },
        { title: t('colStatus'), render: (_: unknown, r: StoredDevice) => <StatusTag status={r.status} /> },
        { title: t('colLastSeen'), dataIndex: 'last_seen' }, { title: t('colLastSync'), dataIndex: 'last_sync_at' },
        { title: t('colLastError'), dataIndex: 'last_error', ellipsis: true },
        { title: t('colActions'), render: (_: unknown, r: StoredDevice) => <Space>
          {admin && <Button size="small" icon={<ApiOutlined />} onClick={() => void probe(r)}>{t('probe')}</Button>}
          {admin && <Button size="small" icon={<SyncOutlined />} onClick={() => void sync({ ip: r.ip, port: r.port })}>{t('syncNow')}</Button>}
          <Button size="small" icon={<ThunderboltOutlined />} onClick={() => goLive(r.ip)}>{t('trace')}</Button>
          <Button size="small" icon={<HistoryOutlined />} onClick={() => void showHistory(r)}>{t('history')}</Button></Space> },
      ]} />
    <Modal open={history !== null} onCancel={() => setHistory(null)} footer={null} title={t('history')} width={720}>
      <Table rowKey="id" dataSource={history ?? []} pagination={false} size="small" columns={[
        { title: t('colTime'), dataIndex: 'ts' }, { title: t('colStatus'), render: (_: unknown, r: StatusEvent) => <StatusTag status={r.status} /> },
        { title: t('colDetail'), dataIndex: 'detail' }]} />
      {!history?.length && <Typography.Text type="secondary">{t('noData')}</Typography.Text>}
    </Modal>
  </Space></Card></>;
}
