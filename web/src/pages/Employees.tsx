import { useCallback, useEffect, useState } from 'react';
import { Card, Input, Space, Table } from 'antd';
import { api, qs } from '../api/client'; import type { Employee } from '../api/types'; import { useI18n } from '../i18n';
export default function Employees() {
  const { t } = useI18n(); const [rows, setRows] = useState<Employee[]>([]); const [total, setTotal] = useState(0);
  const [search, setSearch] = useState(''); const [page, setPage] = useState(1); const [loading, setLoading] = useState(false);
  const load = useCallback(async () => { setLoading(true);
    try { const d = await api<{ employees: Employee[]; total: number }>(`/api/v1/stored/employees${qs({ search, limit: 50, offset: (page - 1) * 50 })}`); setRows(d.employees); setTotal(d.total); }
    finally { setLoading(false); } }, [search, page]);
  useEffect(() => { void load(); }, [load]);
  return <Card><Space direction="vertical" style={{ width: '100%' }}>
    <Input.Search placeholder={t('searchNameId')} allowClear style={{ maxWidth: 360 }} onSearch={(v) => { setSearch(v); setPage(1); }} />
    <Table rowKey={(r) => `${r.device_ip}-${r.user_id_on_device}`} loading={loading} dataSource={rows}
      pagination={{ current: page, pageSize: 50, total, onChange: setPage, showTotal: (n) => `${n}` }}
      columns={[{ title: t('colUserId'), dataIndex: 'user_id_on_device' }, { title: t('colName'), dataIndex: 'name' },
        { title: t('colDevice'), render: (_: unknown, r: Employee) => `${r.device_ip}:${r.device_port}` },
        { title: t('colPrivilege'), dataIndex: 'privilege' }, { title: t('colUpdated'), dataIndex: 'updated_at' }]} />
  </Space></Card>;
}
