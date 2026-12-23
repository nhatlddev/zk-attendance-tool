import { Space } from 'antd';
import UsersPanel from '../components/admin/UsersPanel';
import ApiKeysPanel from '../components/admin/ApiKeysPanel';
import AuditPanel from '../components/admin/AuditPanel';
import BackupPanel from '../components/admin/BackupPanel';
export default function Admin() {
  return <Space direction="vertical" size="large" style={{ width: '100%' }}>
    <UsersPanel /><ApiKeysPanel /><BackupPanel /><AuditPanel /></Space>;
}
