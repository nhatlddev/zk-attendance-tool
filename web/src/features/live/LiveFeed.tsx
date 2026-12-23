import { useState } from 'react';
import { App, Badge, Button, Card, Input, InputNumber, List, Select, Space, Typography } from 'antd';
import { DesktopOutlined, PlayCircleOutlined, StopOutlined, ThunderboltOutlined } from '@ant-design/icons';
import { useI18n } from '../../i18n';
import PageHeader from '../../shared/components/PageHeader';
import { useDevices } from '../devices/hooks';
import { liveStatusKey } from './liveReducer';
import { useLiveFeed } from './useLiveFeed';

export default function LiveFeed({
  initialIp = '',
  embedded = false,
}: {
  initialIp?: string;
  embedded?: boolean;
}) {
  const { t } = useI18n();
  const { message } = App.useApp();
  const devices = useDevices();
  const feed = useLiveFeed((text) => void message.error(text));
  const [ip, setIp] = useState(initialIp);
  const [port, setPort] = useState(4370);
  const { status, events } = feed.state;

  return (
    <>
      {!embedded && <PageHeader icon={<ThunderboltOutlined />} title={t('navLive')} subtitle={t('liveSub')} />}
      <Card title={<><ThunderboltOutlined className="card-title-icon" />{t('liveFeed')}</>}>
        <Space direction="vertical" style={{ width: '100%' }} size="middle">
          <Typography.Paragraph type="secondary">{t('liveHint')}</Typography.Paragraph>
          <Space wrap>
            <Select
              suffixIcon={<DesktopOutlined />}
              placeholder={t('colDevice')}
              style={{ width: 220 }}
              allowClear
              onChange={(value?: string) => {
                if (value) {
                  const [selectedIp, selectedPort] = value.split(':');
                  setIp(selectedIp);
                  setPort(Number(selectedPort));
                }
              }}
              options={(devices.data ?? []).map((d) => ({
                value: `${d.ip}:${d.port}`,
                label: `${d.name || d.ip} (${d.ip}:${d.port})`,
              }))}
            />
            <Input placeholder={t('manualIp')} value={ip} onChange={(e) => setIp(e.target.value)} style={{ width: 180 }} />
            <InputNumber value={port} onChange={(v) => setPort(v || 4370)} min={1} max={65535} />
            <Button type="primary" icon={<PlayCircleOutlined />} onClick={() => void feed.start(ip, port)}>
              {t('liveStart')}
            </Button>
            <Button icon={<StopOutlined />} onClick={feed.stop}>
              {t('liveStop')}
            </Button>
            <Badge
              status={status === 'active' ? 'success' : status === 'idle' || status === 'stopped' ? 'default' : 'processing'}
              text={t(liveStatusKey(status))}
            />
          </Space>
          <List
            bordered
            dataSource={events}
            locale={{ emptyText: t('noData') }}
            style={{ maxHeight: 420, overflow: 'auto' }}
            renderItem={(event) => (
              <List.Item>
                <Typography.Text code>{event.kind}</Typography.Text>&nbsp;
                <Typography.Text>{event.text}</Typography.Text>
              </List.Item>
            )}
          />
        </Space>
      </Card>
    </>
  );
}
