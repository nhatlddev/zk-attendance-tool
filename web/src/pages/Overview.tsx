import { useEffect, useState } from 'react';
import { Alert, Card, Col, Row, Space, Spin, Table, Typography } from 'antd';
import { DesktopOutlined, TeamOutlined, ClockCircleOutlined, CalendarOutlined } from '@ant-design/icons';
import { api } from '../api/client'; import type { Overview as Ov, StoredRecord } from '../api/types';
import { useI18n } from '../i18n'; import StatCard from '../components/StatCard'; import StatusTag from '../components/StatusTag';
export default function Overview() {
  const { t } = useI18n(); const [data, setData] = useState<Ov | null>(null); const [err, setErr] = useState('');
  useEffect(() => { api<Ov>('/api/v1/stats/overview').then(setData).catch((e: Error) => setErr(e.message)); }, []);
  if (err) return <Alert type="error" message={err} showIcon />;
  if (!data) return <Spin size="large" />;
  const cols = [
    { title: t('colTime'), dataIndex: 'timestamp' },
    { title: t('colEmployee'), render: (_: unknown, r: StoredRecord) => r.user_name || r.user_id_on_device },
    { title: t('colDevice'), render: (_: unknown, r: StoredRecord) => `${r.device_ip}:${r.device_port}` },
    { title: t('colSource'), dataIndex: 'source' },
  ];
  return <Space direction="vertical" size="large" style={{ width: '100%' }}>
    <Typography.Paragraph type="secondary">{t('overviewHint')}</Typography.Paragraph>
    <Row gutter={[16, 16]}>
      <Col xs={24} sm={12} xl={6}><StatCard title={t('devicesOnline')} value={data.devices_online} suffix={`/ ${data.devices_total}`} icon={<DesktopOutlined />} /></Col>
      <Col xs={24} sm={12} xl={6}><StatCard title={t('employeesTotal')} value={data.employees_total} icon={<TeamOutlined />} /></Col>
      <Col xs={24} sm={12} xl={6}><StatCard title={t('punchesToday')} value={data.punches_today} icon={<ClockCircleOutlined />} /></Col>
      <Col xs={24} sm={12} xl={6}><StatCard title={t('punchesMonth')} value={data.punches_this_month} icon={<CalendarOutlined />} /></Col>
    </Row>
    <Row gutter={[16, 16]}>
      <Col xs={24} xl={14}><Card title={t('recentPunches')}><Table rowKey={(r) => `${r.device_ip}-${r.timestamp}-${r.user_id_on_device}`} columns={cols} dataSource={data.recent_punches} pagination={false} size="small" /></Card></Col>
      <Col xs={24} xl={10}><Card title={t('deviceStatus')}><Table rowKey={(r) => `${r.ip}:${r.port}`} pagination={false} size="small" dataSource={data.devices}
        columns={[{ title: t('colDevice'), render: (_: unknown, r) => `${r.ip}:${r.port}` }, { title: t('colName'), dataIndex: 'name' }, { title: t('colStatus'), render: (_: unknown, r) => <StatusTag status={r.status} /> }]} /></Card></Col>
    </Row></Space>;
}
