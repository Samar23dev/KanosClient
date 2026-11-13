use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::db::types::{ConnectionConfig, ConnectionType, QueryResult};
use crate::db::DatabaseDriver;
use crate::state::AppState;

#[derive(Clone, Copy)]
enum ExportFormat {
    Csv(u8),
    Json(bool),
    SqlInsert,
}

fn csv_delimiter(delimiter: Option<char>) -> Result<u8, String> {
    let delimiter = delimiter.unwrap_or(',');
    if !delimiter.is_ascii()
        || delimiter == '"'
        || (delimiter.is_ascii_control() && delimiter != '\t')
    {
        return Err("CSV delimiter must be one ASCII character other than a quote or control character (tab is allowed)".into());
    }
    Ok(delimiter as u8)
}

fn check_read_only(config: &ConnectionConfig) -> Result<(), String> {
    // SQLite checks each prepared statement with SQLite's native readonly API.
    // A SQL prefix/keyword check cannot safely enforce this for other drivers.
    if config.read_only_mode && config.connection_type != ConnectionType::Sqlite {
        return Err(
            "Query exports on read-only connections are currently supported only for SQLite".into(),
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn export_to_csv(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
    file_path: String,
    delimiter: Option<char>,
) -> Result<u64, String> {
    let format = ExportFormat::Csv(csv_delimiter(delimiter)?);
    export_query(app, state, session_id, sql, file_path, format).await
}

#[tauri::command]
pub async fn export_to_json(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
    file_path: String,
    pretty: bool,
) -> Result<u64, String> {
    export_query(
        app,
        state,
        session_id,
        sql,
        file_path,
        ExportFormat::Json(pretty),
    )
    .await
}

#[tauri::command]
pub async fn export_to_sql(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
    file_path: String,
) -> Result<u64, String> {
    export_query(
        app,
        state,
        session_id,
        sql,
        file_path,
        ExportFormat::SqlInsert,
    )
    .await
}

async fn export_query(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
    file_path: String,
    format: ExportFormat,
) -> Result<u64, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    check_read_only(&handle.lock().await.config)?;

    // This is native authorization for THIS invocation, not a JS file-dialog
    // grant. Do not run a blocking native dialog on the UI/async runtime thread.
    let destination = tauri::async_runtime::spawn_blocking(move || {
        let destination = Destination::new(Path::new(&file_path))?;
        let action = if destination.existed {
            "An existing file will be atomically replaced."
        } else {
            "A new file will be created. If a file appears here meanwhile, export will fail."
        };
        let approved = app
            .dialog()
            .message(format!(
                "Export query results to this exact file?\n\n{}\n\n{}\n\nThe SQL will execute once; only its first result is exported.",
                destination.path.display(), action
            ))
            .title("Authorize database export")
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show();
        if !approved {
            return Err("Export cancelled".to_string());
        }
        destination.revalidate()?;
        Ok(destination)
    })
    .await
    .map_err(|e| e.to_string())??;

    let session = handle.lock().await;
    check_read_only(&session.config)?;
    let result = execute_first(session.driver.as_ref(), &sql).await?;
    drop(session);
    tauri::async_runtime::spawn_blocking(move || {
        let Some(result) = result else { return Ok(0) };
        validate_result(&result, format)?;
        atomic_write(&destination, |file| serialize_result(file, &result, format))?;
        Ok(result.rows.len() as u64)
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn execute_first(
    driver: &dyn DatabaseDriver,
    sql: &str,
) -> Result<Option<QueryResult>, String> {
    // The existing trait buffers all results. Never rerun SQL to count rows or
    // serialize, and deliberately retain first-result (not first-nonempty) semantics.
    Ok(driver
        .execute_query(sql)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .next())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn export_table(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    table: String,
    schema: Option<String>,
    file_path: String,
    format: String,
    delimiter: Option<char>,
) -> Result<u64, String> {
    let format = match format.to_ascii_lowercase().as_str() {
        "csv" => ExportFormat::Csv(csv_delimiter(delimiter)?),
        "json" => ExportFormat::Json(true),
        other => return Err(format!("Unsupported format: {}", other)),
    };
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let sql = table_sql(
        &handle.lock().await.config.connection_type,
        &table,
        schema.as_deref(),
    )?;
    export_query(app, state, session_id, sql, file_path, format).await
}

fn table_sql(kind: &ConnectionType, table: &str, schema: Option<&str>) -> Result<String, String> {
    if matches!(kind, ConnectionType::Redis | ConnectionType::Mongodb) {
        return Err(format!("Table SQL exports are not supported for {}", kind));
    }
    let quote = |name: &str| -> Result<String, String> {
        if name.is_empty() || name.contains('\0') {
            return Err(
                "Table and schema identifiers must be nonempty and contain no NUL bytes".into(),
            );
        }
        Ok(match kind {
            ConnectionType::Mysql | ConnectionType::Mariadb => {
                // Backslash escaping depends on the server SQL mode. Refuse it
                // rather than allowing an identifier to escape its quoted context.
                if name.contains('\\') {
                    return Err("Backslashes in MySQL export identifiers are not supported".into());
                }
                format!("`{}`", name.replace('`', "``"))
            }
            ConnectionType::SqlServer => format!("[{}]", name.replace(']', "]]")),
            _ => format!("\"{}\"", name.replace('"', "\"\"")),
        })
    };
    let table = quote(table)?;
    let reference = match schema {
        Some(schema) => format!("{}.{}", quote(schema)?, table),
        None => table,
    };
    Ok(format!("SELECT * FROM {}", reference))
}

fn validate_result(result: &QueryResult, format: ExportFormat) -> Result<(), String> {
    if result
        .rows
        .iter()
        .any(|row| row.len() != result.fields.len())
    {
        return Err("Export result has a row whose width does not match its columns".into());
    }
    if matches!(format, ExportFormat::Json(_)) {
        let mut names = HashSet::new();
        for field in &result.fields {
            if !names.insert(&field.name) {
                return Err(format!(
                    "JSON export has duplicate column name {:?}; use unique SQL aliases",
                    field.name
                ));
            }
        }
    }
    Ok(())
}

// Serialize borrowed rows directly, avoiding another full copy of the result.
struct JsonRows<'a>(&'a QueryResult);
struct JsonRow<'a>(&'a QueryResult, &'a [serde_json::Value]);

impl Serialize for JsonRow<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.1.len()))?;
        for (field, value) in self.0.fields.iter().zip(self.1) {
            map.serialize_entry(&field.name, value)?;
        }
        map.end()
    }
}

impl Serialize for JsonRows<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.rows.len()))?;
        for row in &self.0.rows {
            seq.serialize_element(&JsonRow(self.0, row))?;
        }
        seq.end()
    }
}

fn serialize_result(
    mut writer: impl Write,
    result: &QueryResult,
    format: ExportFormat,
) -> Result<(), String> {
    validate_result(result, format)?;
    match format {
        ExportFormat::Csv(delimiter) => {
            let mut writer = csv::WriterBuilder::new()
                .delimiter(delimiter)
                .from_writer(writer);
            if !result.fields.is_empty() {
                writer
                    .write_record(result.fields.iter().map(|f| &f.name))
                    .map_err(|e| e.to_string())?;
            }
            for row in &result.rows {
                let record = row.iter().map(|value| match value {
                    serde_json::Value::Null => String::new(),
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                });
                writer.write_record(record).map_err(|e| e.to_string())?;
            }
            writer.flush().map_err(|e| e.to_string())
        }
        ExportFormat::Json(pretty) => if pretty {
            serde_json::to_writer_pretty(writer, &JsonRows(result))
        } else {
            serde_json::to_writer(writer, &JsonRows(result))
        }
        .map_err(|e| e.to_string()),
        ExportFormat::SqlInsert => {
            let table_name = "exported_table";
            let col_names: Vec<String> = result
                .fields
                .iter()
                .map(|f| format!("\"{}\"", f.name))
                .collect();
            let col_header = col_names.join(", ");

            for row in &result.rows {
                let vals: Vec<String> = row
                    .iter()
                    .map(|v| match v {
                        serde_json::Value::Null => "NULL".to_string(),
                        serde_json::Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
                        serde_json::Value::Number(n) => n.to_string(),
                        serde_json::Value::String(s) => format!("'{}'", s.replace('\'', "''")),
                        other => format!("'{}'", other.to_string().replace('\'', "''")),
                    })
                    .collect();
                let line = format!(
                    "INSERT INTO \"{}\" ({}) VALUES ({});\n",
                    table_name,
                    col_header,
                    vals.join(", ")
                );
                writer
                    .write_all(line.as_bytes())
                    .map_err(|e| e.to_string())?;
            }
            writer.flush().map_err(|e| e.to_string())
        }
    }
}

struct Destination {
    path: PathBuf,
    parent: File,
    existed: bool,
    // Windows denies directory renames while these ancestor handles are open.
    #[cfg(windows)]
    _ancestors: Vec<File>,
}

fn reject_special(metadata: &fs::Metadata) -> Result<(), String> {
    if metadata.file_type().is_symlink() {
        return Err("Export paths must not contain symbolic links".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("Export paths must not contain reparse points".into());
        }
    }
    Ok(())
}

impl Destination {
    fn new(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || path.to_string_lossy().chars().any(char::is_control) {
            return Err(
                "Export destination must be an absolute path without control characters".into(),
            );
        }
        if path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        {
            return Err("Export destination must not contain . or .. components".into());
        }
        #[cfg(windows)]
        validate_windows_path(path)?;
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        return Err("Safe atomic exports are not implemented on this platform".into());

        let name = path
            .file_name()
            .ok_or("Export destination must name a file")?;
        let parent_path = path
            .parent()
            .ok_or("Export destination needs a parent directory")?;
        let mut current = PathBuf::new();
        #[cfg(windows)]
        let mut ancestors = Vec::new();
        for component in parent_path.components() {
            current.push(component.as_os_str());
            // A Windows drive prefix alone (C:) is drive-relative, not its root.
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let metadata = fs::symlink_metadata(&current).map_err(|e| e.to_string())?;
            reject_special(&metadata)?;
            if !metadata.is_dir() {
                return Err("Export parent must be an existing directory".into());
            }
            #[cfg(windows)]
            ancestors.push(open_directory(&current)?);
        }
        let parent = open_directory(parent_path)?;
        let path = parent_path
            .canonicalize()
            .map_err(|e| e.to_string())?
            .join(name);
        let existed = destination_exists(&path)?;
        #[cfg(windows)]
        if existed {
            // std::fs has no atomic replace-with-identity-check API on Windows.
            // Never fall back to remove-then-rename (which can destroy the original).
            return Err(
                "Atomic overwrite is not supported on Windows; choose a new export file".into(),
            );
        }
        let destination = Self {
            path,
            parent,
            existed,
            #[cfg(windows)]
            _ancestors: ancestors,
        };
        destination.revalidate()?;
        Ok(destination)
    }

    fn revalidate(&self) -> Result<(), String> {
        let parent_path = self.path.parent().ok_or("Missing export parent")?;
        let mut current = PathBuf::new();
        for component in parent_path.components() {
            current.push(component.as_os_str());
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let metadata = fs::symlink_metadata(&current).map_err(|e| e.to_string())?;
            reject_special(&metadata)?;
            if !metadata.is_dir() {
                return Err("Export parent is no longer a directory".into());
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let expected = self.parent.metadata().map_err(|e| e.to_string())?;
            let actual = fs::metadata(parent_path).map_err(|e| e.to_string())?;
            if (expected.dev(), expected.ino()) != (actual.dev(), actual.ino()) {
                return Err("Export directory changed during authorization".into());
            }
        }
        let exists = destination_exists(&self.path)?;
        if exists != self.existed {
            return Err(
                "Export destination appeared or disappeared; authorize the export again".into(),
            );
        }
        Ok(())
    }
}

fn destination_exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            reject_special(&metadata)?;
            if !metadata.is_file() {
                return Err(
                    "Export destination must be a regular file, not a directory or device".into(),
                );
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn open_directory(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x02000000).share_mode(0x1 | 0x2);
    }
    options.open(path).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn validate_windows_path(path: &Path) -> Result<(), String> {
    use std::path::Prefix;
    if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
    {
        return Err(
            "Export requires a local drive path, not a device, UNC or verbatim path".into(),
        );
    }
    for component in path.components() {
        if let Component::Normal(name) = component {
            let name = name.to_string_lossy();
            let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
            if name.contains(':')
                || name.ends_with(['.', ' '])
                || matches!(
                    base.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                )
                || ((base.starts_with("COM") || base.starts_with("LPT"))
                    && matches!(
                        &base[3..],
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    ))
            {
                return Err(
                    "Export path contains a reserved device name or alternate data stream".into(),
                );
            }
        }
    }
    Ok(())
}

// Use directory-relative syscalls on Unix: rechecking path strings alone cannot
// prevent a parent-directory swap from redirecting the temporary file or rename.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod relative {
    use super::*;
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;

    fn name(path: &Path) -> Result<CString, String> {
        CString::new(
            path.file_name()
                .ok_or("Missing export filename")?
                .as_bytes(),
        )
        .map_err(|e| e.to_string())
    }

    pub fn create(parent: &File, path: &Path) -> Result<File, String> {
        let flags =
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC | libc::O_NOFOLLOW;
        let name = name(path)?;
        // SAFETY: valid live directory fd and NUL-terminated basename. O_EXCL
        // prevents opening any preexisting file (including symlinks).
        let fd = unsafe {
            libc::openat(
                parent.as_raw_fd(),
                name.as_ptr(),
                flags,
                0o600 as libc::c_uint,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        // SAFETY: openat returned a new owned file descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    pub fn publish(destination: &Destination, temp: &Path) -> Result<(), String> {
        let from = name(temp)?;
        let to = name(&destination.path)?;
        let fd = destination.parent.as_raw_fd();
        // SAFETY: both names and the pinned directory fd remain live. renameat
        // replaces the directory entry, never follows a destination symlink.
        // linkat is atomic no-clobber publication when overwrite wasn't approved.
        let status = unsafe {
            if destination.existed {
                libc::renameat(fd, from.as_ptr(), fd, to.as_ptr())
            } else {
                libc::linkat(fd, from.as_ptr(), fd, to.as_ptr(), 0)
            }
        };
        if status < 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    pub fn remove(parent: &File, path: &Path) {
        if let Ok(name) = name(path) {
            // SAFETY: valid basename and live directory fd; only our temp entry.
            unsafe {
                libc::unlinkat(parent.as_raw_fd(), name.as_ptr(), 0);
            }
        }
    }
}

struct TemporaryExport<'a> {
    destination: &'a Destination,
    path: PathBuf,
}

impl Drop for TemporaryExport<'_> {
    fn drop(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        relative::remove(&self.destination.parent, &self.path);
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = fs::remove_file(&self.path);
    }
}

fn atomic_write(
    destination: &Destination,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    destination.revalidate()?;
    let path = destination
        .path
        .with_file_name(format!(".kanos-export-{}.tmp", uuid::Uuid::new_v4()));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let mut file = relative::create(&destination.parent, &path)?;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let temp = TemporaryExport { destination, path };
    write(&mut file)?;
    file.flush().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    destination.revalidate()?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    relative::publish(destination, &temp.path)?;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fs::hard_link(&temp.path, &destination.path).map_err(|e| e.to_string())?;
    // Dropping temp cleans up the extra link after no-clobber publication, or
    // does nothing after rename. Never delete the old destination as a fallback.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::types::QueryField;
    use serde_json::json;

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let path = fixture_directory(&std::env::temp_dir())
                .join(format!("kanos-export-test-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn file(&self) -> PathBuf {
            self.0.join("export.data")
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn fixture_directory(path: &Path) -> PathBuf {
        // Resolve symlinked temp directories (notably /tmp on macOS).
        let canonical = path.canonicalize().unwrap();
        #[cfg(not(windows))]
        {
            canonical
        }
        #[cfg(windows)]
        {
            use std::path::Prefix;
            let mut ordinary = PathBuf::new();
            for component in canonical.components() {
                match component {
                    Component::Prefix(prefix) => match prefix.kind() {
                        Prefix::VerbatimDisk(drive) | Prefix::Disk(drive) => {
                            ordinary.push(format!("{}:", char::from(drive)));
                        }
                        _ => panic!("Export test fixtures require a local drive temp directory"),
                    },
                    other => ordinary.push(other.as_os_str()),
                }
            }
            // Do not blindly strip \\?\: that can change Windows path semantics.
            // Keep production validation strict and verify the normalized fixture
            // still resolves to the exact same directory.
            assert!(ordinary.is_absolute());
            validate_windows_path(&ordinary).unwrap();
            assert_eq!(ordinary.canonicalize().unwrap(), canonical);
            ordinary
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_fixtures_use_ordinary_drive_paths_without_relaxing_validation() {
        use std::path::Prefix;
        let dir = TestDirectory::new();
        assert!(
            matches!(dir.0.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        );
        let canonical = dir.0.canonicalize().unwrap();
        assert!(
            matches!(canonical.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::VerbatimDisk(_)))
        );
        assert_eq!(fixture_directory(&canonical), dir.0);
        validate_windows_path(&dir.file()).unwrap();
        let verbatim_file = canonical.join("export.data");
        assert!(validate_windows_path(&verbatim_file).is_err());
        assert!(Destination::new(&verbatim_file).is_err());

        let destination = Destination::new(&dir.file()).unwrap();
        atomic_write(&destination, |file| {
            file.write_all(b"export").map_err(|e| e.to_string())
        })
        .unwrap();
        drop(destination);
        // Windows overwrite remains intentionally unsupported, not delete/rename.
        assert!(Destination::new(&dir.file())
            .err()
            .unwrap()
            .contains("Atomic overwrite is not supported on Windows"));
        assert_eq!(fs::read(dir.file()).unwrap(), b"export");
    }

    fn result(names: &[&str], rows: Vec<Vec<serde_json::Value>>) -> QueryResult {
        QueryResult {
            fields: names
                .iter()
                .map(|name| QueryField {
                    name: (*name).into(),
                    data_type: None,
                })
                .collect(),
            row_count: rows.len(),
            rows,
            affected_rows: None,
            execution_time_ms: 0,
        }
    }

    #[tokio::test]
    async fn sqlite_executes_once_and_exports_only_the_first_result() {
        use crate::db::sqlite::SqliteDriver;
        let mut driver = SqliteDriver::new(ConnectionConfig {
            connection_type: ConnectionType::Sqlite,
            host: Some(":memory:".into()),
            ..Default::default()
        });
        driver.connect().await.unwrap();
        let dir = TestDirectory::new();
        let destination = Destination::new(&dir.file()).unwrap();
        let first = execute_first(&driver, "CREATE TABLE counter (n INTEGER); INSERT INTO counter VALUES (1); SELECT * FROM counter")
            .await.unwrap().unwrap();
        // Do not skip the empty CREATE result to export the later SELECT.
        assert!(first.rows.is_empty());
        let first = execute_first(
            &driver,
            "INSERT INTO counter VALUES (2) RETURNING n; SELECT 999 AS ignored",
        )
        .await
        .unwrap()
        .unwrap();
        atomic_write(&destination, |file| {
            serialize_result(file, &first, ExportFormat::Json(false))
        })
        .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(dir.file()).unwrap()).unwrap(),
            json!([{"n": 2}])
        );
        let count = execute_first(&driver, "SELECT count(*) FROM counter")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(count.rows, vec![vec![json!(2)]]);
        assert!(execute_first(&driver, "-- no statements")
            .await
            .unwrap()
            .is_none());
    }

    #[test]
    fn delimiters_are_validated_without_lossy_char_casts() {
        for delimiter in [',', ';', '|', '\t', ' '] {
            assert_eq!(csv_delimiter(Some(delimiter)).unwrap(), delimiter as u8);
        }
        for delimiter in ['é', '，', '"', '\0', '\n', '\r', '\u{7f}'] {
            assert!(csv_delimiter(Some(delimiter)).is_err());
        }
        assert_eq!(csv_delimiter(None).unwrap(), b',');
    }

    #[test]
    fn csv_roundtrips_escaping_null_and_json_values() {
        let data = result(
            &["a,header", "quoted\"header", "null", "nested"],
            vec![vec![
                json!("a,b\nnext"),
                json!("\"quoted\""),
                json!(null),
                json!({"a": 1}),
            ]],
        );
        let mut output = Vec::new();
        serialize_result(&mut output, &data, ExportFormat::Csv(b',')).unwrap();
        let mut reader = csv::Reader::from_reader(output.as_slice());
        assert_eq!(reader.headers().unwrap().get(0), Some("a,header"));
        let record = reader.records().next().unwrap().unwrap();
        assert_eq!(
            record.iter().collect::<Vec<_>>(),
            vec!["a,b\nnext", "\"quoted\"", "", "{\"a\":1}"]
        );
        assert!(reader.records().next().is_none());
    }

    #[test]
    fn json_is_valid_for_empty_rows_and_preserves_null() {
        for pretty in [false, true] {
            for data in [
                result(&["a"], vec![]),
                result(&[], vec![vec![]]),
                result(&["a"], vec![vec![json!(null)]]),
            ] {
                let mut output = Vec::new();
                serialize_result(&mut output, &data, ExportFormat::Json(pretty)).unwrap();
                let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
                let expected = if data.rows.is_empty() {
                    json!([])
                } else if data.fields.is_empty() {
                    json!([{}])
                } else {
                    json!([{"a": null}])
                };
                assert_eq!(value, expected);
            }
        }
        let mut output = Vec::new();
        serialize_result(
            &mut output,
            &result(&["a"], vec![]),
            ExportFormat::Csv(b','),
        )
        .unwrap();
        assert_eq!(output, b"a\n");
    }

    #[test]
    fn duplicate_json_columns_and_malformed_rows_fail() {
        for rows in [vec![], vec![vec![json!(1), json!(2)]]] {
            let data = result(&["same", "same"], rows);
            assert!(
                serialize_result(Vec::new(), &data, ExportFormat::Json(false))
                    .unwrap_err()
                    .contains("duplicate")
            );
            assert!(serialize_result(Vec::new(), &data, ExportFormat::Csv(b',')).is_ok());
        }
        for format in [ExportFormat::Csv(b','), ExportFormat::Json(true)] {
            assert!(serialize_result(Vec::new(), &result(&["a"], vec![vec![]]), format).is_err());
        }
    }

    #[test]
    fn dialect_identifiers_are_quoted_including_schema() {
        assert_eq!(
            table_sql(&ConnectionType::Sqlite, "a\"b", Some("s\";--")).unwrap(),
            "SELECT * FROM \"s\"\";--\".\"a\"\"b\""
        );
        assert_eq!(
            table_sql(&ConnectionType::Postgres, "a.b", None).unwrap(),
            "SELECT * FROM \"a.b\""
        );
        for kind in [ConnectionType::Mysql, ConnectionType::Mariadb] {
            assert_eq!(
                table_sql(&kind, "t`x", Some("s`x")).unwrap(),
                "SELECT * FROM `s``x`.`t``x`"
            );
            assert!(table_sql(&kind, "a\\b", None).is_err());
        }
        assert_eq!(
            table_sql(&ConnectionType::SqlServer, "t]x", Some("s]x")).unwrap(),
            "SELECT * FROM [s]]x].[t]]x]"
        );
        for kind in [ConnectionType::Redis, ConnectionType::Mongodb] {
            assert!(table_sql(&kind, "table", None).is_err());
        }
        assert!(table_sql(&ConnectionType::Sqlite, "", None).is_err());
        assert!(table_sql(&ConnectionType::Sqlite, "table", Some("bad\0schema")).is_err());
    }

    #[test]
    fn read_only_query_exports_require_sqlite_enforcement() {
        for kind in [
            ConnectionType::Sqlite,
            ConnectionType::Postgres,
            ConnectionType::Mysql,
            ConnectionType::Mariadb,
            ConnectionType::SqlServer,
            ConnectionType::Redis,
            ConnectionType::Mongodb,
        ] {
            let config = ConnectionConfig {
                connection_type: kind,
                read_only_mode: true,
                ..Default::default()
            };
            assert_eq!(
                check_read_only(&config).is_ok(),
                config.connection_type == ConnectionType::Sqlite
            );
        }
    }

    #[test]
    fn atomic_new_file_and_failed_write_cleanup() {
        let dir = TestDirectory::new();
        let destination = Destination::new(&dir.file()).unwrap();
        assert!(atomic_write(&destination, |file| {
            file.write_all(b"partial").unwrap();
            Err("simulated serialization failure".into())
        })
        .is_err());
        assert!(!dir.file().exists());
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
        atomic_write(&destination, |file| {
            file.write_all(b"complete").map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(fs::read(dir.file()).unwrap(), b"complete");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn overwrite_failure_preserves_original_and_success_replaces_atomically() {
        let dir = TestDirectory::new();
        fs::write(dir.file(), b"original").unwrap();
        let old = File::open(dir.file()).unwrap();
        let destination = Destination::new(&dir.file()).unwrap();
        assert!(atomic_write(&destination, |_| Err("failed".into())).is_err());
        assert_eq!(fs::read(dir.file()).unwrap(), b"original");
        atomic_write(&destination, |file| {
            file.write_all(b"replacement").map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(fs::read(dir.file()).unwrap(), b"replacement");
        use std::io::Read;
        let mut contents = String::new();
        (&old).read_to_string(&mut contents).unwrap();
        assert_eq!(contents, "original");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn destinations_reject_relative_directories_and_newly_appearing_files() {
        let dir = TestDirectory::new();
        assert!(Destination::new(Path::new("relative.csv")).is_err());
        assert!(Destination::new(&dir.0).is_err());
        assert!(Destination::new(&dir.0.join("missing").join("file")).is_err());
        let destination = Destination::new(&dir.file()).unwrap();
        assert!(atomic_write(&destination, |file| {
            file.write_all(b"export").unwrap();
            fs::write(dir.file(), b"someone else's file").unwrap();
            Ok(())
        })
        .is_err());
        assert_eq!(fs::read(dir.file()).unwrap(), b"someone else's file");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn destinations_reject_symlinks_devices_fifos_and_parent_swaps() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::symlink;

        let dir = TestDirectory::new();
        symlink(dir.0.join("missing"), dir.file()).unwrap();
        assert!(Destination::new(&dir.file()).is_err());
        fs::remove_file(dir.file()).unwrap();
        symlink(&dir.0, dir.0.join("link")).unwrap();
        assert!(Destination::new(&dir.0.join("link").join("file")).is_err());
        assert!(Destination::new(Path::new("/dev/null")).is_err());
        let fifo_path = dir.0.join("fifo");
        let fifo_name = CString::new(fifo_path.as_os_str().as_bytes()).unwrap();
        // SAFETY: valid NUL-terminated path; creating, never opening, the FIFO.
        assert_eq!(
            unsafe { libc::mkfifo(fifo_name.as_ptr(), 0o600 as libc::mode_t) },
            0,
            "{}",
            io::Error::last_os_error()
        );
        assert!(Destination::new(&fifo_path).is_err());
        let child = dir.0.join("child");
        fs::create_dir(&child).unwrap();
        let destination = Destination::new(&child.join("file")).unwrap();
        let moved = dir.0.join("moved");
        assert!(atomic_write(&destination, |file| {
            file.write_all(b"export").unwrap();
            fs::rename(&child, &moved).unwrap();
            fs::create_dir(&child).unwrap();
            Ok(())
        })
        .is_err());
        assert!(!child.join("file").exists());
        assert_eq!(fs::read_dir(&moved).unwrap().count(), 0);
    }
}
