-- Pad 6/7-digit numeric employee codes to 8 digits (00123456).
-- Some firmware reports attendance user ids numerically, dropping
-- leading zeros, while the employee directory keeps the full code;
-- the two forms never joined. Runtime normalization is configurable
-- via ZK_USER_ID_WIDTH (default 8); this migration fixes stored rows
-- to the same default width.
--
-- Only 6 or 7 digit codes are padded. Shorter codes (734, 310) are
-- left untouched on purpose: no real employee code is that short,
-- so they are anomalies that must stay visible for investigation,
-- not silently turned into plausible fake employees.
--
-- Padding can collide ('123456' and '00123456' both stored): dedupe
-- first, keeping the earliest-created attendance row and the
-- best employee row (non-empty name, then latest modified_at).

DELETE FROM attendance_records
WHERE EXISTS (
    SELECT 1 FROM attendance_records other
    WHERE other.device_ip = attendance_records.device_ip
      AND other.device_port = attendance_records.device_port
      AND other.timestamp = attendance_records.timestamp
      AND other.status = attendance_records.status
      AND other.punch = attendance_records.punch
      AND (CASE WHEN length(other.user_id_on_device) BETWEEN 6 AND 7
                 AND other.user_id_on_device NOT GLOB '*[^0-9]*'
                THEN substr('00000000' || other.user_id_on_device, -8)
                ELSE other.user_id_on_device END)
        = (CASE WHEN length(attendance_records.user_id_on_device) BETWEEN 6 AND 7
                 AND attendance_records.user_id_on_device NOT GLOB '*[^0-9]*'
                THEN substr('00000000' || attendance_records.user_id_on_device, -8)
                ELSE attendance_records.user_id_on_device END)
      AND (other.created_at < attendance_records.created_at
           OR (other.created_at = attendance_records.created_at
               AND other.id < attendance_records.id))
);

DELETE FROM employees
WHERE EXISTS (
    SELECT 1 FROM employees other
    WHERE other.device_ip = employees.device_ip
      AND other.device_port = employees.device_port
      AND (CASE WHEN length(other.user_id_on_device) BETWEEN 6 AND 7
                 AND other.user_id_on_device NOT GLOB '*[^0-9]*'
                THEN substr('00000000' || other.user_id_on_device, -8)
                ELSE other.user_id_on_device END)
        = (CASE WHEN length(employees.user_id_on_device) BETWEEN 6 AND 7
                 AND employees.user_id_on_device NOT GLOB '*[^0-9]*'
                THEN substr('00000000' || employees.user_id_on_device, -8)
                ELSE employees.user_id_on_device END)
      AND ((other.name <> '' AND employees.name = '')
           OR ((other.name <> '') = (employees.name <> '')
               AND (other.modified_at > employees.modified_at
                    OR (other.modified_at = employees.modified_at
                        AND other.user_id_on_device > employees.user_id_on_device))))
);

UPDATE attendance_records
SET user_id_on_device = substr('00000000' || user_id_on_device, -8)
WHERE length(user_id_on_device) BETWEEN 6 AND 7
  AND user_id_on_device NOT GLOB '*[^0-9]*';

UPDATE employees
SET user_id_on_device = substr('00000000' || user_id_on_device, -8)
WHERE length(user_id_on_device) BETWEEN 6 AND 7
  AND user_id_on_device NOT GLOB '*[^0-9]*';
