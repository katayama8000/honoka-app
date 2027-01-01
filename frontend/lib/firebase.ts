import { initializeApp } from "firebase/app";
import { initializeAuth } from "firebase/auth";
import { authPersistence } from "./authPersistence";

const apiKey = process.env.EXPO_PUBLIC_FIREBASE_API_KEY;

if (!apiKey) {
  alert("Missing Firebase API key");
  throw new Error("Missing Firebase API key");
}

export const auth = initializeAuth(initializeApp({ apiKey }), { persistence: authPersistence });
