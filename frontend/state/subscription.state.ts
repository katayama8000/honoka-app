import { atom } from "jotai";
import type { Subscription } from "@/types/Row";

export type SubscriptionSnapshot = {
  subscriptions: Subscription[];
  myAmount: number;
  partnerAmount: number;
  total: number;
};

export const subscriptionsAtom = atom<{ coupleId: number; userId: string; data: SubscriptionSnapshot } | null>(null);
