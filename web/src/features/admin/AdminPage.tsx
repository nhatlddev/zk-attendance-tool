import { Space } from 'antd';
import { SettingOutlined } from '@ant-design/icons';
import { useI18n } from '../../i18n';
import PageHeader from '../../shared/components/PageHeader';
import ApiKeysPanel from './components/ApiKeysPanel';
import AuditPanel from './components/AuditPanel';
import BackupPanel from './components/BackupPanel';
import UsersPanel from './components/UsersPanel';

export default function AdminPage() {
  const { t } = useI18n();
  return (
    <>
      <PageHeader icon={<SettingOutlined />} title={t('navAdmin')} subtitle={t('adminSub')} />
      <Space direction="vertical" size="large" style={{ width: '100%' }}>
        <UsersPanel />
        <ApiKeysPanel />
        <BackupPanel />
        <AuditPanel />
      </Space>
    </>
  );
}
