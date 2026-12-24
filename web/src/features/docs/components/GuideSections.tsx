import { Alert, Card, Space, Table, Typography } from 'antd';
import { ApiOutlined, CodeOutlined, ExclamationCircleOutlined, InfoCircleOutlined, LockOutlined, OrderedListOutlined, RocketOutlined, ClockCircleOutlined, SettingOutlined, ToolOutlined } from '@ant-design/icons';
import { useI18n } from '../../../i18n';
import CodeBlock from '../../../shared/components/CodeBlock';
const Html = ({ html }: { html: string }) => <div className="guide-html" dangerouslySetInnerHTML={{ __html: html }} />;
export function OverviewSection() { const { td } = useI18n(); return <Card id="overview" title={<><InfoCircleOutlined className="card-title-icon" />{td('overview_h')}</>}>
  <Html html={td('overview_p1')} /><Html html={td('overview_p2')} /><ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('overview_bullets') }} /></Card>; }
export function QuickstartSection() { const { td } = useI18n(); return <Card id="quickstart" title={<><RocketOutlined className="card-title-icon" />{td('quickstart_h')}</>}>
  <Html html={td('quickstart_p')} /><ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('quickstart_bullets') }} />
  <Typography.Paragraph>{td('quickstart_env')}</Typography.Paragraph>
  <CodeBlock code={'# PowerShell\n$env:ZK_API_TOKEN = "<token>"\ncargo run -p zk-api\n\n# bash\nZK_API_TOKEN=<token> cargo run -p zk-api'} /></Card>; }
export function ConfigSection() { const { td } = useI18n();
  const rows = [
    ['ZK_API_BIND', '127.0.0.1:8787', td('cfg_bind')], ['ZK_API_TOKEN', '—', td('cfg_token')],
    ['ZK_DEVICE_PASSWORD', '0', td('cfg_password')], ['ZK_API_DOCS', 'on', td('cfg_docs')],
    ['ZK_DB_PATH', './zk-attendance.db', td('cfg_db')],
    ['ZK_DATABASE_URL', '—', td('cfg_database_url')], ['ZK_ADMIN_USERNAME / ZK_ADMIN_PASSWORD', '—', td('cfg_admin')],
    ['ZK_SYNC_INTERVAL_SECS', '0', td('cfg_sync')], ['ZK_SYNC_DAYS', '7', td('cfg_sync_days')], ['ZK_USER_ID_WIDTH', '8', td('cfg_user_id_width')], ['ZK_WEBHOOK_URL / ZK_WEBHOOK_SECRET', '—', td('cfg_webhook')],
  ].map(([v, d, m]) => ({ key: v, v, d, m }));
  return <Card id="config" title={<><SettingOutlined className="card-title-icon" />{td('config_h')}</>}><Html html={td('config_p')} />
    <Table pagination={false} size="small" dataSource={rows} columns={[
      { title: td('col_var'), dataIndex: 'v', render: (v: string) => <Typography.Text code>{v}</Typography.Text> },
      { title: td('col_default'), dataIndex: 'd' },
      { title: td('col_desc'), dataIndex: 'm', render: (m: string) => <Html html={m} /> }]} />
    <Alert type="warning" showIcon style={{ marginTop: 16 }} message={<Html html={td('config_security')} />} /></Card>; }
export function AuthSection() { const { td } = useI18n(); return <Card id="auth" title={<><LockOutlined className="card-title-icon" />{td('auth_h')}</>}>
  <Html html={td('auth_p1')} /><Html html={td('auth_p2')} /><Html html={td('auth_p3')} /><Html html={td('auth_p4')} /></Card>; }
export function TimezoneSection() { const { td } = useI18n(); return <Card id="timezone" title={<><ClockCircleOutlined className="card-title-icon" />{td('tz_h')}</>}>
  <Html html={td('tz_p')} /></Card>; }
export function WorkflowSection() { const { td } = useI18n(); return <Card id="workflow" title={<><OrderedListOutlined className="card-title-icon" />{td('workflow_h')}</>}>
  <Html html={td('workflow_p')} />
  {[1, 2, 3].map((n) => <div key={n}><Typography.Title level={5}>{td(`workflow_s${n}_h`)}</Typography.Title><Html html={td(`workflow_s${n}`)} /></div>)}
</Card>; }
export function ErrorsSection() { const { td } = useI18n();
  const rows = [400, 401, 404, 405, 502, 504].map((c) => ({ key: c, c, cause: td(`err${c}_c`), fix: td(`err${c}_f`) }));
  return <Card id="errors" title={<><ExclamationCircleOutlined className="card-title-icon" />{td('errors_h')}</>}><Html html={td('errors_p')} />
    <Table pagination={false} size="small" dataSource={rows} columns={[
      { title: td('col_code'), dataIndex: 'c' }, { title: td('col_cause'), dataIndex: 'cause', render: (m: string) => <Html html={m} /> },
      { title: td('col_fix'), dataIndex: 'fix', render: (m: string) => <Html html={m} /> }]} /></Card>; }
export function TroubleshootingSection() { const { td } = useI18n(); return <Card id="troubleshooting" title={<><ToolOutlined className="card-title-icon" />{td('trouble_h')}</>}>
  <ul className="guide-html" dangerouslySetInnerHTML={{ __html: td('trouble_items') }} /></Card>; }
export function IntegrationSection() { const { td } = useI18n(); const origin = location.origin;
  return <Card id="integration" title={<><CodeOutlined className="card-title-icon" />{td('integration_h')}</>}><Html html={td('integration_p')} />
    <Space direction="vertical" style={{ width: '100%' }}>
      <CodeBlock code={`curl -X POST "${origin}/api/v1/devices/probe" -H "Authorization: Bearer <token>" -H "Content-Type: application/json" -d '{"ip":"192.168.1.201","port":4370}'`} />
      <CodeBlock code={`Invoke-RestMethod -Method Post ${origin}/api/v1/devices/probe -ContentType 'application/json' -Headers @{Authorization='Bearer <token>'} -Body '{"ip":"192.168.1.201"}'`} />
      <CodeBlock code={`const res = await fetch('${origin}/api/v1/devices/probe', { method: 'POST', headers: { Authorization: 'Bearer <token>', 'Content-Type': 'application/json' }, body: JSON.stringify({ ip: '192.168.1.201' }) });\nconsole.log(await res.json());`} />
      <CodeBlock code={`import requests\nr = requests.post('${origin}/api/v1/devices/probe', headers={'Authorization': 'Bearer <token>'}, json={'ip': '192.168.1.201'})\nprint(r.json())`} />
    </Space></Card>; }
export function OpenApiSection() { const { td } = useI18n(); return <Card id="openapi" title={<><ApiOutlined className="card-title-icon" />{td('openapi_h')}</>}><Html html={td('openapi_p')} /></Card>; }
