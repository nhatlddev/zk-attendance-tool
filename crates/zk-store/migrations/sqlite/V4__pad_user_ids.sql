-- Pad numeric employee codes to 8 digits (00000734, not 734).
-- Some firmware reports attendance user ids numerically, dropping
-- leading zeros, while the employee directory keeps the full code;
-- the two forms never joined. Runtime normalization is configurable
-- via ZK_USER_ID_WIDTH (default 8); this migration fixes stored rows
-- to the same default width.
--
-- Padding can collide ('734' and '00000734' both stored): dedupe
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
      AND (CASE WHEN length(other.user_id_on_device) < 8
                 AND other.user_id_on_device NOT GLOB '*[^0-9]*'
                 AND length(other.user_id_on_device) > 0
                THEN substr('00000000' || other.user_id_on_device, -8)
                ELSE other.user_id_on_device END)
        = (CASE WHEN length(attendance_records.user_id_on_device) < 8
                 AND attendance_records.user_id_on_device NOT GLOB '*[^0-9]*'
                 AND length(attendance_records.user_id_on_device) > 0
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
      AND (CASE WHEN length(other.user_id_on_device) < 8
                 AND other.user_id_on_device NOT GLOB '*[^0-9]*'
                 AND length(other.user_id_on_device) > 0
                THEN substr('00000000' || other.user_id_on_device, -8)
                ELSE other.user_id_on_device END)
        = (CASE WHEN length(employees.user_id_on_device) < 8
                 AND employees.user_id_on_device NOT GLOB '*[^0-9]*'
                 AND length(employees.user_id_on_device) > 0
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
WHERE length(user_id_on_device) < 8
  AND length(user_id_on_device) > 0
  AND user_id_on_device NOT GLOB '*[^0-9]*';

UPDATE employees
SET user_id_on_device = substr('00000000' || user_id_on_device, -8)
WHERE length(user_id_on_device) < 8
  AND length(user_id_on_device) > 0
  AND user_id_on_device NOT GLOB '*[^0-9]*';
