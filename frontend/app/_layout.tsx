import { DefaultTheme, ThemeProvider } from "expo-router/react-navigation";
import { useFonts } from "expo-font";
import { Slot, Stack, useRouter } from "expo-router";
import { hideAsync, preventAutoHideAsync } from "expo-splash-screen";
import { supabase } from "@/lib/supabase";
import "react-native-reanimated";
import { useSetAtom } from "jotai";
import { useEffect, useRef, useState } from "react";
import { Platform, StyleSheet, View } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { useUser } from "@/hooks/useUser";
import { userAtom } from "@/state/user.state";

preventAutoHideAsync();

export default function RootLayout() {
  const { fetchUser } = useUser();
  const setUser = useSetAtom(userAtom);
  const loggedIn = useRef(false);
  const [isLoggedIn, setIsLoggedIn] = useState<boolean>(false);
  const [isInitialized, setIsInitialized] = useState<boolean>(false);
  const router = useRouter();

  const [loaded] = useFonts({
    SpaceMono: require("../assets/fonts/SpaceMono-Regular.ttf"),
  });

  useEffect(() => {
    if (loaded) hideAsync();
  }, [loaded]);

  // 認証状態の初期化を統合
  useEffect(() => {
    const updateLogin = (value: boolean) => {
      loggedIn.current = value;
      setIsLoggedIn(value);
    };
    const initializeAuth = async () => {
      try {
        const { data, error } = await supabase.auth.getSession();

        if (error || !data?.session?.user) {
          updateLogin(false);
          setIsInitialized(true);
          return;
        }

        const uid = data.session.user.id;

        // ユーザー情報を取得
        const user = await fetchUser(uid);
        if (!user) {
          updateLogin(false);
          setIsInitialized(true);
          return;
        }

        setUser(user);
        updateLogin(true);
        setIsInitialized(true);
        // 認証済みの場合は明示的に遷移しない（Stack.Protectedに任せる）
      } catch (error) {
        console.error("Authentication initialization error:", error);
        updateLogin(false);
        setIsInitialized(true);
      }
    };

    initializeAuth();

    // 認証状態の変更を監視
    const {
      data: { subscription },
    } = supabase.auth.onAuthStateChange((event, session) => {
      switch (event) {
        case "SIGNED_IN":
          if (session?.user) {
            const wasLoggedIn = loggedIn.current;
            updateLogin(true);
            if (!wasLoggedIn) {
              router.replace("/(tabs)");
            }
          }
          break;
        case "SIGNED_OUT":
          updateLogin(false);
          router.replace("/(auth)/sign-in");
          break;
      }
    });

    return () => subscription.unsubscribe();
  }, [fetchUser, router, setUser]);

  // フォントがロードされていない、または認証状態が初期化されていない場合はスプラッシュスクリーンを表示
  if (!loaded || !isInitialized) return <Slot />;

  return (
    <ThemeProvider value={DefaultTheme}>
      <GestureHandlerRootView style={styles.root}>
        <View style={styles.app}>
          <Stack>
            <Stack.Protected guard={isLoggedIn}>
              <Stack.Screen name="(tabs)" options={{ headerShown: false }} />
              <Stack.Screen name="(modal)/payment-modal" options={{ presentation: "modal" }} />
              <Stack.Screen name="(modal)/subscription-modal" options={{ presentation: "modal" }} />
              <Stack.Screen name="past-invoice-details" options={{ title: "請求書詳細" }} />
            </Stack.Protected>
            <Stack.Protected guard={!isLoggedIn}>
              <Stack.Screen name="(auth)/sign-in" options={{ headerShown: false }} />
              <Stack.Screen name="+not-found" />
            </Stack.Protected>
          </Stack>
        </View>
      </GestureHandlerRootView>
    </ThemeProvider>
  );
}

const MOBILE_MAX_WIDTH = 480;

const styles = StyleSheet.create({
  root: {
    flex: 1,
    ...(Platform.OS === "web" && { backgroundColor: "#e4e4e7" }),
  },
  app: {
    flex: 1,
    ...(Platform.OS === "web" && {
      width: "100%",
      maxWidth: MOBILE_MAX_WIDTH,
      alignSelf: "center",
      overflow: "hidden",
      backgroundColor: "#fff",
      boxShadow: "0 0 24px rgba(0, 0, 0, 0.12)",
    }),
  },
});
