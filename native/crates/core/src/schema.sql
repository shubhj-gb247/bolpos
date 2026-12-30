CREATE TABLE settings (id INTEGER PRIMARY KEY CHECK (id = 1), json TEXT NOT NULL);
-- Stock is in thousandths of the unit (grams for kg, ml for litres), so it is exact.
CREATE TABLE ingredients (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, unit TEXT NOT NULL, stock INTEGER NOT NULL, low INTEGER NOT NULL);
CREATE TABLE menu (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, cat TEXT NOT NULL, price INTEGER NOT NULL CHECK (price >= 0), gst INTEGER NOT NULL, aliases TEXT NOT NULL DEFAULT '');
CREATE TABLE recipe (item INTEGER NOT NULL REFERENCES menu(id), ing INTEGER NOT NULL REFERENCES ingredients(id), qty INTEGER NOT NULL, PRIMARY KEY (item, ing));
CREATE TABLE orders (
  id INTEGER PRIMARY KEY, key TEXT NOT NULL, opened_at INTEGER NOT NULL, day TEXT NOT NULL,
  bill_no INTEGER UNIQUE, paid_at INTEGER, mode TEXT, total INTEGER, totals TEXT
);
CREATE UNIQUE INDEX one_open_order ON orders(key) WHERE bill_no IS NULL;
-- Name and price are copied in, so a later menu change never alters an old bill. "sent" is what the kitchen knows.
CREATE TABLE lines (
  order_id INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE, item INTEGER NOT NULL REFERENCES menu(id),
  name TEXT NOT NULL, price INTEGER NOT NULL, gst INTEGER NOT NULL,
  qty INTEGER NOT NULL CHECK (qty >= 0), sent INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (order_id, item)
);
-- No link to orders: a ticket stays on record even when its order is cancelled.
CREATE TABLE kots (no INTEGER PRIMARY KEY, key TEXT NOT NULL, at INTEGER NOT NULL, lines TEXT NOT NULL);
CREATE TABLE stock_moves (id INTEGER PRIMARY KEY, ing INTEGER NOT NULL REFERENCES ingredients(id), qty INTEGER NOT NULL, why TEXT NOT NULL, at INTEGER NOT NULL);
