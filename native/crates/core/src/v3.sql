-- Menu editing, discounts, split payments and refunds. A new shop runs this right after schema.sql.
ALTER TABLE menu ADD COLUMN off INTEGER NOT NULL DEFAULT 0;
-- A removed dish stays as a row because old bills point to it.
ALTER TABLE menu ADD COLUMN gone INTEGER NOT NULL DEFAULT 0;
ALTER TABLE orders ADD COLUMN discount TEXT NOT NULL DEFAULT '"None"';
-- One row for each part of a payment. A refund is a negative amount.
CREATE TABLE payments (id INTEGER PRIMARY KEY, order_id INTEGER NOT NULL REFERENCES orders(id), mode TEXT NOT NULL, amount INTEGER NOT NULL, note TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL);
CREATE INDEX payments_of ON payments(order_id);
INSERT INTO payments (order_id, mode, amount, at) SELECT id, mode, total, paid_at FROM orders WHERE bill_no IS NOT NULL AND total > 0;
CREATE INDEX orders_paid ON orders(paid_at);
