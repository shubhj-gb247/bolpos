-- Orders from customers' own phones. No rows in guest_tables means it is turned off.
CREATE TABLE guest_tables (key TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE);
-- `code` names the order in the customer's link. state: 0 waits for the counter, 1 accepted, 2 refused.
CREATE TABLE guest_orders (id INTEGER PRIMARY KEY, code TEXT NOT NULL UNIQUE, key TEXT NOT NULL, items TEXT NOT NULL, at INTEGER NOT NULL, state INTEGER NOT NULL DEFAULT 0);
CREATE INDEX guest_waiting ON guest_orders(state) WHERE state = 0;
