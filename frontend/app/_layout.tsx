import { useFonts } from "expo-font";
import { Stack } from "expo-router";
import { DefaultTheme, ThemeProvider } from "expo-router/react-navigation";
import { hideAsync, preventAutoHideAsync } from "expo-splash-screen";
import { auth } from "@/lib/firebase";
import "react-native-reanimated";
import { onAuthStateChanged } from "firebase/auth";
import { useAtom } from "jotai";
import { useEffect, useState } from "react";
import { Platform, StyleSheet, View } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { useUser } from "@/hooks/useUser";
import { userAtom } from "@/state/user.state";

preventAutoHideAsync();

export default function RootLayout() {
  const { fetchUser } = useUser();
  const [user, setUser] = useAtom(userAtom);
  const [sessionUserId, setSessionUserId] = useState<string | null>(null);
  const [isInitialized, setIsInitialized] = useState<boolean>(false);
  const isLoggedIn = user !== null && user.user_id === sessionUserId;

  const [loaded] = useFonts({
    SpaceMono: require("../assets/fonts/SpaceMono-Regular.ttf"),
  });

  useEffect(() => {
    if (loaded && isInitialized) hideAsync();
  }, [loaded, isInitialized]);

  useEffect(() => {
    const initialization = new AbortController();
    const initializeAuth = async () => {
      try {
        await auth.authStateReady();
        if (!auth.currentUser || initialization.signal.aborted) return;
        const profile = await fetchUser(auth.currentUser.uid);
        if (profile && !initialization.signal.aborted) setUser(profile);
      } catch (error) {
        console.error("Authentication initialization error:", error);
      } finally {
        if (!initialization.signal.aborted) setIsInitialized(true);
      }
    };

    const unsubscribe = onAuthStateChanged(auth, (account) => {
      setSessionUserId(account?.uid ?? null);
      if (!account) {
        initialization.abort();
        setUser(null);
        setIsInitialized(true);
      }
    });

    initializeAuth();

    return () => {
      initialization.abort();
      unsubscribe();
    };
  }, [fetchUser, setUser]);

  if (!loaded || !isInitialized) return null;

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
