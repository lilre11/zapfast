//! Opens whatsapp-rust's device store, encrypted at rest.
//!
//! The store holds the linked device's identity keys and Signal sessions:
//! whoever copies it can act as this computer on the account. It is kept as a
//! SQLCipher database under the same OS-keyring key as the message archive in
//! its folder. A plaintext store from an earlier version is encrypted in place
//! on first open, the way the archive is.
//!
//! Compatibility for returning to ZapFast 0.14 after the library's migration:
//! the library owns the device schema and all message-secret access. Its new
//! migration drops an unused column that 0.14 still writes. Retain that column
//! after migration, without reading or rewriting any stored secrets.

use std::path::Path;

use anyhow::{Context, Result};
use whatsapp_rust::store::{SqliteDatabase, SqliteDatabaseConfig, SqliteStore};
use zeroize::Zeroizing;

pub(super) async fn open(locale: crate::i18n::Locale, path: &Path) -> Result<SqliteStore> {
    let owned = path.to_owned();
    let key = tokio::task::spawn_blocking(move || crate::archive::session_key(&owned))
        .await
        .context(crate::i18n::gettext(
            locale,
            "Device store compatibility task failed",
        ))?
        .context(crate::i18n::gettext(
            locale,
            "Could not open the device store",
        ))?;
    open_with_key(locale, path, key).await
}

/// Opens the store at `path` with `key`. Split from [`open`] so tests can use a
/// fixture key instead of the OS keyring.
pub(super) async fn open_with_key(
    locale: crate::i18n::Locale,
    path: &Path,
    key: Zeroizing<[u8; 32]>,
) -> Result<SqliteStore> {
    // Encrypt a plaintext store before the library opens its pool.
    let owned = path.to_owned();
    let prepared = key.clone();
    tokio::task::spawn_blocking(move || prepare(&owned, &prepared))
        .await
        .context(crate::i18n::gettext(
            locale,
            "Device store compatibility task failed",
        ))??;
    let pragma = crate::archive::key_pragma(&key);
    let config = SqliteDatabaseConfig::default().with_connection_init(move |connection| {
        use diesel::connection::SimpleConnection;
        // The key must be the first statement. PRAGMA key alone does not check
        // the key, so read a page before the library runs anything else.
        connection.batch_execute(&pragma)?;
        connection.batch_execute("SELECT count(*) FROM sqlite_master;")?;
        connection.batch_execute("PRAGMA temp_store = MEMORY;")?;
        Ok(())
    });
    let store = match SqliteDatabase::open(&path.to_string_lossy(), config).await {
        Ok(database) => Ok(database.store(1)),
        Err(error) => Err(anyhow::Error::from(error)),
    };
    let path = path.to_owned();
    // Also repair after a later migration fails, before returning its error.
    tokio::task::spawn_blocking(move || preserve_legacy_column(&path, &key))
        .await
        .context(crate::i18n::gettext(
            locale,
            "Device store compatibility task failed",
        ))??;
    store.context(crate::i18n::gettext(
        locale,
        "Could not open the device store",
    ))
}

/// Encrypts a plaintext store in place. A store that this key cannot open (its
/// keyring entry was lost or replaced) can never be read again, so it is moved
/// aside and the computer links afresh, rather than failing on every start.
fn prepare(path: &Path, key: &[u8; 32]) -> Result<()> {
    if !crate::archive::session_unlocks(path, key)? {
        log::warn!("device store could not be unlocked; moving it aside to link again");
        set_aside(path)?;
    }
    drop(crate::archive::open_session(path, key)?);
    Ok(())
}

fn set_aside(path: &Path) -> Result<()> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut from = path.as_os_str().to_owned();
        from.push(suffix);
        let mut to = path.as_os_str().to_owned();
        to.push(format!(".unreadable-{stamp}{suffix}"));
        match std::fs::rename(&from, &to) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(error.into());
            }
            _ => {}
        }
    }
    Ok(())
}

fn preserve_legacy_column(path: &Path, key: &[u8; 32]) -> Result<()> {
    if !path.try_exists()? {
        return Ok(());
    }
    let mut connection = crate::archive::open_session(path, key)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    let transaction =
        connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let columns = transaction
        .prepare("PRAGMA table_info(msg_secrets)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if !columns.is_empty() && !columns.iter().any(|column| column == "created_at") {
        transaction.execute_batch(
            "ALTER TABLE msg_secrets ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0",
        )?;
    }
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    const KEY: [u8; 32] = [7; 32];

    fn key() -> Zeroizing<[u8; 32]> {
        Zeroizing::new(KEY)
    }

    fn is_plaintext(path: &Path) -> bool {
        std::fs::read(path)
            .unwrap()
            .starts_with(b"SQLite format 3\0")
    }

    #[tokio::test]
    async fn library_migration_keeps_legacy_writes_working() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.db");
        let store = open_with_key(crate::i18n::Locale::default(), &path, key())
            .await
            .unwrap();
        let connection = crate::archive::open_session(&path, &KEY).unwrap();
        // This is the column set used by the old library. All values are fixtures.
        connection.execute(
            "INSERT INTO msg_secrets (chat, sender, msg_id, secret, device_id, created_at, message_ts, expires_at)
             VALUES ('fixture', 'fixture', 'fixture', x'00', 1, 1, 1, 9223372036854775807)", [],
        ).unwrap();
        drop(connection);
        drop(store);
        let _store = open_with_key(crate::i18n::Locale::default(), &path, key())
            .await
            .unwrap();
        let connection = crate::archive::open_session(&path, &KEY).unwrap();
        assert_eq!(
            connection
                .query_row("SELECT COUNT(*) FROM msg_secrets", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert!(
            !is_plaintext(&path),
            "the device store is encrypted at rest"
        );
        assert!(
            Connection::open(&path)
                .unwrap()
                .query_row("SELECT count(*) FROM sqlite_master", [], |row| row
                    .get::<_, i64>(0))
                .is_err(),
            "the device store does not open without its key"
        );
    }

    #[tokio::test]
    async fn a_plaintext_store_is_encrypted_and_keeps_its_rows() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.db");
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "PRAGMA journal_mode = WAL;
                     CREATE TABLE fixture (value TEXT);
                     INSERT INTO fixture VALUES ('kept');",
                )
                .unwrap();
        }
        assert!(is_plaintext(&path));
        let _store = open_with_key(crate::i18n::Locale::default(), &path, key())
            .await
            .unwrap();
        assert!(!is_plaintext(&path));
        let connection = crate::archive::open_session(&path, &KEY).unwrap();
        let value: String = connection
            .query_row("SELECT value FROM fixture", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "kept");
    }

    #[tokio::test]
    async fn a_store_under_another_key_is_moved_aside_to_link_again() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.db");
        drop(
            open_with_key(
                crate::i18n::Locale::default(),
                &path,
                Zeroizing::new([9; 32]),
            )
            .await
            .unwrap(),
        );
        let _store = open_with_key(crate::i18n::Locale::default(), &path, key())
            .await
            .unwrap();
        let aside = std::fs::read_dir(directory.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("session.db.unreadable-")
            })
            .count();
        assert!(aside >= 1, "the unreadable store was kept, not deleted");
        assert!(crate::archive::session_unlocks(&path, &KEY).unwrap());
    }
}
