-- Apply before deploying the API routes for payments and invoices.
begin;

create table if not exists public.honoka_recurring_payment_owners (
  preview boolean not null,
  household_id bigint not null,
  rent_payer_member smallint not null check (rent_payer_member in (1, 2)),
  primary key (preview, household_id)
);

alter table public.honoka_recurring_payment_owners enable row level security;
revoke all on public.honoka_recurring_payment_owners from public, anon, authenticated;

-- Preserve the payer assignments for the household previously identified by its member UUIDs.
with legacy(rent_payer, fuel_payer) as (
  values ('0f0ba5d1-9c4e-4d97-96f1-8e6645cb5497', '9b776e5e-0c4c-432b-beaa-b77f12e0e5f8')
), households as (
  select false as preview, id, user1_id, user2_id from public.couples
  union all
  select true as preview, id, user1_id, user2_id from public.dev_couples
)
insert into public.honoka_recurring_payment_owners (preview, household_id, rent_payer_member)
select preview, id, case when user1_id = rent_payer then 1 else 2 end
from households cross join legacy
where (user1_id, user2_id) in ((rent_payer, fuel_payer), (fuel_payer, rent_payer))
on conflict (preview, household_id) do nothing;

create or replace function public.honoka_add_payment(
  p_preview boolean,
  p_household bigint,
  p_item text,
  p_amount bigint,
  p_memo text
) returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
  caller uuid := auth.uid();
  prefix text := case when p_preview then 'dev_' else '' end;
  household_id bigint;
  active_invoices bigint[];
  payment_id bigint;
begin
  if caller is null then
    raise insufficient_privilege;
  end if;
  if p_preview is null or p_item is null or p_item = '' or octet_length(p_item) > 16384
     or octet_length(p_memo) > 16384 or p_amount is null or p_amount = 0
     or p_amount not between -9007199254740991 and 9007199254740991 then
    raise sqlstate 'PT400' using message = 'Invalid payment';
  end if;

  -- Use the same lock as month close so the payment always uses an active invoice.
  execute format(
    'select id from public.%I where id = $1 and ($2 in (user1_id, user2_id)) for update',
    prefix || 'couples'
  ) into household_id using p_household, caller::text;
  if household_id is null then
    raise insufficient_privilege;
  end if;

  execute format(
    'select array_agg(id) from public.%I where couple_id = $1 and active',
    prefix || 'monthly_invoices'
  ) into active_invoices using household_id;
  if coalesce(cardinality(active_invoices), 0) <> 1 then
    raise sqlstate 'PT409' using message = 'Expected one active invoice';
  end if;

  execute format(
    'insert into public.%I (monthly_invoice_id, item, amount, memo, owner_id)
     values ($1, $2, $3, $4, $5) returning id',
    prefix || 'payments'
  ) into payment_id using active_invoices[1], p_item, p_amount, p_memo, caller;

  return jsonb_build_object('id', payment_id);
end;
$$;

create or replace function public.honoka_close_month(
  p_preview boolean,
  p_household bigint,
  p_invoice bigint
) returns jsonb
language plpgsql
security definer
set search_path = ''
set timezone = 'UTC'
as $$
declare
  caller uuid := auth.uid();
  prefix text := case when p_preview then 'dev_' else '' end;
  household_id bigint;
  prior record;
  next_period date;
  active_invoices bigint[];
  successor jsonb;
  rent_owner uuid;
  fuel_owner uuid;
begin
  if caller is null then
    raise insufficient_privilege;
  end if;
  if p_preview is null then
    raise sqlstate 'PT400' using message = 'Missing environment';
  end if;

  execute format(
    'select c.id,
       (case r.rent_payer_member when 1 then c.user1_id when 2 then c.user2_id end)::uuid,
       (case r.rent_payer_member when 1 then c.user2_id when 2 then c.user1_id end)::uuid
     from public.%I c
     left join public.honoka_recurring_payment_owners r on r.household_id = c.id and r.preview = $3
     where c.id = $1 and $2 in (c.user1_id, c.user2_id) for update of c',
    prefix || 'couples'
  ) into household_id, rent_owner, fuel_owner using p_household, caller::text, p_preview;
  if household_id is null then
    raise insufficient_privilege;
  end if;

  execute format(
    'select id, month, year, active, is_paid from public.%I where couple_id = $1 and id = $2',
    prefix || 'monthly_invoices'
  ) into prior using household_id, p_invoice;
  if prior.id is null then
    raise sqlstate 'PT404' using message = 'Invoice not found';
  end if;

  next_period := (make_date(prior.year, prior.month, 1) + interval '1 month')::date;
  execute format(
    'select to_jsonb(i) from public.%I i where couple_id = $1 and year = $2 and month = $3',
    prefix || 'monthly_invoices'
  ) into successor using household_id, extract(year from next_period), extract(month from next_period);

  if not prior.active then
    -- A concurrent caller or retry with the same invoice receives the existing successor.
    if prior.is_paid and (successor->>'active')::boolean then
      return successor;
    end if;
    raise sqlstate 'PT409' using message = 'The active invoice changed';
  end if;

  execute format(
    'select array_agg(id) from public.%I where couple_id = $1 and active',
    prefix || 'monthly_invoices'
  ) into active_invoices using household_id;
  if cardinality(active_invoices) is distinct from 1 or successor is not null then
    raise sqlstate 'PT409' using message = 'The household invoice periods conflict';
  end if;

  execute format(
    'update public.%I set active = false, is_paid = true where id = $1',
    prefix || 'monthly_invoices'
  ) using prior.id;

  execute format(
    'insert into public.%I as i (couple_id, is_paid, active, month, year)
     values ($1, false, true, $2, $3) returning to_jsonb(i)',
    prefix || 'monthly_invoices'
  ) into successor using household_id, extract(month from next_period), extract(year from next_period);

  if rent_owner is not null then
    execute format(
      'insert into public.%I
        (monthly_invoice_id, item, amount, memo, owner_id, created_at, updated_at)
       values
        ($1, $2, 2000, $3, $4, $5, $5),
        ($1, $6, 26809, $7, $8, $5, $5)',
      prefix || 'payments'
    ) using (successor->>'id')::bigint, 'ガソリン', '自動追加', fuel_owner, next_period::timestamp,
      '家賃', E'自動追加 (68450+170-15000)/2 \n 振り込み手数料：170 家賃手当：15,000', rent_owner;
  end if;

  return successor;
end;
$$;

revoke execute on function public.honoka_add_payment(boolean, bigint, text, bigint, text) from public, anon;
revoke execute on function public.honoka_close_month(boolean, bigint, bigint) from public, anon;
grant execute on function public.honoka_add_payment(boolean, bigint, text, bigint, text) to authenticated;
grant execute on function public.honoka_close_month(boolean, bigint, bigint) to authenticated;

commit;
