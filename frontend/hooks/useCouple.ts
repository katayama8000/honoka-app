import { couples_table } from "@/constants/Table";
import { fetchHouseholdId, honokaApiUrl } from "@/lib/honokaApi";
import { supabase } from "@/lib/supabase";
import type { Couple } from "@/types/Row";

export const useCouple = () => {
  const fetchCoupleIdByUserId = async (user_id: Couple["user1_id"] | Couple["user2_id"]) => {
    if (honokaApiUrl) return fetchHouseholdId(honokaApiUrl);

    // Use Supabase directly until the API is configured for this app environment.
    const user1 = await supabase.from(couples_table).select("id").eq("user1_id", user_id).single();
    const user2 = await supabase.from(couples_table).select("id").eq("user2_id", user_id).single();

    return user1.data?.id || user2.data?.id;
  };

  return { fetchCoupleIdByUserId };
};
