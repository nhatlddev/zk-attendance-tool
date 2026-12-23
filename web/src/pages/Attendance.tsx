import { useCallback, useEffect, useState } from 'react';
import { Button, Card, DatePicker, Input, Select, Space, Table, Tabs, App } from 'antd';
import { FileExcelOutlined, FileTextOutlined, FilterOutlined, ScheduleOutlined } from '@ant-design/icons';
import PageHeader from '../components/PageHeader';
import dayjs, { type Dayjs } from 'dayjs';
import { api, download, qs } from '../api/client'; import type { MonthlyRow, StoredDevice, StoredRecord } from '../api/types'; import { useI18n } from '../i18n';
export default function Attendance() {
  const { t } = useI18n(); const { message } = App.useApp();
  const [from, setFrom] = useState<Dayjs>(dayjs().subtract(7, 'day')); const [to, setTo] = useState<Dayjs>(dayjs());
  const [device, setDevice] = useState<string>(); const [search, setSearch] = useState('');
  const [rows, setRows] = useState<StoredRecord[]>([]); const [total, setTotal] = useState(0); const [page, setPage] = useState(1);
  const [devices, setDevices] = useState<StoredDevice[]>([]); const [month, setMonth] = useState<Dayjs>(dayjs()); const [monthly, setMonthly] = useState<MonthlyRow[]>([]);
  const filters = useCallback(() => ({ from: from.format('YYYY-MM-DD'), to: to.format('YYYY-MM-DD'), ip: device, search }), [from, to, device, search]);
  const load = useCallback(async () => { const d = await api<{ records: StoredRecord[]; total: number }>(`/api/v1/stored/attendance${qs({ ...filters(), limit: 50, offset: (page - 1) * 50 })}`); setRows(d.records); setTotal(d.total); }, [filters, page]);
  useEffect(() => { void load().catch((e: Error) => message.error(e.message)); }, [load, message]);
  useEffect(() => { api<{ devices: StoredDevice[] }>('/api/v1/stored/devices').then((d) => setDevices(d.devices)).catch(() => undefined); }, []);
  const loadMonthly = useCallback(async () => { const d = await api<{ rows: MonthlyRow[] }>(`/api/v1/reports/monthly${qs({ month: month.format('YYYY-MM') })}`); setMonthly(d.rows); }, [month]);
  useEffect(() => { void loadMonthly().catch(() => undefined); }, [loadMonthly]);
  const exp = (kind: string) => download(`/api/v1/export/attendance.${kind}${qs(filters())}`, `attendance.${kind}`).catch((e: Error) => message.error(e.message));
  const filterBar = <Space wrap>
    <DatePicker value={from} onChange={(d) => d && setFrom(d)} aria-label={t('fromDate')} />
    <DatePicker value={to} onChange={(d) => d && setTo(d)} aria-label={t('toDate')} />
    <Select allowClear placeholder={t('allDevices')} style={{ width: 200 }} value={device} onChange={setDevice}
      options={devices.map((d) => ({ value: d.ip, label: `${d.name || d.ip} (${d.ip})` }))} />
    <Input.Search placeholder={t('searchNameId')} allowClear style={{ width: 240 }} onSearch={(v) => { setSearch(v); setPage(1); }} />
    <Button icon={<FilterOutlined />} onClick={() => void load()}>{t('apply')}</Button>
    <Button icon={<FileTextOutlined />} onClick={() => void exp('csv')}>{t('exportCsv')}</Button>
    <Button icon={<FileExcelOutlined />} onClick={() => void exp('xlsx')}>{t('exportExcel')}</Button></Space>;
  return <><PageHeader icon={<ScheduleOutlined />} title={t('navAttendance')} subtitle={t('attendanceSub')} /><Card><Tabs items={[
    { key: 'records', label: t('records'), children: <Space direction="vertical" style={{ width: '100%' }}>{filterBar}
      <Table rowKey={(r) => `${r.device_ip}-${r.timestamp}-${r.user_id_on_device}-${r.punch}`} dataSource={rows}
        pagination={{ current: page, pageSize: 50, total, onChange: setPage }}
        columns={[{ title: t('colTime'), dataIndex: 'timestamp' },
          { title: t('colEmployee'), render: (_: unknown, r: StoredRecord) => r.user_name || r.user_id_on_device },
          { title: t('colUserId'), dataIndex: 'user_id_on_device' },
          { title: t('colDevice'), render: (_: unknown, r: StoredRecord) => `${r.device_ip}:${r.device_port}` },
          { title: t('colStatus'), dataIndex: 'status' }, { title: t('colPunch'), dataIndex: 'punch' }, { title: t('colSource'), dataIndex: 'source' }]} /></Space> },
    { key: 'monthly', label: t('monthly'), children: <Space direction="vertical" style={{ width: '100%' }}>
      <Space><DatePicker picker="month" value={month} onChange={(d) => d && setMonth(d)} aria-label={t('month')} />
      <Button icon={<FilterOutlined />} onClick={() => void loadMonthly()}>{t('apply')}</Button></Space>
      <Table rowKey={(r) => `${r.device_ip}-${r.user_id_on_device}`} dataSource={monthly} pagination={false}
        columns={[{ title: t('colEmployee'), render: (_: unknown, r: MonthlyRow) => r.user_name || r.user_id_on_device },
          { title: t('colDevice'), render: (_: unknown, r: MonthlyRow) => `${r.device_ip}:${r.device_port}` },
          { title: t('colPunchCount'), dataIndex: 'punch_count' }, { title: t('colDaysPresent'), dataIndex: 'days_present' },
          { title: t('colFirstPunch'), dataIndex: 'first_punch' }, { title: t('colLastPunch'), dataIndex: 'last_punch' }]} /></Space> },
  ]} /></Card></>;
}
