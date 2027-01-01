-- Khata, shifts and stock counting.
CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, phone TEXT NOT NULL DEFAULT '');
-- Above 0: the customer owes more. Below 0: they paid, or were refunded. The balance is the sum.
CREATE TABLE khata (id INTEGER PRIMARY KEY, customer INTEGER NOT NULL REFERENCES customers(id), amount INTEGER NOT NULL, order_id INTEGER REFERENCES orders(id), mode TEXT NOT NULL DEFAULT '', note TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX khata_of ON khata(customer);
CREATE INDEX khata_bill ON khata(order_id);
CREATE TABLE shifts (id INTEGER PRIMARY KEY, opened_at INTEGER NOT NULL, opening INTEGER NOT NULL, closed_at INTEGER, expected INTEGER, counted INTEGER, note TEXT NOT NULL DEFAULT '');
CREATE UNIQUE INDEX one_open_shift ON shifts((1)) WHERE closed_at IS NULL;
-- A removed ingredient stays as a row because old stock movements point to it.
ALTER TABLE ingredients ADD COLUMN gone INTEGER NOT NULL DEFAULT 0;
