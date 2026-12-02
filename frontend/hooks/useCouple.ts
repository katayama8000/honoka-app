import { fetchHouseholdId, requireHonokaApiUrl } from "@/lib/honokaApi";

export const useCouple = () => {
  const fetchCoupleId = async () => fetchHouseholdId(requireHonokaApiUrl());
  return { fetchCoupleId };
};
