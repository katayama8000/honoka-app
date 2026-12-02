import { useAtom } from "jotai";
import { useCallback, useEffect, useState } from "react";
import { ToastAndroid } from "react-native";
import { mutateHouseholdApi, readHouseholdApi } from "@/lib/honokaApi";
import type { Subscription } from "@/types/Row";
import { coupleIdAtom } from "../state/couple.state";
import { type SubscriptionSnapshot, subscriptionsAtom } from "../state/subscription.state";
import { userAtom } from "../state/user.state";

type SubscriptionInput = Pick<Subscription, "service_name" | "monthly_amount" | "billing_cycle" | "next_billing_date">;

const emptySnapshot: SubscriptionSnapshot = { subscriptions: [], myAmount: 0, partnerAmount: 0, total: 0 };

export const useSubscription = () => {
  const [snapshot, setSnapshot] = useAtom(subscriptionsAtom);
  const [isLoading, setIsLoading] = useState(false);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [coupleId] = useAtom(coupleIdAtom);
  const [user] = useAtom(userAtom);
  const userId = user?.user_id;
  const data = snapshot?.coupleId === coupleId && snapshot.userId === userId ? snapshot.data : emptySnapshot;

  const fetchSubscriptions = useCallback(async () => {
    if (!coupleId || !userId) return;
    try {
      setIsLoading(true);
      const data = await readHouseholdApi<SubscriptionSnapshot>(coupleId, "/subscriptions");
      setSnapshot({ coupleId, userId, data });
    } catch (error) {
      console.error("Error fetching subscriptions:", error);
      ToastAndroid?.show("サブスクリプションの取得に失敗しました", ToastAndroid.SHORT);
    } finally {
      setIsLoading(false);
    }
  }, [coupleId, userId, setSnapshot]);

  useEffect(() => {
    // oxlint-disable-next-line react/set-state-in-effect -- The request sets loading until the API responds.
    void fetchSubscriptions();
  }, [fetchSubscriptions]);

  const saveSubscription = useCallback(
    async (path: string, method: "POST" | "PATCH" | "DELETE", action: string, body?: SubscriptionInput) => {
      if (!coupleId || !userId) return false;
      setIsLoading(true);
      try {
        await mutateHouseholdApi(coupleId, path, method, body);
        await fetchSubscriptions();
        ToastAndroid?.show(`サブスクリプションを${action}しました`, ToastAndroid.SHORT);
        return true;
      } catch (error) {
        console.error(`Subscription request failed (${method}):`, error);
        ToastAndroid?.show(`サブスクリプションの${action}に失敗しました`, ToastAndroid.SHORT);
        return false;
      } finally {
        setIsLoading(false);
      }
    },
    [coupleId, userId, fetchSubscriptions],
  );

  const addSubscriptionWithData = useCallback(
    (input: SubscriptionInput) => saveSubscription("/subscriptions", "POST", "追加", input),
    [saveSubscription],
  );

  const updateSubscription = useCallback(
    (id: number, input: SubscriptionInput) => saveSubscription(`/subscriptions/${id}`, "PATCH", "更新", input),
    [saveSubscription],
  );

  const deleteSubscription = useCallback(
    (id: number) => saveSubscription(`/subscriptions/${id}`, "DELETE", "削除"),
    [saveSubscription],
  );

  const refreshSubscriptions = useCallback(async () => {
    setIsRefreshing(true);
    try {
      await fetchSubscriptions();
    } finally {
      setIsRefreshing(false);
    }
  }, [fetchSubscriptions]);

  const getMonthlyAmountBreakdown = useCallback(
    () => ({ myAmount: data.myAmount, partnerAmount: data.partnerAmount, total: data.total }),
    [data.myAmount, data.partnerAmount, data.total],
  );

  return {
    subscriptions: data.subscriptions,
    isLoading,
    isRefreshing,
    addSubscriptionWithData,
    updateSubscription,
    deleteSubscription,
    refreshSubscriptions,
    getMonthlyAmountBreakdown,
  };
};
