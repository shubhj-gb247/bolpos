-- The bill was printed before payment, and nothing on it changed since.
ALTER TABLE orders ADD COLUMN billed INTEGER NOT NULL DEFAULT 0;
