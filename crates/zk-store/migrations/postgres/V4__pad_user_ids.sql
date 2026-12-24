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

DELETE FROM attendance_records a
USING attendance_records other
WHERE other.device_ip = a.device_ip
  AND other.device_port = a.device_port
  AND other.timestamp = a.timestamp
  AND other.status = a.status
  AND other.punch = a.punch
  AND (CASE WHEN other.user_id_on_device ~ '^[0-9]{6,7}$'
            THEN lpad(other.user_id_on_device, 8, '0')
            ELSE other.user_id_on_device END)
    = (CASE WHEN a.user_id_on_device ~ '^[0-9]{6,7}$'
            THEN lpad(a.user_id_on_device, 8, '0')
            ELSE a.user_id_on_device END)
  AND (other.created_at < a.created_at
       OR (other.created_at = a.created_at AND other.id < a.id));

DELETE FROM employees e
USING employees other
WHERE other.device_ip = e.device_ip
  AND other.device_port = e.device_port
  AND (CASE WHEN other.user_id_on_device ~ '^[0-9]{6,7}$'
            THEN lpad(other.user_id_on_device, 8, '0')
            ELSE other.user_id_on_device END)
    = (CASE WHEN e.user_id_on_device ~ '^[0-9]{6,7}$'
            THEN lpad(e.user_id_on_device, 8, '0')
            ELSE e.user_id_on_device END)
  AND ((other.name <> '' AND e.name = '')
       OR ((other.name <> '') = (e.name <> '')
           AND (other.modified_at > e.modified_at
                OR (other.modified_at = e.modified_at
                    AND other.user_id_on_device > e.user_id_on_device))));

UPDATE attendance_records
SET user_id_on_device = lpad(user_id_on_device, 8, '0')
WHERE user_id_on_device ~ '^[0-9]{6,7}$';

UPDATE employees
SET user_id_on_device = lpad(user_id_on_device, 8, '0')
WHERE user_id_on_device ~ '^[0-9]{6,7}$';
