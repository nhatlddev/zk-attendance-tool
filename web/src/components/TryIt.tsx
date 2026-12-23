import { useState, type ReactNode } from 'react';
import { Button, Card, Space, Tag, Typography, App } from 'antd';
import { PlayCircleOutlined } from '@ant-design/icons';
import { api, curlPreview, ApiError } from '../api/client';
import { useI18n } from '../i18n';
import CodeBlock from './CodeBlock';
interface Props { title: string; method: string; path: string; body?: unknown; children?: ReactNode; onResult?: (data: unknown) => void }
export default function TryIt({ title, method, path, body, children, onResult }: Props) {
  const { tc } = useI18n(); const { message } = App.useApp();
  const [busy, setBusy] = useState(false); const [result, setResult] = useState(''); const [status, setStatus] = useState<number | null>(null); const [ms, setMs] = useState(0);
  const curl = curlPreview(method, path, body);
  const run = async () => {
    setBusy(true); const t0 = performance.now();
    try {
      const data = await api(path, { method, body: body === undefined ? undefined : JSON.stringify(body) });
      setStatus(200); setResult(JSON.stringify(data, null, 2)); onResult?.(data);
    } catch (e) {
      const err = e as ApiError; setStatus(err.status || 0); setResult(JSON.stringify({ error: err.message }, null, 2));
      void message.error(err.message);
    } finally { setMs(Math.round(performance.now() - t0)); setBusy(false); }
  };
  return <Card title={<Space><Tag color={method === 'GET' ? 'green' : 'orange'}>{method}</Tag><Typography.Text code>{path.split('?')[0]}</Typography.Text></Space>} extra={title}>
    <Space direction="vertical" style={{ width: '100%' }} size="middle">
      {children}
      <Button type="primary" icon={<PlayCircleOutlined />} loading={busy} onClick={() => void run()}>{tc('send')}</Button>
      <div><Typography.Text type="secondary">{tc('curlPreview')}</Typography.Text><CodeBlock code={curl.masked} copyText={curl.real} /></div>
      {status !== null && <div><Space><Typography.Text strong>{tc('response')}</Typography.Text>
        <Tag color={status < 300 ? 'green' : 'red'}>{status}</Tag><Typography.Text type="secondary">{ms} ms</Typography.Text></Space>
        <CodeBlock code={result} /></div>}
    </Space></Card>;
}
