import { useMemo, useState } from 'react';
import { App, Button, Card, DatePicker, Input, Select, Space, Table, Tabs } from 'antd';
import { FileExcelOutlined, FileTextOutlined, FilterOutlined, ScheduleOutlined } from '@ant-design/icons';
import dayjs, { type Dayjs } from 'dayjs';
import { useI18n } from '../../i18n';
import EmployeeCode from '../../shared/components/EmployeeCode';
import PageHeader from '../../shared/components/PageHeader';
import TimestampText from '../../shared/components/TimestampText';
import { useTablePagination } from '../../shared/lib/pagination';
import { formatTimeOfDay } from '../../shared/lib/timestamp';
import { useDevices } from '../devices/hooks';
import { useAttendance, useExportAttendance, useMonthly } from './hooks';
import type { AttendanceFilters, MonthlyDay, MonthlyRow, StoredRecord } from './types';

export default function AttendancePage() {
  const { t } = useI18n();
  const { message } = App.useApp();

  // Filter/page state is local; it keys the React Query queries,
  // so changing a filter refetches (and caches per filter set).
  const [from, setFrom] = useState<Dayjs>(dayjs().subtract(7, 'day'));
  const [to, setTo] = useState<Dayjs>(dayjs());
  const [device, setDevice] = useState<string>();
  const [search, setSearch] = useState('');
  const recordsPagination = useTablePagination(t, 50);
  const monthlyPagination = useTablePagination(t);
  const [month, setMonth] = useState<Dayjs>(dayjs());

  const filters = useMemo<AttendanceFilters>(
    () => ({ from: from.format('YYYY-MM-DD'), to: to.format('YYYY-MM-DD'), ip: device, search }),
    [from, to, device, search],
  );
  const attendance = useAttendance(filters, recordsPagination.page, recordsPagination.pageSize);
  const monthly = useMonthly(month.format('YYYY-MM'));
  const devices = useDevices();
  const exportMutation = useExportAttendance();

  const runExport = (kind: 'csv' | 'xlsx') =>
    exportMutation.mutate(
      { kind, filters },
      { onError: (error) => void message.error(error.message) },
    );

  const filterBar = (
    <Space wrap>
      <DatePicker
        value={from}
        onChange={(d) => {
          if (d) {
            setFrom(d);
            recordsPagination.resetPage();
          }
        }}
        aria-label={t('fromDate')}
      />
      <DatePicker
        value={to}
        onChange={(d) => {
          if (d) {
            setTo(d);
            recordsPagination.resetPage();
          }
        }}
        aria-label={t('toDate')}
      />
      <Select
        allowClear
        placeholder={t('allDevices')}
        style={{ width: 200 }}
        value={device}
        onChange={(value) => {
          setDevice(value);
          recordsPagination.resetPage();
        }}
        options={(devices.data ?? []).map((d) => ({ value: d.ip, label: `${d.name || d.ip} (${d.ip})` }))}
      />
      <Input.Search
        placeholder={t('searchNameId')}
        allowClear
        style={{ width: 240 }}
        onSearch={(value) => {
          setSearch(value);
          recordsPagination.resetPage();
        }}
      />
      <Button icon={<FilterOutlined />} onClick={() => void attendance.refetch()}>
        {t('apply')}
      </Button>
      <Button icon={<FileTextOutlined />} loading={exportMutation.isPending} onClick={() => runExport('csv')}>
        {t('exportCsv')}
      </Button>
      <Button icon={<FileExcelOutlined />} loading={exportMutation.isPending} onClick={() => runExport('xlsx')}>
        {t('exportExcel')}
      </Button>
    </Space>
  );

  return (
    <>
      <PageHeader icon={<ScheduleOutlined />} title={t('navAttendance')} subtitle={t('attendanceSub')} />
      <Card>
        <Tabs
          items={[
            {
              key: 'records',
              label: t('records'),
              children: (
                <Space direction="vertical" style={{ width: '100%' }}>
                  {filterBar}
                  <Table<StoredRecord>
                    rowKey={(r) => `${r.device_ip}-${r.timestamp}-${r.user_id_on_device}-${r.punch}`}
                    loading={attendance.isFetching}
                    dataSource={attendance.data?.records ?? []}
                    pagination={recordsPagination.paginationProps(attendance.data?.total ?? 0)}
                    columns={[
                      { title: t('colTime'), render: (_, r) => <TimestampText value={r.timestamp} /> },
                      { title: t('colEmployee'), render: (_, r) => r.user_name || r.user_id_on_device },
                      { title: t('colUserId'), render: (_, r) => <EmployeeCode code={r.user_id_on_device} /> },
                      { title: t('colDevice'), render: (_, r) => `${r.device_ip}:${r.device_port}` },
                      { title: t('colStatus'), dataIndex: 'status' },
                      { title: t('colPunch'), dataIndex: 'punch' },
                      { title: t('colSource'), dataIndex: 'source' },
                    ]}
                  />
                </Space>
              ),
            },
            {
              key: 'monthly',
              label: t('monthly'),
              children: (
                <Space direction="vertical" style={{ width: '100%' }}>
                  <Space>
                    <DatePicker
                      picker="month"
                      value={month}
                      onChange={(d) => {
                        if (d) {
                          setMonth(d);
                          monthlyPagination.resetPage();
                        }
                      }}
                      aria-label={t('month')}
                    />
                    <Button icon={<FilterOutlined />} onClick={() => void monthly.refetch()}>
                      {t('apply')}
                    </Button>
                  </Space>
                  <Table<MonthlyRow>
                    rowKey={(r) => r.user_id_on_device}
                    loading={monthly.isFetching}
                    dataSource={monthly.data ?? []}
                    pagination={monthlyPagination.paginationProps()}
                    expandable={{
                      expandedRowRender: (r) => (
                        <Table<MonthlyDay>
                          rowKey={(d) => d.date}
                          dataSource={r.days}
                          pagination={false}
                          size="small"
                          columns={[
                            { title: t('colDate'), dataIndex: 'date' },
                            {
                              title: t('colCheckIn'),
                              render: (_, d) => (
                                <span style={{ whiteSpace: 'nowrap' }} title={d.first_punch}>
                                  {formatTimeOfDay(d.first_punch)}
                                </span>
                              ),
                            },
                            {
                              title: t('colCheckOut'),
                              render: (_, d) => (
                                <span style={{ whiteSpace: 'nowrap' }} title={d.last_punch}>
                                  {formatTimeOfDay(d.last_punch)}
                                </span>
                              ),
                            },
                            { title: t('colPunchCount'), dataIndex: 'punch_count' },
                          ]}
                        />
                      ),
                    }}
                    columns={[
                      { title: t('colEmployee'), render: (_, r) => r.user_name || r.user_id_on_device },
                      { title: t('colUserId'), render: (_, r) => <EmployeeCode code={r.user_id_on_device} /> },
                      { title: t('colDaysPresent'), dataIndex: 'days_present' },
                      { title: t('colPunchCount'), dataIndex: 'punch_count' },
                      { title: t('colFirstPunch'), render: (_, r) => <TimestampText value={r.first_punch} /> },
                      { title: t('colLastPunch'), render: (_, r) => <TimestampText value={r.last_punch} /> },
                    ]}
                  />
                </Space>
              ),
            },
          ]}
        />
      </Card>
    </>
  );
}
