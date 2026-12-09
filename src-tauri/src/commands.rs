use crate::models::{ConnectRequest, Database, GlobalConfig, ProxyEvent};
use crate::store::DataStore;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

// ===== STATE for active PTY sessions =====
static NEXT_RUN_ID: AtomicU64 = AtomicU64::new(1);

pub struct PtySession {
    // Identifies this run, so a finishing thread never removes a newer session of the same db
    id: u64,
    writer: Box<dyn Write + Send>,
    // The reader thread blocks in read() while tsh is silent, so stopping has to kill the child
    killer: Box<dyn ChildKiller + Send + Sync>,
}

pub struct PtySessions {
    // db_id -> running session
    sessions: HashMap<String, PtySession>,
    // db_id -> newest run started. An older run that finishes later must stay silent, or its
    // trailing output and `closed` event would be taken for the new run's by the frontend
    latest: HashMap<String, u64>,
}

impl PtySessions {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            latest: HashMap::new(),
        }
    }

    fn begin(&mut self, db_id: &str) -> u64 {
        self.stop(db_id);
        let run_id = NEXT_RUN_ID.fetch_add(1, Ordering::Relaxed);
        self.latest.insert(db_id.to_string(), run_id);
        run_id
    }

    fn is_latest(&self, db_id: &str, run_id: u64) -> bool {
        self.latest.get(db_id) == Some(&run_id)
    }

    fn stop(&mut self, db_id: &str) {
        if let Some(mut session) = self.sessions.remove(db_id) {
            let _ = session.killer.kill();
        }
    }
}

// ===== DATABASE COMMANDS =====

#[tauri::command]
pub fn get_databases(store: State<'_, Arc<DataStore>>) -> Vec<Database> {
    store.get_databases()
}

#[tauri::command]
pub fn save_database(db: Database, store: State<'_, Arc<DataStore>>) -> Result<(), String> {
    store.save_database(db)
}

#[tauri::command]
pub fn delete_database(id: String, store: State<'_, Arc<DataStore>>) -> Result<(), String> {
    store.delete_database(&id)
}

// ===== CONFIG COMMANDS =====

#[tauri::command]
pub fn get_config(store: State<'_, Arc<DataStore>>) -> GlobalConfig {
    store.get_config()
}

#[tauri::command]
pub fn save_config(config: GlobalConfig, store: State<'_, Arc<DataStore>>) -> Result<(), String> {
    store.save_config(config)
}

#[tauri::command(async)]
pub fn tsh_logout() -> Result<(), String> {
    let path_env = match std::env::var("PATH") {
        Ok(p) => format!("{}:/usr/local/bin:/opt/homebrew/bin", p),
        Err(_) => "/usr/bin:/bin:/usr/sbin:/sbin:/usr/local/bin:/opt/homebrew/bin".to_string(),
    };

    let output = std::process::Command::new("sh")
        .args(["-c", "tsh logout"])
        .env("PATH", path_env)
        .output()
        .map_err(|e| format!("Failed to run tsh logout: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let msg = if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() };
        return Err(format!("tsh logout failed: {}", msg));
    }

    Ok(())
}

// ===== PROXY COMMANDS =====

#[tauri::command]
pub async fn start_proxy(
    request: ConnectRequest,
    app: AppHandle,
    store: State<'_, Arc<DataStore>>,
    sessions: State<'_, Arc<Mutex<PtySessions>>>,
) -> Result<(), String> {
    let db_id = request.db_id.clone();

    // Stops the previous run for this db_id, if any, and claims the newest run id
    let run_id = sessions.lock().unwrap().begin(&db_id);

    // Look up DB
    let dbs = store.get_databases();
    let db = dbs
        .into_iter()
        .find(|d| d.id == request.db_id)
        .ok_or_else(|| "Database not found".to_string())?;

    let cfg = store.get_config();

    let port = if request.port.is_empty() {
        "6666".to_string()
    } else {
        request.port.clone()
    };

    let full_cmd = if db.db_type == "redis" {
        redis_command(&cfg, &db, &port)
    } else {
        database_command(&cfg, &db, &request, &port)
    };

    let event_name = format!("proxy-output-{}", db_id);
    let event_name_clone = event_name.clone();
    let db_id_clone = db_id.clone();

    // Emit start message
    let _ = app.emit(&event_name, ProxyEvent {
        text: format!("=> Executing: {}\r\n\r\n", full_cmd),
        event_type: "output".to_string(),
    });

    // Spawn PTY in separate thread
    let sessions_arc = Arc::clone(&sessions);
    let app_clone = app.clone();

    std::thread::spawn(move || {
        let emit = |event_type: &str, text: String| {
            let current = sessions_arc.lock().unwrap().is_latest(&db_id_clone, run_id);
            if current {
                let _ = app_clone.emit(&event_name_clone, ProxyEvent {
                    text,
                    event_type: event_type.to_string(),
                });
            }
        };

        let pty_system = native_pty_system();

        let pair = match pty_system.openpty(PtySize {
            rows: 24,
            cols: 120,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            Ok(p) => p,
            Err(e) => {
                emit("error", format!("Error opening PTY: {}\r\n", e));
                emit("closed", String::new());
                return;
            }
        };

        #[cfg(target_os = "windows")]
        let mut cmd = {
            let mut c = CommandBuilder::new("cmd.exe");
            c.arg("/C");
            c
        };

        #[cfg(not(target_os = "windows"))]
        let mut cmd = {
            let mut c = CommandBuilder::new("sh");
            // GUI apps on macOS/Linux don't inherit the shell's PATH, so we explicitly add common tsh paths
            if let Ok(current_path) = std::env::var("PATH") {
                c.env("PATH", format!("{}:/usr/local/bin:/opt/homebrew/bin", current_path));
            } else {
                c.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin:/usr/local/bin:/opt/homebrew/bin");
            }
            c.arg("-c");
            c
        };

        cmd.arg(&full_cmd);

        let mut child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                emit("error", format!("Error spawning command: {}\r\n", e));
                emit("closed", String::new());
                return;
            }
        };

        // Store writer and killer for this run
        let writer = pair.master.take_writer().unwrap();
        {
            let mut sess = sessions_arc.lock().unwrap();
            // Superseded while spawning: nobody can reach this child through the map, so end it here
            if !sess.is_latest(&db_id_clone, run_id) {
                drop(sess);
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            sess.sessions.insert(
                db_id_clone.clone(),
                PtySession {
                    id: run_id,
                    writer,
                    killer: child.clone_killer(),
                },
            );
        }

        let mut reader = pair.master.try_clone_reader().unwrap();
        let mut buf = [0u8; 1024];

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let raw = &buf[..n];
                    // Strip ANSI escape codes
                    let text = strip_ansi(raw);
                    emit("output", text);
                }
                Err(_) => break,
            }
        }

        // Kill too, in case the loop ended on a read error, so wait() cannot hang
        let _ = child.kill();
        let _ = child.wait();

        {
            let mut sess = sessions_arc.lock().unwrap();
            if sess.sessions.get(&db_id_clone).is_some_and(|s| s.id == run_id) {
                sess.sessions.remove(&db_id_clone);
            }
        }

        emit("closed", String::new());
    });

    Ok(())
}

fn database_command(cfg: &GlobalConfig, db: &Database, request: &ConnectRequest, port: &str) -> String {
    let db_user = if request.access_type == "write" {
        "telewriter"
    } else {
        "telereader"
    };

    let tsh_db_user = if request.provider == "gcp" {
        format!("{}@your-gcp-project.iam", db_user)
    } else {
        db_user.to_string()
    };

    format!(
        "tsh login --proxy='{}' --user='{}' && tsh db login --db-user='{}' --db-name='{}' '{}' && tsh proxy db --db-user='{}' --db-name='{}' --tunnel='{}' --port='{}'",
        cfg.teleport_proxy,
        cfg.teleport_user,
        tsh_db_user,
        db.db_name,
        db.db_instance,
        tsh_db_user,
        db.db_name,
        db.db_instance,
        port,
    )
}

// Redis/Valkey has no db user or db name to pick and no `tsh db login` step: login, then tunnel
fn redis_command(cfg: &GlobalConfig, db: &Database, port: &str) -> String {
    format!(
        "tsh login --proxy='{}' --user='{}' && tsh proxy db --tunnel --port='{}' '{}'",
        cfg.teleport_proxy, cfg.teleport_user, port, db.db_instance,
    )
}

#[tauri::command]
pub fn stop_proxy(
    db_id: String,
    sessions: State<'_, Arc<Mutex<PtySessions>>>,
) -> Result<(), String> {
    sessions.lock().unwrap().stop(&db_id);
    Ok(())
}

#[tauri::command]
pub fn send_input(
    db_id: String,
    input: String,
    sessions: State<'_, Arc<Mutex<PtySessions>>>,
) -> Result<(), String> {
    let mut sess = sessions.lock().unwrap();
    if let Some(session) = sess.sessions.get_mut(&db_id) {
        session
            .writer
            .write_all(input.as_bytes())
            .map_err(|e| e.to_string())?;
        session.writer.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ===== DOCK & ATTENTION COMMANDS =====

#[tauri::command]
pub fn set_dock_badge(app_handle: tauri::AppHandle, count: Option<i64>) -> Result<(), String> {
    for (_, window) in app_handle.webview_windows() {
        let _ = window.set_badge_count(count);
    }
    Ok(())
}

#[tauri::command]
pub fn request_user_attention(window: tauri::WebviewWindow, critical: bool) -> Result<(), String> {
    let attention_type = if critical {
        Some(tauri::UserAttentionType::Critical)
    } else {
        None
    };
    window.request_user_attention(attention_type).map_err(|e| e.to_string())
}


// ===== ANSI STRIP HELPER =====
fn strip_ansi(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes).to_string();
    // Remove ESC sequences
    let re_simple = regex_simple(&s);
    re_simple
}

fn regex_simple(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    // consume until final byte (letter)
                    loop {
                        match chars.next() {
                            Some(ch) if ch.is_ascii_alphabetic() => break,
                            None => break,
                            _ => {}
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // consume until ST (ESC \) or BEL
                    loop {
                        match chars.next() {
                            Some('\x07') => break,
                            Some('\x1b') => { chars.next(); break; }
                            None => break,
                            _ => {}
                        }
                    }
                }
                _ => { chars.next(); }
            }
        } else {
            out.push(c);
        }
    }
    out
}
