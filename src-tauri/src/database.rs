use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use rusqlite::{params, Connection, TransactionBehavior};

use crate::{
    error::AppError,
    models::{ProviderSettings, SearchEngine},
};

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

    fn from_connection(mut connection: Connection) -> Result<Self, AppError> {
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS provider_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                search_api_url TEXT NOT NULL DEFAULT '',
                search_engine TEXT NOT NULL DEFAULT 'aggregate',
                summary_api_url TEXT NOT NULL DEFAULT '',
                summary_model TEXT NOT NULL DEFAULT '',
                safety_api_url TEXT NOT NULL DEFAULT '',
                app_proxy_url TEXT NOT NULL DEFAULT '',
                results_per_page INTEGER NOT NULL DEFAULT 8,
                search_assistant_enabled INTEGER NOT NULL DEFAULT 1,
                research_enabled INTEGER NOT NULL DEFAULT 0,
                research_api_url TEXT NOT NULL DEFAULT '',
                research_model TEXT NOT NULL DEFAULT '',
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
        add_missing_columns(&connection)?;
        migrate_search_history(&mut connection)?;

        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    pub fn load_settings(&self) -> Result<ProviderSettings, AppError> {
        let connection = self.connection.lock().map_err(lock_error)?;
        connection
            .query_row(
                "SELECT search_api_url, search_engine, summary_api_url, summary_model, safety_api_url, app_proxy_url,
                        results_per_page, search_assistant_enabled,
                        research_enabled, research_api_url, research_model
                 FROM provider_settings WHERE id = 1",
                [],
                |row| {
                    Ok(ProviderSettings {
                        search_api_url: row.get(0)?,
                        search_engine: SearchEngine::from_id(&row.get::<_, String>(1)?)
                            .unwrap_or_default(),
                        summary_api_url: row.get(2)?,
                        summary_model: row.get(3)?,
                        safety_api_url: row.get(4)?,
                        app_proxy_url: row.get(5)?,
                        results_per_page: row.get(6)?,
                        search_assistant_enabled: row.get(7)?,
                        research_enabled: row.get(8)?,
                        research_api_url: row.get(9)?,
                        research_model: row.get(10)?,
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
                 search_engine = ?2,
                 summary_api_url = ?3,
                 summary_model = ?4,
                 safety_api_url = ?5,
                 app_proxy_url = ?6,
                 results_per_page = ?7,
                 search_assistant_enabled = ?8,
                 research_enabled = ?9,
                 research_api_url = ?10,
                 research_model = ?11,
                 updated_at = unixepoch()
             WHERE id = 1",
            params![
                settings.search_api_url.trim(),
                settings.search_engine.id(),
                settings.summary_api_url.trim(),
                settings.summary_model.trim(),
                settings.safety_api_url.trim(),
                settings.app_proxy_url.trim(),
                settings.results_per_page,
                settings.search_assistant_enabled,
                settings.research_enabled,
                settings.research_api_url.trim(),
                settings.research_model.trim()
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
            "INSERT OR REPLACE INTO search_history (query) VALUES (?1)",
            params![query],
        )?;
        Ok(())
    }

    pub fn delete_search(&self, query: &str) -> Result<(), AppError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(());
        }
        let connection = self.connection.lock().map_err(lock_error)?;
        connection.execute(
            "DELETE FROM search_history WHERE query = ?1",
            params![query],
        )?;
        Ok(())
    }

    pub fn clear_searches(&self) -> Result<(), AppError> {
        let connection = self.connection.lock().map_err(lock_error)?;
        connection.execute("DELETE FROM search_history", [])?;
        Ok(())
    }

    pub fn recent_searches(&self, limit: usize) -> Result<Vec<String>, AppError> {
        let connection = self.connection.lock().map_err(lock_error)?;
        let mut statement = connection.prepare(
            "SELECT query FROM search_history
             WHERE query <> ''
             ORDER BY id DESC
             LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit.min(20) as i64], |row| row.get(0))?;

        rows.collect::<Result<Vec<String>, _>>()
            .map_err(AppError::from)
    }
}

fn migrate_search_history(connection: &mut Connection) -> Result<(), AppError> {
    let migrated: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master
         WHERE type = 'index' AND name = 'idx_search_history_query')",
        [],
        |row| row.get(0),
    )?;
    if migrated {
        return Ok(());
    }
    // Older databases allowed duplicate rows. Keep the newest row for each
    // query before adding the index that makes writes and reads bounded by the
    // requested history size.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    transaction.execute_batch(
        "DELETE FROM search_history
         WHERE id NOT IN (SELECT MAX(id) FROM search_history GROUP BY query);
         CREATE UNIQUE INDEX IF NOT EXISTS idx_search_history_query ON search_history(query);",
    )?;
    transaction.commit()?;
    Ok(())
}

fn lock_error<T>(_: T) -> AppError {
    AppError::Database("database lock is poisoned".into())
}

fn add_missing_columns(connection: &Connection) -> Result<(), AppError> {
    if !has_column(connection, "provider_settings", "safety_api_url")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN safety_api_url TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !has_column(connection, "provider_settings", "search_engine")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN search_engine TEXT NOT NULL DEFAULT 'aggregate'",
            [],
        )?;
    }
    if !has_column(connection, "provider_settings", "app_proxy_url")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN app_proxy_url TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !has_column(connection, "provider_settings", "results_per_page")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN results_per_page INTEGER NOT NULL DEFAULT 8",
            [],
        )?;
    }
    if !has_column(connection, "provider_settings", "search_assistant_enabled")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN search_assistant_enabled INTEGER NOT NULL DEFAULT 1",
            [],
        )?;
    }
    if !has_column(connection, "provider_settings", "research_enabled")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN research_enabled INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !has_column(connection, "provider_settings", "research_api_url")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN research_api_url TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !has_column(connection, "provider_settings", "research_model")? {
        connection.execute(
            "ALTER TABLE provider_settings ADD COLUMN research_model TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    Ok(())
}

fn has_column(connection: &Connection, table: &str, column: &str) -> Result<bool, AppError> {
    let count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        params![table, column],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

#[cfg(test)]
mod tests {
    use super::Database;
    use crate::models::{ProviderSettings, SearchEngine};
    use rusqlite::Connection;

    #[test]
    fn persists_non_secret_provider_settings() {
        let database = Database::in_memory().expect("database");
        let settings = ProviderSettings {
            search_api_url: "https://search.example.com/v1".into(),
            search_engine: SearchEngine::Google,
            summary_api_url: "https://summary.example.com/v1".into(),
            summary_model: "reader".into(),
            safety_api_url: "https://safebrowsing.googleapis.com/v4/threatMatches:find".into(),
            app_proxy_url: String::new(),
            results_per_page: 12,
            search_assistant_enabled: false,
            research_enabled: true,
            research_api_url: "https://research.example.com/v1/chat".into(),
            research_model: "researcher".into(),
        };

        database.save_settings(&settings).expect("save settings");

        assert_eq!(database.load_settings().expect("load settings"), settings);
    }

    #[test]
    fn upgrades_databases_created_before_safety_settings() {
        let connection = Connection::open_in_memory().expect("database");
        connection
            .execute_batch(
                "CREATE TABLE provider_settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    search_api_url TEXT NOT NULL DEFAULT '',
                    summary_api_url TEXT NOT NULL DEFAULT '',
                    summary_model TEXT NOT NULL DEFAULT '',
                    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
                );
                INSERT INTO provider_settings (id, search_api_url)
                    VALUES (1, 'https://search.example.com/v1');",
            )
            .expect("legacy schema");

        let database = Database::from_connection(connection).expect("upgrade");

        let settings = database.load_settings().expect("load settings");
        assert_eq!(settings.search_api_url, "https://search.example.com/v1");
        assert_eq!(settings.search_engine, SearchEngine::Aggregate);
        assert_eq!(settings.safety_api_url, "");
        assert_eq!(settings.app_proxy_url, "");
        assert_eq!(settings.results_per_page, 8);
        assert!(settings.search_assistant_enabled);
        assert!(!settings.research_enabled);
        assert_eq!(settings.research_api_url, "");
        assert_eq!(settings.research_model, "");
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
    fn migrates_duplicate_history_using_the_newest_entry() {
        let connection = Connection::open_in_memory().expect("database");
        connection
            .execute_batch(
                "CREATE TABLE search_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    query TEXT NOT NULL,
                    created_at INTEGER NOT NULL DEFAULT (unixepoch())
                );
                INSERT INTO search_history (query) VALUES ('rust'), ('tauri'), ('rust');",
            )
            .expect("legacy history");

        let database = Database::from_connection(connection).expect("upgrade");
        assert_eq!(
            database.recent_searches(8).expect("history"),
            vec!["rust", "tauri"]
        );
        database.record_search("tauri").expect("record");
        assert_eq!(
            database.recent_searches(8).expect("history"),
            vec!["tauri", "rust"]
        );
    }

    #[test]
    fn deletes_one_or_all_recent_searches() {
        let database = Database::in_memory().expect("database");
        database.record_search("rust").expect("record");
        database.record_search("tauri").expect("record");
        database.record_search("sqlite").expect("record");

        database.delete_search("tauri").expect("delete");
        assert_eq!(
            database.recent_searches(10).expect("history"),
            vec!["sqlite", "rust"]
        );

        database.clear_searches().expect("clear");
        assert!(database.recent_searches(10).expect("history").is_empty());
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
