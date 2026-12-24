import { Anchor, Col, Row, Space, Typography } from 'antd';
import { BookOutlined } from '@ant-design/icons';
import { useI18n } from '../../i18n';
import DocsAuth from './components/DocsAuth';
import { AuthSection, ConfigSection, ErrorsSection, IntegrationSection, OpenApiSection, OverviewSection, QuickstartSection, TimezoneSection, TroubleshootingSection, WorkflowSection } from './components/GuideSections';
import { AttendanceSection, HealthSection, LiveSection, ProbeSection, ScanSection } from './components/EndpointSections';
export default function DocsPage() {
  const { td } = useI18n();
  const items = [['overview', 'nav_overview'], ['quickstart', 'nav_quickstart'], ['config', 'nav_config'], ['auth', 'nav_auth'],
    ['timezone', 'nav_timezone'], ['workflow', 'nav_workflow'], ['health', 'nav_health'], ['probe', 'nav_probe'], ['devices', 'nav_devices'],
    ['attendance', 'nav_attendance'], ['live', 'nav_live'], ['errors', 'nav_errors'], ['troubleshooting', 'nav_troubleshooting'],
    ['integration', 'nav_integration'], ['openapi', 'nav_openapi']].map(([href, k]) => ({ key: href, href: `#${href}`, title: td(k) }));
  return <Row gutter={[24, 24]}>
    <Col xs={24} lg={5}><div className="docs-anchor"><Anchor items={items} offsetTop={24} getContainer={() => document.querySelector<HTMLElement>('.app-content') ?? window} /></div></Col>
    <Col xs={24} lg={19}><Space direction="vertical" size="large" style={{ width: '100%' }}>
      <div><Typography.Title level={2} style={{ marginBottom: 0 }}><BookOutlined className="card-title-icon" />{td('title')}</Typography.Title>
      <Typography.Paragraph type="secondary">{td('subtitle')}</Typography.Paragraph></div>
      <DocsAuth />
      <OverviewSection /><QuickstartSection /><ConfigSection /><AuthSection /><TimezoneSection /><WorkflowSection />
      <HealthSection /><ProbeSection /><ScanSection /><AttendanceSection /><LiveSection />
      <ErrorsSection /><TroubleshootingSection /><IntegrationSection /><OpenApiSection />
      <Typography.Paragraph type="secondary">{td('footer_note')}</Typography.Paragraph>
    </Space></Col></Row>;
}
