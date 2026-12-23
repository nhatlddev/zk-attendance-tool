import { Badge, Tag } from 'antd';
import { useI18n } from '../../i18n';
export default function StatusTag({ status }: { status: string }) {
  const { t } = useI18n();
  const color = status === 'online' ? 'green' : status === 'offline' ? 'red' : 'default';
  const badge = status === 'online' ? 'success' : status === 'offline' ? 'error' : 'default';
  return <Tag color={color}><Badge status={badge} /> {t(status) || status}</Tag>;
}
