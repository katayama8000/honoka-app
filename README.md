# Honoka App
A dedicated money management app for my wife Honoka and our cats Moufu and Ikura.
The previous app name was HouseHold Account Book.
There are still some parts of the code that contain "HouseHold Account Book", but I haven't renamed them yet because it's too much of a hassle.

## Overview
HouseHold Account Book is a personal finance app designed to help manage and track expenses. This app is specifically tailored for use by my wife Honoka and our beloved cats, Moufu and Ikura.

## Tech Stack
- Frontend
    - React Native
    - Expo
- Backend
    - Firebase (FCM)
    - Supabase (Auth, Database)
    - Vercel (Serverless Functions)
        - https://github.com/katayama8000/expo-push-notification-api-rust
- CI/CD
    - GitHub Actions

## Setup and Run

Install and run the Expo app from `frontend/`. Copy `.env.dist` to `.env`
and fill in the environment values. Start the Rust API before using the app.

```bash
cd frontend
cp .env.dist .env
pnpm install --frozen-lockfile
pnpm dev
```

Run Expo checks and EAS CLI commands from `frontend/` as well.

```bash
pnpm type-check
pnpm run doctor
eas build --profile preview --platform android
```

See [the Rust API setup](backend/README.md) to run `honoka-api` locally.
