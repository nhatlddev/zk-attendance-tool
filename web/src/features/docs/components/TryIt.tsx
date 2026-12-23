import { useState, type ReactNode } from 'react';
import { App, Button, Card, Space, Tag, Typography } from 'antd';
import { PlayCircleOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import { ApiError } from '../../../shared/api/http';
import CodeBlock from '../../../shared/components/CodeBlock';
import { curlPreview } from '../../../shared/lib/curl';
import { useTryIt } from '../hooks';

interface Props {
  title: string;
  method: string;
  path: string;
  body?: unknown;
  children?: ReactNode;
  onResult?: (data: unknown) => void;
}

export default function TryIt({ title, method, path, body, children, onResult }: Props) {
  const { tc } = useI18n();
  const { message } = App.useApp();
  const tryIt = useTryIt();
  const [result, setResult] = useState('');
  const [status, setStatus] = useState<number | null>(null);
  const [elapsedMs, setElapsedMs] = useState(0);
  const curl = curlPreview(method, path, body);

  const run = () => {
    const started = performance.now();
    tryIt.mutate(
      { method, path, body },
      {
        onSuccess: (data) => {
          setStatus(200);
          setResult(JSON.stringify(data, null, 2));
          onResult?.(data);
        },
        onError: (error) => {
          const apiError = error as ApiError;
          setStatus(apiError.status || 0);
          setResult(JSON.stringify({ error: apiError.message }, null, 2));
          void message.error(apiError.message);
        },
        onSettled: () => setElapsedMs(Math.round(performance.now() - started)),
      },
    );
  };

  return (
    <Card
      title={
        <Space>
          <Tag color={method === 'GET' ? 'green' : 'orange'}>{method}</Tag>
          <Typography.Text code>{path.split('?')[0]}</Typography.Text>
        </Space>
      }
      extra={title}
    >
      <Space direction="vertical" style={{ width: '100%' }} size="middle">
        {children}
        <Button type="primary" icon={<PlayCircleOutlined />} loading={tryIt.isPending} onClick={run}>
          {tc('send')}
        </Button>
        <div>
          <Typography.Text type="secondary">{tc('curlPreview')}</Typography.Text>
          <CodeBlock code={curl.masked} copyText={curl.real} />
        </div>
        {status !== null && (
          <div>
            <Space>
              <Typography.Text strong>{tc('response')}</Typography.Text>
              <Tag color={status < 300 ? 'green' : 'red'}>{status}</Tag>
              <Typography.Text type="secondary">{elapsedMs} ms</Typography.Text>
            </Space>
            <CodeBlock code={result} />
          </div>
        )}
      </Space>
    </Card>
  );
}
