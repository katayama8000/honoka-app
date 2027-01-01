import AsyncStorage from "expo-sqlite/kv-store";
import { getReactNativePersistence, type Persistence, type ReactNativeAsyncStorage } from "firebase/auth";

// Firebase exports this for React Native, but its type declarations leave it out.
declare module "firebase/auth" {
  export function getReactNativePersistence(storage: ReactNativeAsyncStorage): Persistence;
}

export const authPersistence = getReactNativePersistence(AsyncStorage);
