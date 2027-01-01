-- Staff, how each of them sounds, and what they told Partner.
-- voice: the print of a voice as JSON numbers. It cannot be played back, and goes when the person is removed.
CREATE TABLE staff (id INTEGER PRIMARY KEY, name TEXT NOT NULL, voice TEXT, gone INTEGER NOT NULL DEFAULT 0);
-- state: '' only a note, 'asked' waits for a yes on Partner, 'counter' waits at the counter, 'saved', 'dropped'.
CREATE TABLE said (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, staff INTEGER REFERENCES staff(id), text TEXT NOT NULL, what TEXT NOT NULL DEFAULT '', amount INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL DEFAULT '');
CREATE INDEX said_at ON said(at);
ALTER TABLE expenses ADD COLUMN staff INTEGER REFERENCES staff(id);
