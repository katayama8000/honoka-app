import { supabase } from "@/lib/supabase";
import type { User } from "@/types/Row";

export const honokaApiUrl = process.env.EXPO_PUBLIC_HONOKA_API_URL?.trim().replace(/\/+$/, "");

const requestApi = async (apiUrl: string, path: string, init?: RequestInit) => {
  const { data, error } = await supabase.auth.getSession();
  if (error) throw error;
  if (!data.session) throw new Error("Sign in before calling the Honoka API.");

  const headers = new Headers(init?.headers);
  headers.set("Authorization", `Bearer ${data.session.access_token}`);
  return fetch(`${apiUrl}${path}`, { ...init, headers });
};

const fetchApi = async (apiUrl: string, path: string): Promise<unknown> => {
  const response = await requestApi(apiUrl, path);
  if (response.status === 404) return undefined;
  if (!response.ok) throw new Error(`Honoka API request failed (HTTP ${response.status}).`);
  return response.json();
};

export const fetchHouseholdId = async (apiUrl: string) => {
  const household = (await fetchApi(apiUrl, "/v1/household")) as { couple_id?: number } | undefined;
  if (household === undefined) return;
  if (!Number.isSafeInteger(household?.couple_id)) throw new Error("The API returned an invalid household ID.");
  return household.couple_id;
};

const fetchProfile = async (apiUrl: string, path: string): Promise<User | undefined> => {
  const response = await requestApi(apiUrl, path).catch((error: unknown) => {
    throw new Error("Honoka APIに接続できませんでした。", { cause: error });
  });
  if (response.status === 404) {
    const body = await response.json().catch(() => null);
    if (body?.error === "profile_not_found" || body?.error === "household_not_found") return;
  }
  if (response.status === 401) {
    throw new Error("Honoka APIがログインセッションを確認できませんでした。");
  }
  if (!response.ok) {
    throw new Error(`Honoka APIでプロフィールを取得できませんでした（HTTP ${response.status}）。`);
  }
  const profile = (await response.json().catch(() => null)) as User | null;
  if (
    !profile ||
    !Number.isSafeInteger(profile.id) ||
    typeof profile.user_id !== "string" ||
    typeof profile.name !== "string" ||
    typeof profile.created_at !== "string" ||
    typeof profile.expo_push_token !== "string"
  ) {
    throw new Error("Honoka APIから有効なプロフィールを取得できませんでした。");
  }
  return profile;
};

export const fetchOwnProfile = (apiUrl: string) => fetchProfile(apiUrl, "/v1/me");

export const fetchHouseholdPartner = (apiUrl: string, coupleId: number) =>
  fetchProfile(apiUrl, `/v1/household/${coupleId}/partner`);

export const sendApiJson = async (apiUrl: string, path: string, method: "POST" | "PUT", body: object) => {
  const response = await requestApi(apiUrl, path, {
    method,
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`Honoka API request failed (HTTP ${response.status}).`);
};

export const requireHonokaApiUrl = () => {
  if (!honokaApiUrl) throw new Error("Honoka APIのURLが設定されていません（EXPO_PUBLIC_HONOKA_API_URL）。");
  return honokaApiUrl;
};

const requestHouseholdApi = async (householdId: number, path: string, init?: RequestInit) => {
  const response = await requestApi(requireHonokaApiUrl(), `/v1/household/${householdId}${path}`, init);
  if (!response.ok) throw new Error(`Honoka API request failed (HTTP ${response.status}).`);
  return response;
};

export const readHouseholdApi = async <T>(householdId: number, path: string): Promise<T> => {
  const response = await requestHouseholdApi(householdId, path);
  return response.json();
};

export const mutateHouseholdApi = (
  householdId: number,
  path: string,
  method: "POST" | "PATCH" | "DELETE",
  body?: object,
) =>
  requestHouseholdApi(householdId, path, {
    method,
    ...(body && { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }),
  });
