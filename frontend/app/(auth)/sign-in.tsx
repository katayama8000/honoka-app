import Ionicons from "@react-native-vector-icons/ionicons";
import { useNavigation } from "expo-router";
import { FirebaseError } from "firebase/app";
import { signInWithEmailAndPassword } from "firebase/auth";
import { useSetAtom } from "jotai";
import { useEffect, useState } from "react";
import {
  ActivityIndicator,
  KeyboardAvoidingView,
  Platform,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  ToastAndroid,
  TouchableOpacity,
  View,
} from "react-native";
import { Colors } from "@/constants/Colors";
import { usePushNotification } from "@/hooks/usePushNotification";
import { useUser } from "@/hooks/useUser";
import { auth } from "@/lib/firebase";
import { userAtom } from "@/state/user.state";
import { defaultFontSize, defaultFontWeight } from "@/style/defaultStyle";

const signInErrors: Record<string, string> = {
  "auth/invalid-credential": "メールアドレスまたはパスワードが違います。",
  "auth/invalid-email": "メールアドレスの形式が正しくありません。",
  "auth/missing-password": "パスワードを入力してください。",
  "auth/user-not-found": "メールアドレスまたはパスワードが違います。",
  "auth/wrong-password": "メールアドレスまたはパスワードが違います。",
  "auth/network-request-failed": "ネットワークに接続できませんでした。",
  "auth/too-many-requests": "ログインの失敗が続いたため、しばらくログインできません。",
};

const SignInScreen = () => {
  const [email, setEmail] = useState<string>("");
  const [password, setPassword] = useState<string>("");
  const [loading, setLoading] = useState<boolean>(false);
  const [showPassword, setShowPassword] = useState<boolean>(false);
  const { setOptions } = useNavigation();
  const setUser = useSetAtom(userAtom);
  const { fetchUser, updateExpoPushToken } = useUser();
  const { registerForPushNotificationsAsync } = usePushNotification();

  useEffect(() => {
    setOptions({
      headerShown: false,
    });
  }, [setOptions]);

  const signInWithEmail = async () => {
    try {
      setLoading(true);

      const { user: account } = await signInWithEmailAndPassword(auth, email.trim(), password);
      const user = await fetchUser(account.uid);
      if (!user) {
        throw new Error("ログインできましたが、このアカウントに紐づくプロフィールが見つかりません。");
      }

      setUser(user);

      if (Platform.OS !== "web") {
        try {
          const token = await registerForPushNotificationsAsync();
          if (token) await updateExpoPushToken(token);
        } catch (error) {
          console.error("Failed to register for push notifications", error);
        }
      }

      if (Platform.OS === "android") {
        ToastAndroid.show("ログインした", ToastAndroid.SHORT);
      }
    } catch (err) {
      if (err instanceof FirebaseError) {
        alert(signInErrors[err.code] ?? `ログインできませんでした（${err.code}）。`);
      } else if (err instanceof Error) {
        alert(err.message);
      } else {
        alert("不明なエラーが発生しました");
      }
    } finally {
      setLoading(false);
    }
  };

  return (
    <KeyboardAvoidingView style={{ flex: 1 }} behavior={Platform.OS === "ios" ? "padding" : "height"}>
      <ScrollView contentContainerStyle={styles.container}>
        <Text style={styles.title}>もうふといくら</Text>
        <View style={[styles.inputContainer, styles.mt20]}>
          <TextInput
            onChangeText={(text) => setEmail(text)}
            value={email}
            placeholder="example@gmail.com"
            placeholderTextColor="#aaa"
            autoCapitalize="none"
            style={styles.input}
          />
        </View>
        <View style={styles.inputContainer}>
          <TextInput
            onChangeText={(text) => setPassword(text)}
            value={password}
            secureTextEntry={!showPassword}
            placeholder="Password"
            placeholderTextColor="#aaa"
            autoCapitalize="none"
            style={styles.input}
          />
          <TouchableOpacity onPress={() => setShowPassword(!showPassword)} style={styles.eyeIcon}>
            <Ionicons name={showPassword ? "eye-off" : "eye"} size={24} color="#aaa" />
          </TouchableOpacity>
        </View>
        <TouchableOpacity
          style={[styles.buttonContainer, styles.mt20]}
          onPress={() => signInWithEmail()}
          disabled={loading}
        >
          {loading ? <ActivityIndicator color="white" /> : <Text style={styles.buttonText}>ログイン</Text>}
        </TouchableOpacity>
      </ScrollView>
    </KeyboardAvoidingView>
  );
};

const styles = StyleSheet.create({
  container: {
    flexGrow: 1,
    justifyContent: "center",
    padding: 16,
  },
  title: {
    fontSize: 24,
    fontWeight: defaultFontWeight,
    textAlign: "center",
    marginBottom: 20,
    color: Colors.primary,
  },
  inputContainer: {
    borderRadius: 8,
    padding: 10,
    marginBottom: 12,
    borderWidth: 1,
    borderColor: Colors.primary,
    flexDirection: "row",
    alignItems: "center",
  },
  input: {
    flex: 1,
    height: 40,
  },
  eyeIcon: {
    marginLeft: 10,
  },
  buttonContainer: {
    borderRadius: 8,
    backgroundColor: Colors.primary,
    padding: 15,
    alignItems: "center",
  },
  buttonText: {
    fontSize: defaultFontSize,
    fontWeight: defaultFontWeight,
    color: "white",
  },
  mt20: {
    marginTop: 20,
  },
});

export default SignInScreen;
