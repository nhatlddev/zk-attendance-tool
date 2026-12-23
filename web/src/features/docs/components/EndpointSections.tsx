import { useState } from 'react';
import { Card, Col, DatePicker, Input, InputNumber, Row, Space, Table, Typography } from 'antd';
import dayjs, { type Dayjs } from 'dayjs';
import { ApiOutlined, HeartOutlined, RadarChartOutlined, ScheduleOutlined, ThunderboltOutlined } from '@ant-design/icons';
import { qs } from '../../../shared/api/http'; import { useI18n } from '../../../i18n'; import TryIt from './TryIt'; import CodeBlock from '../../../shared/components/CodeBlock'; import LiveFeed from '../../live/LiveFeed';
const Html = ({ html }: { html: string }) => <div className="guide-html" dangerouslySetInnerHTML={{ __html: html }} />;
function ParamTable({ rows }: { rows: [string, string, boolean, string][] }) {
  const { td } = useI18n();
  return <><Typography.Title level={5}>{td('params_h')}</Typography.Title>
    <Table pagination={false} size="small" dataSource={rows.map(([n, ty, req, d]) => ({ key: n, n, ty, req, d }))}
      columns={[{ title: td('col_name'), dataIndex: 'n', render: (v: string) => <Typography.Text code>{v}</Typography.Text> },
        { title: td('col_type'), dataIndex: 'ty' },
        { title: td('col_required'), render: (_: unknown, r: { req: boolean }) => r.req ? td('required_yes') : td('required_no') },
        { title: td('col_desc'), dataIndex: 'd', render: (m: string) => <Html html={m} /> }]} /></>;
}
function Section({ id, guide, children }: { id: string; guide: React.ReactNode; children: React.ReactNode }) {
  return <Row gutter={[16, 16]} id={id}><Col xs={24} xl={12}>{guide}</Col><Col xs={24} xl={12}>{children}</Col></Row>;
}
export function HealthSection() { const { td } = useI18n();
  return <Section id="health" guide={<Card title={<><HeartOutlined className="card-title-icon" />{td('nav_health')}</>}><Html html={td('health_desc')} />
    <Typography.Title level={5}>{td('notes_h')}</Typography.Title><ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('health_notes') }} />
    <Typography.Title level={5}>{td('responseExample')}</Typography.Title><CodeBlock code={'{"status":"ok","version":"0.2.0"}'} /></Card>}
    children={<TryIt title={td('try')} method="GET" path="/health" />} />; }
export function ProbeSection() { const { td } = useI18n(); const [ip, setIp] = useState('192.168.1.201'); const [port, setPort] = useState(4370);
  return <Section id="probe" guide={<Card title={<><ApiOutlined className="card-title-icon" />{td('nav_probe')}</>}><Html html={td('probe_desc')} />
    <ParamTable rows={[['ip', 'string', true, td('probe_ip')], ['port', 'number', false, td('probe_port')]]} />
    <Typography.Title level={5}>{td('notes_h')}</Typography.Title><ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('probe_notes') }} /></Card>}
    children={<TryIt title={td('try')} method="POST" path="/api/v1/devices/probe" body={{ ip, port }}>
      <Space wrap><Input value={ip} onChange={(e) => setIp(e.target.value)} addonBefore="ip" style={{ width: 220 }} />
      <InputNumber value={port} onChange={(v) => setPort(v || 4370)} addonBefore="port" /></Space></TryIt>} />; }
export function ScanSection() { const { td } = useI18n(); const [range, setRange] = useState('172.16.1.0/24'); const [port, setPort] = useState(4370);
  return <Section id="devices" guide={<Card title={<><RadarChartOutlined className="card-title-icon" />{td('nav_devices')}</>}><Html html={td('devices_desc')} />
    <ParamTable rows={[['range', 'string', false, td('devices_range')], ['port', 'number', false, td('devices_port')]]} />
    <Typography.Title level={5}>{td('notes_h')}</Typography.Title><ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('devices_notes') }} /></Card>}
    children={<TryIt title={td('try')} method="GET" path={`/api/v1/devices${qs({ range, port })}`}>
      <Space wrap><Input value={range} onChange={(e) => setRange(e.target.value)} addonBefore="range" style={{ width: 260 }} />
      <InputNumber value={port} onChange={(v) => setPort(v || 4370)} addonBefore="port" /></Space></TryIt>} />; }
export function AttendanceSection() { const { td } = useI18n();
  const [ip, setIp] = useState('192.168.1.201'); const [port, setPort] = useState(4370);
  const [from, setFrom] = useState<Dayjs>(dayjs().subtract(7, 'day')); const [to, setTo] = useState<Dayjs>(dayjs());
  const path = `/api/v1/attendance${qs({ ip, port, from: from.format('YYYY-MM-DD'), to: to.format('YYYY-MM-DD') })}`;
  return <Section id="attendance" guide={<Card title={<><ScheduleOutlined className="card-title-icon" />{td('nav_attendance')}</>}><Html html={td('attendance_desc')} />
    <ParamTable rows={[['ip', 'string', true, td('att_ip')], ['port', 'number', false, td('att_port')],
      ['from', 'string', false, td('att_from')], ['to', 'string', false, td('att_to')]]} />
    <Typography.Title level={5}>{td('notes_h')}</Typography.Title><ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('att_notes') }} /></Card>}
    children={<TryIt title={td('try')} method="GET" path={path}>
      <Space wrap><Input value={ip} onChange={(e) => setIp(e.target.value)} addonBefore="ip" style={{ width: 220 }} />
      <InputNumber value={port} onChange={(v) => setPort(v || 4370)} addonBefore="port" />
      <DatePicker value={from} onChange={(d) => d && setFrom(d)} /><DatePicker value={to} onChange={(d) => d && setTo(d)} /></Space></TryIt>} />; }
export function LiveSection() { const { td } = useI18n();
  return <Section id="live" guide={<Card title={<><ThunderboltOutlined className="card-title-icon" />{td('nav_live')}</>}><Html html={td('live_desc')} />
    <Typography.Title level={5}>{td('notes_h')}</Typography.Title><ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('live_notes') }} />
    <Typography.Title level={5}>{td('requestExample')}</Typography.Title>
    <CodeBlock code={'GET /api/v1/live?ip=192.168.1.201&port=4370\nAuthorization: Bearer <token>\n\nevent: punch\ndata: {"record":{...},"stored":true}'} /></Card>}
    children={<LiveFeed embedded />} />; }
