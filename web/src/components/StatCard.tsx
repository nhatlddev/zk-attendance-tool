import { Card, Space, Statistic, Typography } from 'antd';
import type { ReactNode } from 'react';
export default function StatCard({ title, value, suffix, icon, color = '#1668dc', subtext }: {
  title: string; value: number | string; suffix?: string; icon?: ReactNode; color?: string; subtext?: string;
}) {
  return <Card className="stat-card" hoverable>
    <Space size="middle" align="center">
      {icon && <span className="stat-icon" style={{ color, background: `${color}1f` }}>{icon}</span>}
      <div>
        <Statistic title={title} value={value} suffix={suffix} />
        {subtext && <Typography.Text type="secondary" style={{ fontSize: 12 }}>{subtext}</Typography.Text>}
      </div>
    </Space>
  </Card>;
}
