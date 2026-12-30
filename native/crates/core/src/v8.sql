-- Barcodes. The same bottle can be a dish on the bill and a pack that comes into stock.
CREATE TABLE dish_codes (code TEXT PRIMARY KEY, item INTEGER NOT NULL UNIQUE REFERENCES menu(id));
-- qty: what one pack adds, in thousandths of the unit.
CREATE TABLE pack_codes (code TEXT PRIMARY KEY, ing INTEGER NOT NULL REFERENCES ingredients(id), qty INTEGER NOT NULL);
