import { fetchHouseholdId, requireHonokaApiUrl } from "@/lib/honokaApi";

const fetchCoupleId = () => fetchHouseholdId(requireHonokaApiUrl());

export const useCouple = () => {
  return { fetchCoupleId };
};
