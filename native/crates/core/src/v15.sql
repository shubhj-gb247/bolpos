-- Signing in, and who did what. The PIN is only kept as a salted hash. pages: a JSON list, or empty for the usual ones.
ALTER TABLE staff ADD COLUMN pin TEXT;
ALTER TABLE staff ADD COLUMN pages TEXT NOT NULL DEFAULT '';
-- Staff, Manager or Owner
ALTER TABLE staff ADD COLUMN job TEXT NOT NULL DEFAULT 'Staff';
-- doer: who was signed in. 0 nobody, -1 the owner, -2 the manager's phone, or else a row in `staff`. people.rs fills it in.
ALTER TABLE stock_moves ADD COLUMN doer INTEGER NOT NULL DEFAULT 0;
ALTER TABLE khata ADD COLUMN doer INTEGER NOT NULL DEFAULT 0;
ALTER TABLE payments ADD COLUMN doer INTEGER NOT NULL DEFAULT 0;
ALTER TABLE expenses ADD COLUMN doer INTEGER NOT NULL DEFAULT 0;
ALTER TABLE said ADD COLUMN doer INTEGER NOT NULL DEFAULT 0;
ALTER TABLE shifts ADD COLUMN doer INTEGER NOT NULL DEFAULT 0;
ALTER TABLE shifts ADD COLUMN closer INTEGER NOT NULL DEFAULT 0;
