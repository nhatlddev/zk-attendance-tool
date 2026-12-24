# User guide / Hướng dẫn sử dụng

Hướng dẫn dùng dashboard web của `zk-attendance-tool` cho người dùng
cuối (nhân sự / quản trị). Cài đặt server xem
[deployment.md](deployment.md). · End-user walkthrough of the web
dashboard; for installing the server see
[deployment.md](deployment.md).

> 中文说明：仪表盘与桌面应用均支持简体中文和繁體中文（右上角切换
> 语言）；本指南目前提供越南语和英语版本。API 参考见服务器上的
> `/docs` 页面（四种语言）。

---

## Tiếng Việt

### 1. Đăng nhập lần đầu

- Mở trình duyệt vào địa chỉ server, ví dụ `http://127.0.0.1:8787/`
  (máy chủ) hoặc `http://<IP-máy-chủ>:8787/` (máy khác trong LAN).
- Lần chạy đầu tiên, dashboard hiện form **tạo tài khoản quản trị
  (admin) đầu tiên**: nhập tên đăng nhập + mật khẩu mạnh (≥ 8 ký
  tự). Chỉ tạo được một lần.
- Sau đó đăng nhập bằng tài khoản đó. Phiên đăng nhập kéo dài 7
  ngày. Sai mật khẩu 5 lần liên tiếp sẽ bị khoá tên đăng nhập 60
  giây.
- Có 2 vai trò: **admin** (toàn quyền: thao tác máy chấm công, quản
  trị người dùng/khoá API/sao lưu) và **viewer** (chỉ xem + xuất dữ
  liệu). Đổi ngôn ngữ (Việt/Anh/Trung giản thể/phồn thể) và giao
  diện sáng/tối ở góc trên.

### 2. Tổng quan (Overview)

Trang đầu sau đăng nhập: tổng số máy chấm công, nhân viên, bản ghi
chấm công, các lượt chấm công gần nhất và trạng thái online/offline
của từng máy. Đây là nơi kiểm tra nhanh "hệ thống có đang chạy
không".

### 3. Máy chấm công (Devices)

- **Quét mạng (Scan):** nhập dải IP (ví dụ `192.168.1.0/24`) rồi
  bấm Scan — server tìm các máy ZKTeco (cổng 4370) và lưu lại.
- **Kiểm tra một máy (Probe):** nhập IP một máy để xem thông tin
  (tên, serial, firmware, số người dùng/bản ghi) và đồng bộ danh
  sách nhân viên trên máy.
- **Đồng bộ (Sync):** tải lịch sử chấm công `ZK_SYNC_DAYS` ngày gần
  nhất (mặc định 7) từ một máy hoặc tất cả máy đã biết. Dữ liệu được
  khử trùng lặp, bấm sync nhiều lần không sao. Quản trị viên có thể
  bật đồng bộ tự động theo chu kỳ (`ZK_SYNC_INTERVAL_SECS`, xem
  deployment guide).
- **Tải toàn bộ lịch sử:** nút trên từng máy tải mọi bản ghi chấm
  công trên máy về hệ thống, không giới hạn số ngày — dùng khi cần
  tra cứu tháng trước. Máy nhiều bản ghi (khoảng 150.000) có thể mất
  vài phút; bản ghi đã có tự bỏ qua.
- Mỗi máy hiện trạng thái online/offline, lần sync gần nhất và lỗi
  gần nhất (nếu có). Chỉ admin mới scan/probe/sync được.

### 4. Theo dõi trực tiếp (Live trace)

Chọn một máy để xem lượt chấm công **theo thời gian thực**: nhân
viên quẹt thẻ/vân tay là dòng mới xuất hiện ngay, đồng thời được
lưu vào cơ sở dữ liệu. Nhiều người xem cùng một máy vẫn được (dùng
chung một kết nối). Mất mạng thì tự kết nối lại.

### 5. Dữ liệu chấm công (Attendance)

- **Lọc/tìm kiếm:** theo khoảng ngày, máy, mã nhân viên hoặc tên.
  Kết quả phân trang, mới nhất trước.
- **Tổng hợp tháng (Monthly):** chọn tháng `YYYY-MM` để xem theo
  từng nhân viên: số lượt chấm, số ngày có mặt, giờ đầu/cuối.
- **Xuất file (Export):** tải **Excel (.xlsx)** hoặc **CSV** theo
  đúng bộ lọc đang chọn (tối đa 100.000 dòng). File CSV mở trực
  tiếp bằng Excel. Mọi lần xuất đều được ghi vào nhật ký kiểm toán.
  Viewer cũng xuất được.

### 6. Nhân viên (Employees)

Danh bạ nhân viên gộp từ tất cả máy: mã, tên, máy đăng ký. Tìm
kiếm theo tên/mã. Tên nhân viên lấy từ máy chấm công khi probe/sync
— muốn sửa tên, sửa trên máy (hoặc phần mềm của máy) rồi sync lại.

### 7. Quản trị (Admin — chỉ admin)

- **Người dùng (Users):** tạo/xoá tài khoản đăng nhập, gán vai trò
  admin/viewer. Cấp viewer cho nhân sự chỉ cần xem/xuất báo cáo.
- **Khoá API (API keys):** tạo khoá `zk_…` cho phần mềm nhân
  sự/lương tích hợp qua API. Khoá chỉ hiện **một lần** khi tạo —
  lưu ngay. Xoá = thu hồi ngay lập tức.
- **Nhật ký kiểm toán (Audit log):** ai đăng nhập, ai xuất dữ liệu,
  ai thao tác máy, lúc nào. Xem mới nhất trước.
- **Sao lưu / Khôi phục (Backup / Restore):** tải file sao lưu cơ
  sở dữ liệu, hoặc khôi phục từ file sao lưu (phải xác nhận; dữ
  liệu hiện tại sẽ bị thay thế — sao lưu trước khi khôi phục).
  Nên sao lưu định kỳ, xem deployment guide mục Backup.

### 8. Tài liệu API

Mở `/docs` trên cùng server: hướng dẫn API 4 ngôn ngữ kèm nút thử
trực tiếp, và `/openapi.json` cho công cụ tích hợp.

---

## English

### 1. First login

- Open the server in a browser: `http://127.0.0.1:8787/` on the
  server itself, or `http://<server-IP>:8787/` from another LAN PC.
- On first run the dashboard shows a **create-first-admin** form:
  pick a username and a strong password (≥ 8 characters). This works
  exactly once.
- Then log in with that account. Sessions last 7 days; 5 consecutive
  wrong passwords lock the username for 60 seconds.
- Two roles: **admin** (everything: device operations, user/API-key/
  backup management) and **viewer** (read-only + export). Switch
  language (Vietnamese/English/Simplified/Traditional Chinese) and
  light/dark theme in the top corner.

### 2. Overview

The landing page after login: device/employee/record counters, the
most recent punches, and each device's online/offline state — the
quick "is everything running?" check.

### 3. Devices

- **Scan:** enter an IP range (e.g. `192.168.1.0/24`) and scan; the
  server finds ZKTeco terminals (port 4370) and remembers them.
- **Probe:** enter one device IP to see its info (name, serial,
  firmware, user/record counts) and pull its employee list.
- **Sync:** download the last `ZK_SYNC_DAYS` days of punches
  (default 7) from one device or all known devices. Records are
  deduplicated, so syncing twice is harmless. Admins can enable
  scheduled auto-sync (`ZK_SYNC_INTERVAL_SECS`, see the deployment
  guide).
- **Download full history:** per-device button that loads every
  punch on the device regardless of the sync window — use it to
  trace last month. Devices with ~150k records can take minutes;
  already-stored records are skipped.
- Each device shows online/offline status, last sync and last error.
  Only admins can scan/probe/sync.

### 4. Live trace

Pick a device to watch punches **in real time**: a card/fingerprint
punch appears immediately and is stored. Several people can watch
the same device (one shared capture). It reconnects automatically
after network drops.

### 5. Attendance

- **Filter/search** by date range, device, employee id or name.
  Paged, newest first.
- **Monthly summary:** pick a month (`YYYY-MM`) for per-employee
  punch count, days present, first/last punch.
- **Export** to **Excel (.xlsx)** or **CSV** using the current
  filters (max 100,000 rows). CSV opens directly in Excel. Exports
  are audit-logged. Viewers can export too.

### 6. Employees

The employee directory merged across devices: id, name, enrolled
device(s), searchable by name/id. Names come from the terminals on
probe/sync — to fix a name, fix it on the device (or its software)
and sync again.

### 7. Admin (admins only)

- **Users:** create/delete login accounts, assign admin/viewer.
  Give viewer to staff who only view/export reports.
- **API keys:** create `zk_…` keys for HR/payroll integrations. A
  key is shown **once** at creation — save it immediately. Deleting
  revokes it instantly.
- **Audit log:** who logged in, exported data, or ran device
  operations, and when. Newest first.
- **Backup / Restore:** download a database backup, or restore from
  one (confirmation required; current data is replaced — back up
  first). Schedule regular backups; see the deployment guide.

### 8. API docs

Open `/docs` on the same server: a 4-language API guide with live
try-it panels, plus `/openapi.json` for integration tooling.
