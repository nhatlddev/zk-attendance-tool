import { useEffect, useState } from 'react';
import { Card, Col, Row, Skeleton } from 'antd';

/** Shows nothing for the first 200ms so fast (prefetched) chunk loads never flash. */
export default function DelayedFallback() {
  const [show, setShow] = useState(false);
  useEffect(() => { const id = setTimeout(() => setShow(true), 200); return () => clearTimeout(id); }, []);
  if (!show) return <div style={{ minHeight: 320 }} aria-hidden />;
  return <div aria-busy="true">
    <Skeleton active title={{ width: 220 }} paragraph={{ rows: 1, width: 360 }} style={{ marginBottom: 24 }} />
    <Row gutter={[16, 16]}>
      {[0, 1, 2, 3].map((i) => <Col key={i} xs={24} sm={12} xl={6}><Card><Skeleton active paragraph={{ rows: 2 }} /></Card></Col>)}
    </Row>
    <Card style={{ marginTop: 16 }}><Skeleton active paragraph={{ rows: 5 }} /></Card>
  </div>;
}
