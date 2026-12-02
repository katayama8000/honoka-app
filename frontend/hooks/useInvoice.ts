import { useAtom } from "jotai";
import { useCallback, useState } from "react";
import { mutateHouseholdApi, readHouseholdApi } from "@/lib/honokaApi";
import type { Invoice } from "@/types/Row";
import { type InvoiceWithBalance, invoicesAtom } from "../state/invoice.state";

export const useInvoice = () => {
  const [invoices, setInvoices] = useAtom(invoicesAtom);
  const [isRefreshing, setIsRefreshing] = useState(false);

  const fetchActiveInvoiceByCoupleId = useCallback(async (coupleId: Invoice["couple_id"]) => {
    try {
      return (await readHouseholdApi<Invoice | null>(coupleId, "/invoices/active")) ?? undefined;
    } catch (error) {
      console.error("Error fetching active invoice:", error);
      return undefined;
    }
  }, []);

  const fetchInvoicesWithBalancesByCoupleId = useCallback(
    async (coupleId: Invoice["couple_id"]) => {
      setIsRefreshing(true);
      try {
        const data = await readHouseholdApi<InvoiceWithBalance[]>(coupleId, "/invoices");
        setInvoices(data);
        return data;
      } catch (error) {
        console.error("Error fetching invoices with balances:", error);
        return null;
      } finally {
        setIsRefreshing(false);
      }
    },
    [setInvoices],
  );

  const closeMonth = async (coupleId: Invoice["couple_id"], invoiceId: Invoice["id"]): Promise<Invoice> => {
    const response = await mutateHouseholdApi(coupleId, `/invoices/${invoiceId}/close`, "POST");
    return response.json();
  };

  return { invoices, isRefreshing, closeMonth, fetchActiveInvoiceByCoupleId, fetchInvoicesWithBalancesByCoupleId };
};
