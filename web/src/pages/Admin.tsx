import { Space } from 'antd';
import { SettingOutlined } from '@ant-design/icons';
import { useI18n } from '../i18n';
import PageHeader from '../components/PageHeader';
import UsersPanel from '../components/admin/UsersPanel';
import ApiKeysPanel from '../components/admin/ApiKeysPanel';
import AuditPanel from '../components/admin/AuditPanel';
import BackupPanel from '../components/admin/BackupPanel';
export default function Admin() {
  const { t } = useI18n();
  return <><PageHeader icon={<SettingOutlined />} title={t('navAdmin')} subtitle={t('adminSub')} /><Space direction="vertical" size="large" style={{ width: '100%' }}>
    <UsersPanel /><ApiKeysPanel /><BackupPanel /><AuditPanel /></Space></>;
}
