export type Couple = {
  id: number;
  user1_id: string;
  user2_id: string;
  created_at: string;
};

export type Payment = {
  id: number;
  monthly_invoice_id: number;
  owner_id: string;
  item: string;
  amount: number;
  memo: string | null;
  created_at: string;
  updated_at: string;
  deleted_at: string | null;
};

export type Invoice = {
  id: number;
  couple_id: number;
  year: number;
  month: number;
  active: boolean;
  is_paid: boolean;
  created_at: string;
  updated_at: string;
};

export type User = {
  id: number;
  user_id: string;
  name: string;
  expo_push_token: string;
  created_at: string;
};

export type Subscription = {
  id: number;
  couple_id: number;
  user_id: string;
  service_name: string;
  monthly_amount: number;
  billing_cycle: "monthly" | "yearly";
  next_billing_date: string;
  is_active: boolean;
  created_at: string;
};
