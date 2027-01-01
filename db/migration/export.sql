-- Run in the Supabase SQL editor and save the one value it returns as db/migration/data/export.json.
-- It only reads. The result has personal data and password hashes: never commit or share it.
select json_build_object(
  'development', json_build_object(
    'users', coalesce((select json_agg(t order by t.id) from public.dev_users t), '[]'),
    'couples', coalesce((select json_agg(t order by t.id) from public.dev_couples t), '[]'),
    'monthly_invoices', coalesce((select json_agg(t order by t.id) from public.dev_monthly_invoices t), '[]'),
    'payments', coalesce((select json_agg(t order by t.id) from public.dev_payments t), '[]'),
    'couple_subscriptions', coalesce((select json_agg(t order by t.id) from public.dev_couple_subscriptions t), '[]'),
    'recurring_payment_owners', coalesce((
      select json_agg(json_build_object(
        'couple_id', household_id, 'rent_payer_member', rent_payer_member
      ))
      from public.honoka_recurring_payment_owners where preview = true
    ), '[]')
  ),
  'production', json_build_object(
    'users', coalesce((select json_agg(t order by t.id) from public.users t), '[]'),
    'couples', coalesce((select json_agg(t order by t.id) from public.couples t), '[]'),
    'monthly_invoices', coalesce((select json_agg(t order by t.id) from public.monthly_invoices t), '[]'),
    'payments', coalesce((select json_agg(t order by t.id) from public.payments t), '[]'),
    'couple_subscriptions', coalesce((select json_agg(t order by t.id) from public.couple_subscriptions t), '[]'),
    'recurring_payment_owners', coalesce((
      select json_agg(json_build_object(
        'couple_id', household_id, 'rent_payer_member', rent_payer_member
      ))
      from public.honoka_recurring_payment_owners where preview = false
    ), '[]')
  ),
  'accounts', (
    select json_agg(json_build_object(
      'id', id, 'email', email, 'verified', email_confirmed_at is not null,
      'password_hash', encrypted_password
    ))
    from auth.users
  )
) as export;
