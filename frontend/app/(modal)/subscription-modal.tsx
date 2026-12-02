import dayjs from "dayjs";
import { useLocalSearchParams, useNavigation, useRouter } from "expo-router";
import { useAtom } from "jotai";
import { type FC, useCallback, useEffect, useState } from "react";
import {
  Alert,
  KeyboardAvoidingView,
  Platform,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  TouchableOpacity,
  View,
} from "react-native";
import DatePicker from "react-native-date-picker";
import { Colors } from "@/constants/Colors";
import { useSubscription } from "@/hooks/useSubscription";
import { coupleIdAtom } from "@/state/couple.state";
import { userAtom } from "@/state/user.state";
import { defaultFontSize, defaultFontWeight, defaultShadowColor } from "@/style/defaultStyle";
import type { Subscription } from "@/types/Row";
import { pushNotificationClient } from "@/utils/pushNotificationClient";

type FormMode = "add" | "edit";

type FormData = {
  serviceName: Subscription["service_name"];
  monthlyAmount: Subscription["monthly_amount"] | null;
  billingCycle: Subscription["billing_cycle"];
  nextBillingDate: Subscription["next_billing_date"];
};

const getNextMonthDate = (): string => dayjs().add(1, "month").format("YYYY-MM-DD");

const SubscriptionFormScreen: FC = () => {
  const { back } = useRouter();
  const params = useLocalSearchParams<{
    mode: FormMode;
    id: string;
  }>();

  const { addSubscriptionWithData, updateSubscription, isLoading, subscriptions } = useSubscription();
  const [couple_id] = useAtom(coupleIdAtom);
  const [user] = useAtom(userAtom);

  const subscriptionId = params.mode === "edit" && params.id ? Number(params.id) : null;
  const mode = subscriptionId === null ? "add" : "edit";
  const [datePickerOpen, setDatePickerOpen] = useState<boolean>(false);
  const { setOptions } = useNavigation();

  const [initialBillingDate] = useState(getNextMonthDate);
  const [draft, setDraft] = useState<{ subscriptionId: number | null; changes: Partial<FormData> }>();
  const subscription = subscriptions.find(({ id }) => id === subscriptionId);
  const formData: FormData = {
    serviceName: subscription?.service_name ?? "",
    monthlyAmount: subscription?.monthly_amount ?? null,
    billingCycle: subscription?.billing_cycle ?? "monthly",
    nextBillingDate: subscription?.next_billing_date ?? initialBillingDate,
    ...(draft && draft.subscriptionId === subscriptionId && draft.changes),
  };

  const updateForm = useCallback(
    (change: Partial<FormData>) => {
      setDraft((previous) => ({
        subscriptionId,
        changes: {
          ...(previous && previous.subscriptionId === subscriptionId && previous.changes),
          ...change,
        },
      }));
    },
    [subscriptionId],
  );

  useEffect(() => {
    setOptions({
      headerTitle: mode === "edit" ? "サブスク編集" : "サブスク追加",
      headerTitleStyle: { fontSize: 22, color: Colors.white },
      headerStyle: { backgroundColor: Colors.primary },
    });
  }, [mode, setOptions]);

  const handleSubmit = async () => {
    if (!formData.serviceName || formData.monthlyAmount === null || formData.nextBillingDate === "") {
      Alert.alert("入力エラー", "すべての項目を入力してください");
      return;
    }

    if (couple_id === null || user === null) return;

    try {
      if (mode === "edit" && subscriptionId) {
        const saved = await updateSubscription(subscriptionId, {
          service_name: formData.serviceName,
          monthly_amount: formData.monthlyAmount,
          billing_cycle: formData.billingCycle,
          next_billing_date: formData.nextBillingDate,
        });

        if (!saved) return;
        await pushNotificationClient.sendSubscriptionNotification(couple_id, formData.serviceName, "updated");
      } else {
        const saved = await addSubscriptionWithData({
          service_name: formData.serviceName,
          monthly_amount: formData.monthlyAmount,
          billing_cycle: formData.billingCycle,
          next_billing_date: formData.nextBillingDate,
        });

        if (!saved) return;
        await pushNotificationClient.sendSubscriptionNotification(couple_id, formData.serviceName, "added");
      }
      back();
    } catch (error) {
      console.error("Error submitting form:", error);
      Alert.alert("エラー", "処理中にエラーが発生しました。もう一度お試しください。");
    }
  };

  const isFormValid = formData.serviceName && formData.monthlyAmount !== null && formData.nextBillingDate;

  return (
    <KeyboardAvoidingView
      style={styles.container}
      behavior={Platform.OS === "ios" ? "padding" : "height"}
      keyboardVerticalOffset={Platform.OS === "ios" ? 0 : 20}
    >
      <ScrollView
        style={styles.scrollView}
        contentContainerStyle={styles.scrollViewContent}
        keyboardShouldPersistTaps="handled"
        contentInsetAdjustmentBehavior="automatic"
        automaticallyAdjustContentInsets={false}
        showsVerticalScrollIndicator={false}
      >
        <View style={styles.form}>
          <View style={styles.formGroup}>
            <Text style={styles.label}>
              サービス名 <Text style={styles.required}>*</Text>
            </Text>
            <TextInput
              style={styles.input}
              value={formData.serviceName}
              onChangeText={(text) => updateForm({ serviceName: text })}
              placeholder="Netflix, Spotify など"
              placeholderTextColor={Colors.light.icon}
              maxLength={50}
            />
          </View>

          <View style={styles.formGroup}>
            <Text style={styles.label}>
              月額料金（円） <Text style={styles.required}>*</Text>
            </Text>
            <TextInput
              style={styles.input}
              value={formData.monthlyAmount?.toString() || ""}
              onChangeText={(text) => {
                const numericValue = text.replace(/[^0-9]/g, "");
                updateForm({ monthlyAmount: numericValue ? Number(numericValue) : null });
              }}
              placeholder="1000"
              placeholderTextColor={Colors.light.icon}
              keyboardType="numeric"
              maxLength={10}
            />
          </View>

          <View style={styles.formGroup}>
            <Text style={styles.label}>請求サイクル</Text>
            <View style={styles.billingCycleContainer}>
              <TouchableOpacity
                style={[
                  styles.billingCycleButton,
                  formData.billingCycle === "monthly" && styles.billingCycleButtonActive,
                ]}
                onPress={() => updateForm({ billingCycle: "monthly" })}
              >
                <Text
                  style={[
                    styles.billingCycleButtonText,
                    formData.billingCycle === "monthly" && styles.billingCycleButtonTextActive,
                  ]}
                >
                  月額
                </Text>
              </TouchableOpacity>
              <TouchableOpacity
                style={[
                  styles.billingCycleButton,
                  formData.billingCycle === "yearly" && styles.billingCycleButtonActive,
                ]}
                onPress={() => updateForm({ billingCycle: "yearly" })}
              >
                <Text
                  style={[
                    styles.billingCycleButtonText,
                    formData.billingCycle === "yearly" && styles.billingCycleButtonTextActive,
                  ]}
                >
                  年額
                </Text>
              </TouchableOpacity>
            </View>
          </View>

          <View style={styles.formGroup}>
            <Text style={styles.label}>
              次回請求日 <Text style={styles.required}>*</Text>
            </Text>
            <TouchableOpacity style={styles.input} onPress={() => setDatePickerOpen(true)} activeOpacity={0.7}>
              <Text style={{ color: Colors.light.text }}>{formData.nextBillingDate}</Text>
            </TouchableOpacity>
            <Text style={styles.helpText}>形式: YYYY-MM-DD</Text>
            <DatePicker
              modal
              mode="date"
              open={datePickerOpen}
              date={formData.nextBillingDate ? dayjs(formData.nextBillingDate).toDate() : new Date()}
              onConfirm={(date) => {
                setDatePickerOpen(false);
                updateForm({ nextBillingDate: dayjs(date).format("YYYY-MM-DD") });
              }}
              onCancel={() => setDatePickerOpen(false)}
              locale="ja"
              title="日付を選択"
              confirmText="決定"
              cancelText="キャンセル"
            />
          </View>

          {/* 保存ボタン */}
          <TouchableOpacity
            onPress={handleSubmit}
            style={[styles.saveButton, !isFormValid && styles.saveButtonDisabled]}
            disabled={!isFormValid || isLoading}
          >
            <Text style={[styles.saveButtonText, !isFormValid && styles.saveButtonTextDisabled]}>
              {isLoading ? "保存中..." : "保存"}
            </Text>
          </TouchableOpacity>
        </View>
      </ScrollView>
    </KeyboardAvoidingView>
  );
};

const styles = StyleSheet.create({
  container: {
    flex: 1,
    backgroundColor: Colors.light.background,
  },
  scrollView: {
    flex: 1,
  },
  scrollViewContent: {
    flexGrow: 1,
    paddingBottom: 150, // キーボード用の追加スペースを増加
  },
  saveButton: {
    backgroundColor: Colors.primary,
    paddingHorizontal: 24,
    paddingVertical: 16,
    borderRadius: 12,
    marginTop: 40, // マージンを増加
    marginBottom: 20, // 下部マージンを追加
    shadowColor: defaultShadowColor,
    shadowOffset: { width: 0, height: 2 },
    shadowOpacity: 0.2,
    shadowRadius: 4,
    elevation: 3,
  },
  saveButtonDisabled: {
    backgroundColor: Colors.light.icon,
  },
  saveButtonText: {
    color: Colors.white,
    fontSize: 18,
    fontWeight: defaultFontWeight,
    textAlign: "center",
  },
  saveButtonTextDisabled: {
    color: Colors.white,
  },
  form: {
    padding: 20,
    paddingTop: 10, // 上部パディングを削減
    paddingBottom: 60, // キーボード用の余分なスペース増加
  },
  formGroup: {
    marginBottom: 32, // 間隔をさらに広げる
  },
  label: {
    fontSize: 16,
    fontWeight: defaultFontWeight,
    color: Colors.light.text,
    marginBottom: 8,
  },
  required: {
    color: Colors.required,
  },
  input: {
    borderWidth: 1,
    borderColor: Colors.gray,
    borderRadius: 8,
    paddingHorizontal: 16,
    paddingVertical: 14, // パディングを増加してタップしやすく
    fontSize: defaultFontSize,
    backgroundColor: Colors.light.card,
    color: Colors.light.text,
    minHeight: 48, // 最小高さを指定してタップターゲットを大きく
  },
  helpText: {
    fontSize: 12,
    color: Colors.light.icon,
    marginTop: 4,
  },
  billingCycleContainer: {
    flexDirection: "row",
    borderWidth: 1,
    borderColor: Colors.gray,
    borderRadius: 8,
    overflow: "hidden",
  },
  billingCycleButton: {
    flex: 1,
    paddingVertical: 14, // パディングを増加
    paddingHorizontal: 16,
    backgroundColor: Colors.light.card,
    alignItems: "center",
    minHeight: 48, // 最小高さを指定
  },
  billingCycleButtonActive: {
    backgroundColor: Colors.primary,
  },
  billingCycleButtonText: {
    fontSize: defaultFontSize,
    color: Colors.light.text,
    fontWeight: defaultFontWeight,
  },
  billingCycleButtonTextActive: {
    color: Colors.white,
  },
});

export default SubscriptionFormScreen;
