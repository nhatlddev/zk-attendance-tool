import type { ReactNode } from 'react';
import { Space, Typography } from 'antd';

export default function PageHeader({ icon, title, subtitle, extra }: {
  icon: ReactNode; title: string; subtitle?: string; extra?: ReactNode;
}) {
  return <div className="page-header">
    <Space size="middle" align="start">
      <span className="page-header-icon">{icon}</span>
      <div>
        <Typography.Title level={3} style={{ margin: 0 }}>{title}</Typography.Title>
        {subtitle && <Typography.Text type="secondary">{subtitle}</Typography.Text>}
      </div>
    </Space>
    {extra}
  </div>;
}
