-- Other names people say for an ingredient, like the ones a dish has.
ALTER TABLE ingredients ADD COLUMN aliases TEXT NOT NULL DEFAULT '';
-- The supplier's bill for goods that were told by voice, as JPEG in base64. Deleted together with the row in `said`.
CREATE TABLE photos (said INTEGER PRIMARY KEY REFERENCES said(id) ON DELETE CASCADE, jpeg TEXT NOT NULL);
-- What waits for the owner (state 'owner'), as JSON: goods that came without a bill.
ALTER TABLE said ADD COLUMN moves TEXT NOT NULL DEFAULT '';
