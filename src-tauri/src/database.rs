use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension};

use crate::{error::AppError, models::ProviderSettings};

#[derive(Clone)]
pub struct Database {
    connection: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        let connection = Connection::open(path)?;
        Self::from_connection(connection)
    }

    #[cfg(test)]
    pub fn in_memory() -> Result<Self, AppError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(connection: Connection) -> Result<Self, AppError> {
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS provider_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                search_api_url TEXT NOT NULL DEFAULT '',
                summary_api_url TEXT NOT NULL DEFAULT '',
                summary_model TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL DEFAULT (unixepoch())
            );
            CREATE TABLE IF NOT EXISTS search_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                query TEXT NOT NULL,
                created_at INTEGER NOT NULL DEFAULT (unixepoch())
            );
            CREATE INDEX IF NOT EXISTS idx_search_history_created_at
                ON search_history(created_at DESC);
            INSERT OR IGNORE INTO provider_settings (id) VALUES (1);
            ",
        )?;

        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    pub fn load_settings(&self) -> Result<ProviderSettings, AppError> {
        let connection = self.connection.lock().map_err(lock_error)?;
        connection
            .query_row(
                "SELECT search_api_url, summary_api_url, summary_model
                 FROM provider_settings WHERE id = 1",
                [],
                |row| {
                    Ok(ProviderSettings {
                        search_api_url: row.get(0)?,
                        summary_api_url: row.get(1)?,
                        summary_model: row.get(2)?,
                    })
                },
            )
            .map_err(AppError::from)
    }

    pub fn save_settings(&self, settings: &ProviderSettings) -> Result<(), AppError> {
        let connection = self.connection.lock().map_err(lock_error)?;
        connection.execute(
            "UPDATE provider_settings
             SET search_api_url = ?1,
                 summary_api_url = ?2,
                 summary_model = ?3,
                 updated_at = unixepoch()
             WHERE id = 1",
            params![
                settings.search_api_url.trim(),
                settings.summary_api_url.trim(),
                settings.summary_model.trim()
            ],
        )?;
        Ok(())
    }

    pub fn record_search(&self, query: &str) -> Result<(), AppError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(());
        }

        let connection = self.connection.lock().map_err(lock_error)?;
        connection.execute(
            "INSERT INTO search_history (query) VALUES (?1)",
            params![query],
        )?;
        Ok(())
    }

    pub fn recent_searches(&self, limit: usize) -> Result<Vec<String>, AppError> {
        let connection = self.connection.lock().map_err(lock_error)?;
        let mut statement = connection.prepare(
            "SELECT query FROM search_history
             WHERE query <> ''
             GROUP BY query
             ORDER BY MAX(id) DESC
             LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit.min(20) as i64], |row| row.get(0))?;

        rows.collect::<Result<Vec<String>, _>>()
            .map_err(AppError::from)
    }

    pub fn latest_search(&self) -> Result<Option<String>, AppError> {
        let connection = self.connection.lock().map_err(lock_error)?;
        connection
            .query_row(
                "SELECT query FROM search_history ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(AppError::from)
    }
}

fn lock_error<T>(_: T) -> AppError {
    AppError::Database("database lock is poisoned".into())
}

#[cfg(test)]
mod tests {
    use super::Database;
    use crate::models::ProviderSettings;

    #[test]
    fn persists_non_secret_provider_settings() {
        let database = Database::in_memory().expect("database");
        let settings = ProviderSettings {
            search_api_url: "https://search.example.com/v1".into(),
            summary_api_url: "https://summary.example.com/v1".into(),
            summary_model: "reader".into(),
        };

        database.save_settings(&settings).expect("save settings");

        assert_eq!(database.load_settings().expect("load settings"), settings);
    }

    #[test]
    fn keeps_unique_recent_searches() {
        let database = Database::in_memory().expect("database");
        database.record_search("rust").expect("record");
        database.record_search("tauri").expect("record");
        database.record_search("rust").expect("record");

        let recent = database.recent_searches(10).expect("history");

        assert_eq!(recent, vec!["rust", "tauri"]);
    }

    #[test]
    fn schema_has_no_secret_columns() {
        let database = Database::in_memory().expect("database");
        let connection = database.connection.lock().expect("lock");
        let mut statement = connection
            .prepare("SELECT name FROM pragma_table_info('provider_settings')")
            .expect("prepare");
        let columns = statement
            .query_map([], |row| row.get::<_, String>(0))
            .expect("columns")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect");

        for column in columns {
            let normalized = column.to_ascii_lowercase();
            assert!(!normalized.contains("key"));
            assert!(!normalized.contains("secret"));
            assert!(!normalized.contains("token"));
        }
    }
}
