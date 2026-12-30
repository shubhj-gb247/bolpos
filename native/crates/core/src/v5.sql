-- Kitchen screen and daily expenses. Tickets from before this version count as done.
ALTER TABLE kots ADD COLUMN ready_at INTEGER;
UPDATE kots SET ready_at = at;
CREATE INDEX kots_waiting ON kots(ready_at);
CREATE TABLE expenses (id INTEGER PRIMARY KEY, what TEXT NOT NULL, amount INTEGER NOT NULL, mode TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX expenses_at ON expenses(at);
