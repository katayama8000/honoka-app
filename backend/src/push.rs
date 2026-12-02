use serde::Deserialize;

use crate::ApiError;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Notification {
    Payment {
        item: String,
        amount: i64,
        edited: bool,
    },
    Subscription {
        service_name: String,
        action: SubscriptionAction,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SubscriptionAction {
    Added,
    Updated,
    Deleted,
}

impl Notification {
    pub(crate) fn message(self, sender: &str) -> Result<(String, String), ApiError> {
        let valid_name = |name: &str| !name.trim().is_empty() && name.chars().count() <= 200;
        match self {
            Self::Payment {
                item,
                amount,
                edited,
            } if valid_name(&item) => {
                let action = if edited {
                    "項目を更新しました"
                } else {
                    "支払いました"
                };
                Ok((format!("{sender}が{action}"), format!("{item} {amount}円")))
            }
            Self::Subscription {
                service_name,
                action,
            } if valid_name(&service_name) => {
                let action = match action {
                    SubscriptionAction::Added => "追加",
                    SubscriptionAction::Updated => "更新",
                    SubscriptionAction::Deleted => "削除",
                };
                Ok((
                    format!("{sender}がサブスクリプションを{action}しました"),
                    service_name,
                ))
            }
            _ => Err(ApiError::InvalidPushRequest),
        }
    }
}

#[derive(Clone)]
pub(crate) struct PushSender {
    #[cfg(not(target_arch = "wasm32"))]
    client: expo_push_notification_client::Expo,
    #[cfg(target_arch = "wasm32")]
    access_token: Option<String>,
}

impl PushSender {
    pub(crate) fn new(access_token: Option<String>) -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            client: expo_push_notification_client::Expo::new(
                expo_push_notification_client::ExpoClientOptions { access_token },
            ),
            #[cfg(target_arch = "wasm32")]
            access_token,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn send(
        &self,
        token: &str,
        title: String,
        body: String,
    ) -> Result<(), ApiError> {
        use expo_push_notification_client::{ExpoPushMessage, ExpoPushTicket};

        let message = ExpoPushMessage::builder([token])
            .title(title)
            .body(body)
            .build()
            .map_err(|_| ApiError::PushUnavailable)?;
        let tickets = self
            .client
            .send_push_notifications(message)
            .await
            .map_err(|_| ApiError::PushUnavailable)?;
        match tickets.as_slice() {
            [ExpoPushTicket::Ok(_)] => Ok(()),
            _ => Err(ApiError::PushUnavailable),
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn send(
        &self,
        token: &str,
        title: String,
        body: String,
    ) -> Result<(), ApiError> {
        use worker::{Headers, Method, send::SendFuture};

        #[derive(Deserialize)]
        struct PushResponse {
            data: Vec<PushTicket>,
        }

        #[derive(Deserialize)]
        struct PushTicket {
            status: String,
        }

        SendFuture::new(async {
            let failed = |_| ApiError::PushUnavailable;
            let headers = Headers::new();
            headers
                .set("content-type", "application/json")
                .map_err(failed)?;
            if let Some(access_token) = &self.access_token {
                headers
                    .set("authorization", &format!("Bearer {access_token}"))
                    .map_err(failed)?;
            }
            let body = serde_json::json!([{ "to": token, "title": title, "body": body }]);
            let mut response = crate::worker_http::send(
                "https://exp.host/--/api/v2/push/send",
                Method::Post,
                headers,
                Some(body.to_string()),
            )
            .await
            .map_err(failed)?;
            if response.status_code() != 200 {
                return Err(ApiError::PushUnavailable);
            }
            let tickets: PushResponse = response.json().await.map_err(failed)?;
            match tickets.data.as_slice() {
                [ticket] if ticket.status == "ok" => Ok(()),
                _ => Err(ApiError::PushUnavailable),
            }
        })
        .await
    }
}

pub(crate) fn is_push_token(token: &str) -> bool {
    if token.len() > 256 {
        return false;
    }
    let value = token
        .strip_prefix("ExponentPushToken[")
        .or_else(|| token.strip_prefix("ExpoPushToken["))
        .and_then(|token| token.strip_suffix(']'));
    value.is_some_and(|value| {
        !value.is_empty()
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    }) || (token.len() == 36 && uuid::Uuid::parse_str(token).is_ok())
}
