import { useRouter } from "expo-router";
import { useAtom, useStore } from "jotai";
import { useCallback, useEffect, useRef, useState } from "react";
import { ToastAndroid } from "react-native";
import { mutateHouseholdApi, readHouseholdApi } from "@/lib/honokaApi";
import type { Payment } from "@/types/Row";
import { coupleIdAtom } from "../state/couple.state";
import { activeInvoiceAtom } from "../state/invoice.state";
import { paymentsAtom } from "../state/payment.state";

export const usePayment = (loadActiveInvoice = false) => {
  const [payments, setPayments] = useAtom(paymentsAtom);
  const [isRefreshing, setIsRefreshing] = useState<boolean>(false);
  const [isLoading, setIsLoading] = useState<boolean>(false);
  const [item, setItem] = useState<string | null>(null);
  const [amount, setAmount] = useState<number | null>(null);
  const [memo, setMemo] = useState<string | null>(null);
  const [isHalfPrice, setIsHalfPrice] = useState<boolean>(false);
  const isInitialLoad = useRef(true);
  const store = useStore();
  const [coupleId] = useAtom(coupleIdAtom);
  const { back } = useRouter();
  const [activeInvoice] = useAtom(activeInvoiceAtom);

  const resetForm = () => {
    setItem(null);
    setAmount(null);
    setMemo(null);
    setIsHalfPrice(false);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: dependencies are intentionally limited
  const addPayment = useCallback(
    async (payment: Pick<Payment, "item" | "amount" | "memo">): Promise<boolean> => {
      if (!payment.item || !payment.amount) {
        alert("Please enter both name and amount.");
        return false;
      }

      if (!coupleId) {
        alert("coupleId is not found");
        return false;
      }
      try {
        await mutateHouseholdApi(coupleId, "/payments", "POST", payment);
        ToastAndroid?.show("投稿した", ToastAndroid.SHORT);
        resetForm();
        back();
        return true;
      } catch (error) {
        console.error(error);
        alert("An error occurred. Please try again.");
        return false;
      }
    },
    [back, coupleId],
  );

  const fetchPaymentsAllByMonthlyInvoiceId = useCallback(
    async (monthlyInvoiceId: Payment["monthly_invoice_id"]) => {
      if (!coupleId) return;
      setIsRefreshing(true);
      try {
        const data = await readHouseholdApi<Payment[]>(coupleId, `/invoices/${monthlyInvoiceId}/payments`);
        if (store.get(coupleIdAtom) === coupleId && store.get(activeInvoiceAtom)?.id === monthlyInvoiceId) {
          setPayments(data);
        }
        return data;
      } catch (error) {
        console.error(error);
        alert("An error occurred. Please try again.");
      } finally {
        setIsRefreshing(false);
      }
    },
    [coupleId, setPayments, store],
  );

  useEffect(() => {
    if (!loadActiveInvoice || !activeInvoice) return;
    if (isInitialLoad.current) setIsLoading(true);
    void fetchPaymentsAllByMonthlyInvoiceId(activeInvoice.id).finally(() => {
      isInitialLoad.current = false;
      setIsLoading(false);
    });
  }, [activeInvoice, fetchPaymentsAllByMonthlyInvoiceId, loadActiveInvoice]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: dependencies are intentionally limited
  const updatePayment = useCallback(
    async (id: Payment["id"], payment: Pick<Payment, "item" | "amount" | "memo">): Promise<boolean> => {
      if (!coupleId) return false;
      try {
        await mutateHouseholdApi(coupleId, `/payments/${id}`, "PATCH", payment);
        ToastAndroid?.show("更新した", ToastAndroid.SHORT);
        resetForm();
        back();
        return true;
      } catch (error) {
        console.error(error);
        alert("An error occurred. Please try again.");
        return false;
      }
    },
    [back, coupleId],
  );

  const deletePayment = useCallback(
    async (id: Payment["id"]): Promise<boolean> => {
      if (!coupleId) return false;
      try {
        await mutateHouseholdApi(coupleId, `/payments/${id}`, "DELETE");
        return true;
      } catch (error) {
        console.error(error);
        alert("An error occurred. Please try again.");
        return false;
      }
    },
    [coupleId],
  );

  const calculateInvoiceBalance = useCallback(
    async (monthlyInvoiceId: Payment["monthly_invoice_id"]) => {
      if (!coupleId) return 0;
      try {
        const result = await readHouseholdApi<{ balance: number }>(coupleId, `/invoices/${monthlyInvoiceId}/balance`);
        return result.balance;
      } catch (error) {
        console.error("Error fetching invoice balance:", error);
        return 0;
      }
    },
    [coupleId],
  );

  return {
    addPayment,
    amount,
    calculateInvoiceBalance,
    deletePayment,
    fetchPaymentsAllByMonthlyInvoiceId,
    isLoading,
    isRefreshing,
    item,
    memo,
    payments,
    setAmount,
    setItem,
    setMemo,
    updatePayment,
    isHalfPrice,
    setIsHalfPrice,
  };
};
