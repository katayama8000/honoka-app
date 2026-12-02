import { useCallback } from "react";
import { fetchHouseholdPartner, fetchOwnProfile, requireHonokaApiUrl, sendApiJson } from "@/lib/honokaApi";
import type { Couple, User as TUser } from "@/types/Row";

export const useUser = () => {
  const fetchUser = useCallback(async (userId: TUser["user_id"]) => {
    try {
      const profile = await fetchOwnProfile(requireHonokaApiUrl());
      return profile?.user_id === userId ? profile : undefined;
    } catch (error) {
      console.error("Error loading the profile:", error);
      return undefined;
    }
  }, []);

  const updateExpoPushToken = async (expoPushToken: string) => {
    try {
      await sendApiJson(requireHonokaApiUrl(), "/v1/me/push-token", "PUT", { expo_push_token: expoPushToken });
    } catch (error) {
      console.error("Error registering the Expo push token:", error);
    }
  };

  const fetchPartner = useCallback(async (coupleId: Couple["id"]) => {
    try {
      return await fetchHouseholdPartner(requireHonokaApiUrl(), coupleId);
    } catch (error) {
      console.error("Error loading the partner profile:", error);
      return undefined;
    }
  }, []);

  return { fetchUser, fetchPartner, updateExpoPushToken };
};
