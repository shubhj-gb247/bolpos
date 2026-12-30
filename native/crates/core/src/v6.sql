-- Expiry dates, prep items, vendors and purchase orders.
-- cost: paise for one kg, litre or piece, 0 when unknown. makes: what one batch of a prep item gives, 0 for one that is bought.
ALTER TABLE ingredients ADD COLUMN cost INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ingredients ADD COLUMN vendor INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ingredients ADD COLUMN makes INTEGER NOT NULL DEFAULT 0;
CREATE TABLE prep (made INTEGER NOT NULL REFERENCES ingredients(id), ing INTEGER NOT NULL REFERENCES ingredients(id), qty INTEGER NOT NULL, PRIMARY KEY (made, ing));
-- Only stock with a date is here. "left" of all batches is never more than the stock itself.
CREATE TABLE batches (id INTEGER PRIMARY KEY, ing INTEGER NOT NULL REFERENCES ingredients(id), left INTEGER NOT NULL, expires TEXT NOT NULL);
CREATE INDEX batches_of ON batches(ing, expires);
CREATE TABLE vendors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '', gone INTEGER NOT NULL DEFAULT 0);
-- Above 0: we owe the vendor more. Below 0: we paid.
CREATE TABLE dues (id INTEGER PRIMARY KEY, vendor INTEGER NOT NULL REFERENCES vendors(id), amount INTEGER NOT NULL, note TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX dues_of ON dues(vendor);
CREATE TABLE purchases (id INTEGER PRIMARY KEY, vendor INTEGER NOT NULL REFERENCES vendors(id), at INTEGER NOT NULL, lines TEXT NOT NULL, received_at INTEGER);
-- An expense that belongs to a vendor payment cannot be removed on its own.
ALTER TABLE expenses ADD COLUMN fixed INTEGER NOT NULL DEFAULT 0;
