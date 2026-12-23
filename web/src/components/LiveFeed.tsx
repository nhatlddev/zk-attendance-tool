import { useEffect, useRef, useState } from 'react';
import { Badge, Button, Card, Input, InputNumber, List, Select, Space, Typography, App } from 'antd';
import { DesktopOutlined, PlayCircleOutlined, StopOutlined, ThunderboltOutlined } from '@ant-design/icons';
import PageHeader from './PageHeader';
import { api, authHeaders, qs } from '../api/client'; import type { StoredDevice } from '../api/types'; import { useI18n } from '../i18n';
interface Ev { kind: string; text: string }
export default function LiveFeed({ initialIp = '', embedded = false }: { initialIp?: string; embedded?: boolean }) {
  const { t } = useI18n(); const { message } = App.useApp();
  const [devices, setDevices] = useState<StoredDevice[]>([]); const [ip, setIp] = useState(initialIp);
  const [port, setPort] = useState(4370); const [state, setState] = useState('liveIdle'); const [events, setEvents] = useState<Ev[]>([]);
  const abort = useRef<AbortController | null>(null);
  useEffect(() => { api<{ devices: StoredDevice[] }>('/api/v1/stored/devices').then((d) => setDevices(d.devices)).catch(() => undefined); return () => abort.current?.abort(); }, []);
  const stop = () => { abort.current?.abort(); abort.current = null; setState('liveStopped'); };
  const start = async () => {
    if (!ip) return; stop(); const ctrl = new AbortController(); abort.current = ctrl; setEvents([]); setState('liveConnecting');
    try {
      const res = await fetch(`/api/v1/live${qs({ ip, port })}`, { headers: authHeaders(), signal: ctrl.signal });
      if (!res.ok || !res.body) throw new Error((await res.json().catch(() => null))?.error || res.statusText);
      const reader = res.body.getReader(); const dec = new TextDecoder(); let buf = '';
      for (;;) { const { done, value } = await reader.read(); if (done) break; buf += dec.decode(value, { stream: true });
        const parts = buf.split('\n\n'); buf = parts.pop() || '';
        for (const part of parts) { const ev = /^event: (.+)$/m.exec(part)?.[1] || 'message'; const data = /^data: (.+)$/m.exec(part)?.[1]; if (!data) continue;
          try { const d = JSON.parse(data) as Record<string, unknown>;
            if (ev === 'state') setState(d.state === 'active' ? 'liveActive' : d.state === 'reconnecting' ? 'liveReconnecting' : d.state === 'stopped' ? 'liveStopped' : 'liveConnecting');
            setEvents((prev) => [{ kind: ev, text: JSON.stringify(d) }, ...prev].slice(0, 200));
          } catch { /* heartbeat */ } } }
    } catch (e) { if (!ctrl.signal.aborted) { void message.error((e as Error).message); setState('liveStopped'); } }
  };
  return <>{!embedded && <PageHeader icon={<ThunderboltOutlined />} title={t('navLive')} subtitle={t('liveSub')} />}<Card title={<><ThunderboltOutlined className="card-title-icon" />{t('liveFeed')}</>}>
    <Space direction="vertical" style={{ width: '100%' }} size="middle">
      <Typography.Paragraph type="secondary">{t('liveHint')}</Typography.Paragraph>
      <Space wrap>
        <Select suffixIcon={<DesktopOutlined />} placeholder={t('colDevice')} style={{ width: 220 }} allowClear onChange={(v?: string) => { if (v) { const [i, p] = v.split(':'); setIp(i); setPort(Number(p)); } }}
          options={devices.map((d) => ({ value: `${d.ip}:${d.port}`, label: `${d.name || d.ip} (${d.ip}:${d.port})` }))} />
        <Input placeholder={t('manualIp')} value={ip} onChange={(e) => setIp(e.target.value)} style={{ width: 180 }} />
        <InputNumber value={port} onChange={(v) => setPort(v || 4370)} min={1} max={65535} />
        <Button type="primary" icon={<PlayCircleOutlined />} onClick={() => void start()}>{t('liveStart')}</Button>
        <Button icon={<StopOutlined />} onClick={stop}>{t('liveStop')}</Button>
        <Badge status={state === 'liveActive' ? 'success' : state === 'liveIdle' || state === 'liveStopped' ? 'default' : 'processing'} text={t(state)} />
      </Space>
      <List bordered dataSource={events} locale={{ emptyText: t('noData') }} style={{ maxHeight: 420, overflow: 'auto' }}
        renderItem={(e) => <List.Item><Typography.Text code>{e.kind}</Typography.Text>&nbsp;<Typography.Text>{e.text}</Typography.Text></List.Item>} />
    </Space></Card></>;
}
