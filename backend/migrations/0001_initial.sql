-- One database per environment. Timestamps are UTC text, as the API returns them.
CREATE TABLE users (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%f', 'now')),
  user_id TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  expo_push_token TEXT NOT NULL
) STRICT;

CREATE TABLE couples (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%f', 'now')),
  user1_id TEXT NOT NULL REFERENCES users (user_id),
  user2_id TEXT NOT NULL REFERENCES users (user_id)
) STRICT;

CREATE TABLE monthly_invoices (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%f', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%f', 'now')),
  couple_id INTEGER NOT NULL REFERENCES couples (id),
  year INTEGER NOT NULL,
  month INTEGER NOT NULL CHECK (month BETWEEN 1 AND 12),
  active INTEGER NOT NULL CHECK (active IN (0, 1)),
  is_paid INTEGER NOT NULL CHECK (is_paid IN (0, 1))
) STRICT;
CREATE INDEX monthly_invoices_by_period ON monthly_invoices (couple_id, year, month);
CREATE UNIQUE INDEX one_active_invoice_per_couple ON monthly_invoices (couple_id) WHERE active = 1;

CREATE TABLE payments (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%f', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%f', 'now')),
  deleted_at TEXT,
  monthly_invoice_id INTEGER NOT NULL REFERENCES monthly_invoices (id),
  owner_id TEXT NOT NULL,
  item TEXT NOT NULL,
  amount INTEGER NOT NULL,
  memo TEXT
) STRICT;
CREATE INDEX payments_by_invoice ON payments (monthly_invoice_id);

CREATE TABLE couple_subscriptions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%f', 'now')),
  couple_id INTEGER NOT NULL REFERENCES couples (id),
  user_id TEXT NOT NULL,
  service_name TEXT NOT NULL,
  monthly_amount INTEGER NOT NULL,
  billing_cycle TEXT NOT NULL CHECK (billing_cycle IN ('monthly', 'yearly')),
  next_billing_date TEXT NOT NULL,
  is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
) STRICT;
CREATE INDEX couple_subscriptions_by_couple ON couple_subscriptions (couple_id);

-- Which member pays the rent added at month close. The other member pays for fuel.
CREATE TABLE recurring_payment_owners (
  couple_id INTEGER PRIMARY KEY REFERENCES couples (id),
  rent_payer_member INTEGER NOT NULL CHECK (rent_payer_member IN (1, 2))
) STRICT;
