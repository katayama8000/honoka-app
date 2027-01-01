WITH tables (position, name, count, total) AS (
  -- D1 allows five terms in a compound SELECT, so the tables and the invoices are separate.
  VALUES
    (1, 'users', (SELECT count(*) FROM users), NULL),
    (2, 'couples', (SELECT count(*) FROM couples), NULL),
    (3, 'recurring_payment_owners', (SELECT count(*) FROM recurring_payment_owners), NULL),
    (4, 'payments, deleted', (SELECT count(*) FROM payments WHERE deleted_at IS NOT NULL), NULL),
    (
      5, 'couple_subscriptions', (SELECT count(*) FROM couple_subscriptions),
      (SELECT coalesce(sum(monthly_amount), 0) FROM couple_subscriptions)
    )
),
-- The balance of each invoice, as the first member of the household sees it.
invoices (position, name, count, total) AS (
  SELECT
    5 + i.id, 'invoice ' || i.id, count(p.id),
    coalesce(sum(iif(p.owner_id = c.user1_id, p.amount, -p.amount)), 0)
  FROM monthly_invoices i
  JOIN couples c ON c.id = i.couple_id
  LEFT JOIN payments p ON p.monthly_invoice_id = i.id AND p.deleted_at IS NULL
  GROUP BY i.id
)
SELECT name, count, total FROM (SELECT * FROM tables UNION ALL SELECT * FROM invoices)
ORDER BY position
