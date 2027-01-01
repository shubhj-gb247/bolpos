-- Duty times: seven days from Monday, each [start, end] in minutes after midnight, or null for a day off. Empty when not set.
ALTER TABLE staff ADD COLUMN duty TEXT NOT NULL DEFAULT '';
-- Check-in and check-out on the staff member's own phone. Only the distance to the restaurant is kept, in metres, never the place.
CREATE TABLE attendance (id INTEGER PRIMARY KEY, staff INTEGER NOT NULL REFERENCES staff(id), came INTEGER NOT NULL, came_far INTEGER, went INTEGER, went_far INTEGER);
CREATE INDEX attendance_staff ON attendance(staff, came);
-- Whose phone it is, for the staff app. 0 is nobody's.
ALTER TABLE devices ADD COLUMN staff INTEGER NOT NULL DEFAULT 0;
-- It has connected once. The code of an owner's phone is not shown again after that.
ALTER TABLE devices ADD COLUMN used INTEGER NOT NULL DEFAULT 0;
