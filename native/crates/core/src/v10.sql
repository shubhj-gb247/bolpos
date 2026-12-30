-- Other computers that work through this one, and what each may do. The secret is half of its code, see crates/link.
CREATE TABLE devices (id TEXT PRIMARY KEY, name TEXT NOT NULL, role TEXT NOT NULL, secret TEXT NOT NULL);
-- Things only this computer may read, such as the key for the online AI. They are never part of the state.
CREATE TABLE secrets (name TEXT PRIMARY KEY, value TEXT NOT NULL);
-- The number on the vendor's bill, so the same bill is not put in stock twice.
ALTER TABLE purchases ADD COLUMN bill_no TEXT NOT NULL DEFAULT '';
