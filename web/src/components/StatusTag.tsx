import { Tag } from 'antd';
import { useI18n } from '../i18n';
export default function StatusTag({ status }: { status: string }) {
  const { t } = useI18n();
  const color = status === 'online' ? 'green' : status === 'offline' ? 'red' : 'default';
  return <Tag color={color}>{t(status) || status}</Tag>;
}
