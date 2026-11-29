import { supabase } from "@/lib/supabase";

export const honokaApiUrl = process.env.EXPO_PUBLIC_HONOKA_API_URL?.trim().replace(/\/+$/, "");

export const fetchHouseholdId = async (apiUrl: string) => {
  const { data, error } = await supabase.auth.getSession();
  if (error) throw error;
  if (!data.session) throw new Error("Sign in before looking up your household.");

  const response = await fetch(`${apiUrl}/v1/household`, {
    headers: { Authorization: `Bearer ${data.session.access_token}` },
  });
  if (response.status === 404) return undefined;
  if (!response.ok) throw new Error(`Household lookup failed (HTTP ${response.status}).`);

  const { couple_id } = (await response.json()) as { couple_id: number };
  if (!Number.isSafeInteger(couple_id)) throw new Error("The API returned an invalid household ID.");
  return couple_id;
};
