import { useAtom } from "jotai";
import { useCallback, useEffect, useState } from "react";
import { ToastAndroid } from "react-native";
import { couple_subscriptions_table } from "@/constants/Table";
import { supabase } from "@/lib/supabase";
import type { Subscription } from "@/types/Row";
import { coupleIdAtom } from "../state/couple.state";
import { subscriptionsAtom } from "../state/subscription.state";
import { userAtom } from "../state/user.state";

export const useSubscription = () => {
  const [subscriptions, setSubscriptions] = useAtom(subscriptionsAtom);
  const [isLoading, setIsLoading] = useState<boolean>(false);
  const [isRefreshing, setIsRefreshing] = useState<boolean>(false);
  const [coupleId] = useAtom(coupleIdAtom);
  const [user] = useAtom(userAtom);

  // サブスクリプション一覧を取得
  const fetchSubscriptions = useCallback(async (): Promise<void> => {
    if (!coupleId) return;

    try {
      setIsLoading(true);
      const { data, error } = await supabase
        .from(couple_subscriptions_table)
        .select("*")
        .eq("couple_id", coupleId)
        .eq("is_active", true)
        .order("created_at", { ascending: false });

      if (error) {
        console.error("Error fetching subscriptions:", error);
        ToastAndroid.show("サブスクリプションの取得に失敗しました", ToastAndroid.SHORT);
        return;
      }

      setSubscriptions(data || []);
    } catch (error) {
      console.error("Error fetching subscriptions:", error);
      ToastAndroid.show("サブスクリプションの取得に失敗しました", ToastAndroid.SHORT);
    } finally {
      setIsLoading(false);
    }
  }, [coupleId, setSubscriptions]);

  // カップルIDが変更されたらサブスクリプション一覧を取得
  useEffect(() => {
    if (coupleId) {
      fetchSubscriptions();
    }
  }, [coupleId, fetchSubscriptions]);

  // パラメータを受け取るサブスクリプション追加関数
  const addSubscriptionWithData = useCallback(
    async (subscriptionData: {
      service_name: string;
      monthly_amount: number;
      billing_cycle: Subscription["billing_cycle"];
      next_billing_date: string;
    }): Promise<boolean> => {
      if (!coupleId) {
        ToastAndroid?.show("カップルIDが見つかりません", ToastAndroid.SHORT);
        return false;
      }

      if (!user?.id) {
        ToastAndroid?.show("ユーザー情報が見つかりません", ToastAndroid.SHORT);
        return false;
      }

      try {
        setIsLoading(true);
        const { data, error } = await supabase
          .from(couple_subscriptions_table)
          .insert({
            couple_id: coupleId,
            service_name: subscriptionData.service_name,
            monthly_amount: subscriptionData.monthly_amount,
            billing_cycle: subscriptionData.billing_cycle,
            next_billing_date: subscriptionData.next_billing_date,
            is_active: true,
            user_id: user.user_id,
          })
          .select()
          .single();

        if (error) {
          console.error("Error adding subscription:", error);
          ToastAndroid?.show("サブスクリプションの追加に失敗しました", ToastAndroid.SHORT);
          return false;
        }

        setSubscriptions((prev) => [data, ...prev]);
        ToastAndroid?.show("サブスクリプションを追加しました", ToastAndroid.SHORT);
        return true;
      } catch (error) {
        console.error("Error adding subscription:", error);
        ToastAndroid?.show("サブスクリプションの追加に失敗しました", ToastAndroid.SHORT);
        return false;
      } finally {
        setIsLoading(false);
      }
    },
    [coupleId, user?.id, user?.user_id, setSubscriptions],
  );

  // サブスクリプションを更新
  const updateSubscription = useCallback(
    async (
      id: number,
      updates: Partial<Pick<Subscription, "service_name" | "monthly_amount" | "billing_cycle" | "next_billing_date">>,
    ): Promise<boolean> => {
      try {
        setIsLoading(true);
        const { data, error } = await supabase
          .from(couple_subscriptions_table)
          .update(updates)
          .eq("id", id)
          .select()
          .single();

        if (error) {
          console.error("Error updating subscription:", error);
          ToastAndroid?.show("サブスクリプションの更新に失敗しました", ToastAndroid.SHORT);
          return false;
        }

        setSubscriptions((prev) => prev.map((sub) => (sub.id === id ? data : sub)));
        ToastAndroid?.show("サブスクリプションを更新しました", ToastAndroid.SHORT);
        return true;
      } catch (error) {
        console.error("Error updating subscription:", error);
        ToastAndroid?.show("サブスクリプションの更新に失敗しました", ToastAndroid.SHORT);
        return false;
      } finally {
        setIsLoading(false);
      }
    },
    [setSubscriptions],
  );

  // サブスクリプションを削除（論理削除）
  const deleteSubscription = useCallback(
    async (id: number): Promise<boolean> => {
      try {
        setIsLoading(true);
        const { count, error } = await supabase
          .from(couple_subscriptions_table)
          .update({ is_active: false }, { count: "exact" })
          .eq("id", id)
          .eq("is_active", true);

        if (error || count !== 1) {
          console.error("Error deleting subscription:", error);
          ToastAndroid?.show("サブスクリプションの削除に失敗しました", ToastAndroid.SHORT);
          return false;
        }

        setSubscriptions((prev) => prev.filter((sub) => sub.id !== id));
        ToastAndroid?.show("サブスクリプションを削除しました", ToastAndroid.SHORT);
        return true;
      } catch (error) {
        console.error("Error deleting subscription:", error);
        ToastAndroid?.show("サブスクリプションの削除に失敗しました", ToastAndroid.SHORT);
        return false;
      } finally {
        setIsLoading(false);
      }
    },
    [setSubscriptions],
  );

  // リフレッシュ処理
  const refreshSubscriptions = useCallback(async (): Promise<void> => {
    setIsRefreshing(true);
    await fetchSubscriptions();
    setIsRefreshing(false);
  }, [fetchSubscriptions]);

  // 自分の月額合計を計算
  const getMyMonthlyAmount = useCallback((): number => {
    return subscriptions
      .filter((sub) => sub.user_id === user?.user_id)
      .reduce((total, sub) => {
        const monthlyAmount = sub.billing_cycle === "yearly" ? Math.round(sub.monthly_amount / 12) : sub.monthly_amount;
        return total + monthlyAmount;
      }, 0);
  }, [subscriptions, user?.user_id]);

  // パートナーの月額合計を計算
  const getPartnerMonthlyAmount = useCallback((): number => {
    return subscriptions
      .filter((sub) => sub.user_id !== user?.user_id)
      .reduce((total, sub) => {
        const monthlyAmount = sub.billing_cycle === "yearly" ? Math.round(sub.monthly_amount / 12) : sub.monthly_amount;
        return total + monthlyAmount;
      }, 0);
  }, [subscriptions, user?.user_id]);

  // 月額の詳細情報を取得
  const getMonthlyAmountBreakdown = useCallback(() => {
    const myAmount = getMyMonthlyAmount();
    const partnerAmount = getPartnerMonthlyAmount();
    const total = myAmount + partnerAmount;

    return {
      myAmount,
      partnerAmount,
      total,
    };
  }, [getMyMonthlyAmount, getPartnerMonthlyAmount]);

  return {
    subscriptions,
    isLoading,
    isRefreshing,
    addSubscriptionWithData,
    updateSubscription,
    deleteSubscription,
    refreshSubscriptions,
    getMonthlyAmountBreakdown,
  };
};
