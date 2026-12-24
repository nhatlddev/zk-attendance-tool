import { Space, Tag, Tooltip } from 'antd';
import { useI18n } from '../../i18n';
import { isAnomalyCode } from '../lib/employeeCode';

/** Orange warning tag shown next to anomalous employee codes. */
export function AnomalyCodeTag({ code }: { code: string }) {
  const { t } = useI18n();
  if (!isAnomalyCode(code)) return null;
  return (
    <Tooltip title={t('anomalyCodeHint')}>
      <Tag color="orange">{t('anomalyCode')}</Tag>
    </Tooltip>
  );
}

/** Employee code, highlighted with a tag when it is anomalous. */
export default function EmployeeCode({ code }: { code: string }) {
  return (
    <Space size={4} style={{ whiteSpace: 'nowrap' }}>
      <span>{code}</span>
      <AnomalyCodeTag code={code} />
    </Space>
  );
}
