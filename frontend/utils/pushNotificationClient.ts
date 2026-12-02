import { honokaApiUrl, sendApiJson } from "@/lib/honokaApi";

type SubscriptionAction = "added" | "updated" | "deleted";
type Notification =
  | { kind: "payment"; item: string; amount: number; edited: boolean }
  | { kind: "subscription"; service_name: string; action: SubscriptionAction };

const send = async (coupleId: number, notification: Notification) => {
  // A delivery failure must not turn a successful payment or subscription write into a retry.
  if (!honokaApiUrl) return;
  try {
    await sendApiJson(honokaApiUrl, `/v1/household/${coupleId}/notifications`, "POST", notification);
  } catch (error) {
    console.error("Push notification delivery failed:", error);
  }
};

export const pushNotificationClient = {
  sendPaymentNotification: (coupleId: number, item: string, amount: number, edited: boolean) =>
    send(coupleId, { kind: "payment", item, amount, edited }),
  sendSubscriptionNotification: (coupleId: number, serviceName: string, action: SubscriptionAction) =>
    send(coupleId, { kind: "subscription", service_name: serviceName, action }),
};
