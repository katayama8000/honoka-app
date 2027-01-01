//! Household data: Cloudflare D1 in the Worker, and SQLite with the same schema and SQL elsewhere.

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::ApiError;

/// SQL with numbered parameters (`?1`), which are null, integers or text.
pub(crate) struct Statement {
    sql: &'static str,
    parameters: Vec<Value>,
}

pub(crate) fn statement<const N: usize>(sql: &'static str, parameters: [Value; N]) -> Statement {
    Statement {
        sql,
        parameters: parameters.into(),
    }
}

#[derive(Clone)]
pub struct Database {
    #[cfg(not(target_arch = "wasm32"))]
    connection: std::sync::Arc<std::sync::Mutex<rusqlite::Connection>>,
    #[cfg(target_arch = "wasm32")]
    d1: std::sync::Arc<worker::D1Database>,
}

impl Database {
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn new(d1: worker::D1Database) -> Self {
        Self { d1: d1.into() }
    }

    /// Opens a local database, creating its tables the first time.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: &str) -> rusqlite::Result<Self> {
        let mut connection = rusqlite::Connection::open(path)?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 {
            let transaction = connection.transaction()?;
            transaction.execute_batch(include_str!("../migrations/0001_initial.sql"))?;
            transaction.pragma_update(None, "user_version", 1)?;
            transaction.commit()?;
        }
        Ok(Self {
            connection: std::sync::Arc::new(connection.into()),
        })
    }

    pub(crate) async fn query<T: DeserializeOwned>(
        &self,
        statement: Statement,
    ) -> Result<Vec<T>, ApiError> {
        let rows = self.batch(vec![statement]).await?.pop();
        rows.unwrap_or_default()
            .into_iter()
            .map(|row| serde_json::from_value(row).map_err(|error| failed(&error)))
            .collect()
    }

    /// Runs the statements in order in one transaction and returns the rows of each.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) async fn batch(
        &self,
        statements: Vec<Statement>,
    ) -> Result<Vec<Vec<Value>>, ApiError> {
        let run = || -> rusqlite::Result<Vec<Vec<Value>>> {
            let mut connection = self.connection.lock().expect("database lock");
            let transaction = connection.transaction()?;
            let results = statements
                .iter()
                .map(|statement| native_rows(&transaction, statement))
                .collect::<rusqlite::Result<_>>()?;
            transaction.commit()?;
            Ok(results)
        };
        run().map_err(|error| failed(&error))
    }

    /// Runs the statements in order in one transaction and returns the rows of each.
    #[cfg(target_arch = "wasm32")]
    pub(crate) async fn batch(
        &self,
        statements: Vec<Statement>,
    ) -> Result<Vec<Vec<Value>>, ApiError> {
        // D1's futures stay on the isolate thread, while Axum requires Send handlers.
        worker::send::SendFuture::new(async {
            let prepared = statements
                .into_iter()
                .map(|statement| {
                    let parameters: Vec<_> = statement.parameters.iter().map(js_value).collect();
                    self.d1.prepare(statement.sql).bind(&parameters)
                })
                .collect::<worker::Result<Vec<_>>>()?;
            self.d1
                .batch(prepared)
                .await?
                .iter()
                .map(|result| result.results())
                .collect::<worker::Result<Vec<_>>>()
        })
        .await
        .map_err(|error| failed(&error))
    }

    pub(crate) async fn couple_id(&self, user: Uuid) -> Result<Option<i64>, ApiError> {
        let user = user.to_string();
        let couples: Vec<Couple> = self
            .query(statement(
                "SELECT id, user1_id, user2_id FROM couples WHERE ?1 IN (user1_id, user2_id)",
                [json!(user)],
            ))
            .await?;
        Ok(
            unique_couple_id(couples.iter().filter(|couple| couple.user1_id == user)).or_else(
                || unique_couple_id(couples.iter().filter(|couple| couple.user2_id == user)),
            ),
        )
    }

    /// The other member of the household, if the user belongs to it.
    pub(crate) async fn partner_id(
        &self,
        user: Uuid,
        household: i64,
    ) -> Result<Option<Uuid>, ApiError> {
        let user = user.to_string();
        let couples: Vec<Couple> = self
            .query(statement(
                "SELECT id, user1_id, user2_id FROM couples
                 WHERE id = ?1 AND ?2 IN (user1_id, user2_id)",
                [json!(household), json!(user)],
            ))
            .await?;
        Ok(couples.first().and_then(|couple| {
            let partner = if couple.user1_id == user {
                &couple.user2_id
            } else {
                &couple.user1_id
            };
            Uuid::parse_str(partner).ok()
        }))
    }

    pub(crate) async fn profile(&self, user: Uuid) -> Result<Option<Profile>, ApiError> {
        let profiles = self
            .query(statement(
                "SELECT id, user_id, created_at, name, expo_push_token FROM users
                 WHERE user_id = ?1",
                [json!(user)],
            ))
            .await?;
        Ok(profiles.into_iter().next())
    }

    pub(crate) async fn update_push_token(
        &self,
        user: Uuid,
        expo_push_token: &str,
    ) -> Result<bool, ApiError> {
        let updated: Vec<Value> = self
            .query(statement(
                "UPDATE users SET expo_push_token = ?2 WHERE user_id = ?1 RETURNING id",
                [json!(user), json!(expo_push_token)],
            ))
            .await?;
        Ok(!updated.is_empty())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_rows(
    connection: &rusqlite::Connection,
    statement: &Statement,
) -> rusqlite::Result<Vec<Value>> {
    use rusqlite::types::{Value as Sql, ValueRef};

    let mut prepared = connection.prepare(statement.sql)?;
    let columns: Vec<String> = prepared.column_names().map(Into::into).collect();
    let parameters = statement.parameters.iter().map(|value| match value {
        Value::Null => Sql::Null,
        Value::Number(number) => Sql::Integer(number.as_i64().expect("integer parameter")),
        Value::String(text) => Sql::Text(text.clone()),
        _ => unreachable!("unsupported SQL parameter"),
    });
    prepared
        .query_map(rusqlite::params_from_iter(parameters), |row| {
            let mut object = serde_json::Map::new();
            for (index, column) in columns.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    ValueRef::Integer(number) => json!(number),
                    ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
                    ValueRef::Null => Value::Null,
                    ValueRef::Real(_) | ValueRef::Blob(_) => unreachable!("unsupported column"),
                };
                object.insert(column.clone(), value);
            }
            Ok(Value::Object(object))
        })?
        .collect()
}

#[cfg(target_arch = "wasm32")]
fn js_value(value: &Value) -> worker::wasm_bindgen::JsValue {
    match value {
        Value::Null => worker::wasm_bindgen::JsValue::NULL,
        // D1 takes JavaScript numbers and not BigInt.
        Value::Number(number) => number.as_f64().expect("integer parameter").into(),
        Value::String(text) => text.into(),
        _ => unreachable!("unsupported SQL parameter"),
    }
}

fn failed(error: &dyn std::fmt::Display) -> ApiError {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("Database query failed: {error}");
    #[cfg(target_arch = "wasm32")]
    worker::console_error!("Database query failed: {error}");
    ApiError::Upstream
}

/// Reads the 0 or 1 that SQLite stores for a boolean.
pub(crate) fn sql_bool<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(i64::deserialize(deserializer)? != 0)
}

#[derive(Deserialize)]
struct Couple {
    id: i64,
    user1_id: String,
    user2_id: String,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Profile {
    id: i64,
    user_id: String,
    created_at: String,
    pub(crate) name: String,
    pub(crate) expo_push_token: String,
}

fn unique_couple_id<'a>(mut matches: impl Iterator<Item = &'a Couple>) -> Option<i64> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first.id)
}
