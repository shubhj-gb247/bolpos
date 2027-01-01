-- Orders taken by Partner. The rest of the order is an ordinary takeaway in "orders".
-- how: '' until chosen, then 'Cash' or 'UPI'. after_id: the order this one was added to.
CREATE TABLE partner (order_id INTEGER PRIMARY KEY REFERENCES orders(id) ON DELETE CASCADE, how TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '', after_id INTEGER, at INTEGER NOT NULL);
