import { Alert, Card, Col, Row, Space, Spin, Table } from 'antd';
import {
  CalendarOutlined,
  ClockCircleOutlined,
  DashboardOutlined,
  DesktopOutlined,
  HistoryOutlined,
  TeamOutlined,
} from '@ant-design/icons';
import { useI18n } from '../../i18n';
import PageHeader from '../../shared/components/PageHeader';
import StatCard from '../../shared/components/StatCard';
import StatusTag from '../../shared/components/StatusTag';
import type { StoredRecord } from '../attendance/types';
import type { StoredDevice } from '../devices/types';
import { useOverview } from './hooks';

export default function OverviewPage() {
  const { t } = useI18n();
  const { data, error, isPending } = useOverview();

  if (error) return <Alert type="error" message={error.message} showIcon />;
  if (isPending || !data) return <Spin size="large" />;

  const offline = data.devices_total - data.devices_online;
  return (
    <Space direction="vertical" size="large" style={{ width: '100%' }}>
      <PageHeader icon={<DashboardOutlined />} title={t('navOverview')} subtitle={t('overviewSub')} />
      <Row gutter={[16, 16]}>
        <Col xs={24} sm={12} xl={6}>
          <StatCard
            title={t('devicesOnline')}
            value={data.devices_online}
            suffix={`/ ${data.devices_total}`}
            icon={<DesktopOutlined />}
            color={offline ? '#fa8c16' : '#52c41a'}
            subtext={offline ? t('statDevicesOffline', { n: offline }) : t('statDevicesAllOnline')}
          />
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <StatCard title={t('employeesTotal')} value={data.employees_total} icon={<TeamOutlined />} color="#722ed1" subtext={t('statEmployeesSub')} />
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <StatCard title={t('punchesToday')} value={data.punches_today} icon={<ClockCircleOutlined />} color="#1668dc" subtext={t('statTodaySub')} />
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <StatCard title={t('punchesMonth')} value={data.punches_this_month} icon={<CalendarOutlined />} color="#13c2c2" subtext={t('statMonthSub')} />
        </Col>
      </Row>
      <Row gutter={[16, 16]}>
        <Col xs={24} xl={14}>
          <Card title={<><HistoryOutlined className="card-title-icon" />{t('recentPunches')}</>}>
            <Table<StoredRecord>
              rowKey={(r) => `${r.device_ip}-${r.timestamp}-${r.user_id_on_device}`}
              dataSource={data.recent_punches}
              locale={{ emptyText: t('noData') }}
              pagination={false}
              size="small"
              columns={[
                { title: t('colTime'), dataIndex: 'timestamp' },
                { title: t('colEmployee'), render: (_, r) => r.user_name || r.user_id_on_device },
                { title: t('colDevice'), render: (_, r) => `${r.device_ip}:${r.device_port}` },
                { title: t('colSource'), dataIndex: 'source' },
              ]}
            />
          </Card>
        </Col>
        <Col xs={24} xl={10}>
          <Card title={<><DesktopOutlined className="card-title-icon" />{t('deviceStatus')}</>}>
            <Table<StoredDevice>
              rowKey={(r) => `${r.ip}:${r.port}`}
              pagination={false}
              size="small"
              dataSource={data.devices}
              locale={{ emptyText: t('noData') }}
              columns={[
                { title: t('colDevice'), render: (_, r) => `${r.ip}:${r.port}` },
                { title: t('colName'), dataIndex: 'name' },
                { title: t('colStatus'), render: (_, r) => <StatusTag status={r.status} /> },
              ]}
            />
          </Card>
        </Col>
      </Row>
    </Space>
  );
}
