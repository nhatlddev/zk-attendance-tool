import { Card, Statistic } from 'antd';
import type { ReactNode } from 'react';
export default function StatCard({ title, value, suffix, icon }: { title: string; value: number | string; suffix?: string; icon?: ReactNode }) {
  return <Card><Statistic title={title} value={value} suffix={suffix} prefix={icon} /></Card>;
}
