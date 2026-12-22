use std::{
    fs::{self, OpenOptions},
    io::Write,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct GameProcess(pub Mutex<Option<Child>>);

fn launcher_data_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Không tìm thấy thư mục APPDATA".to_string())?;
    Ok(appdata.join(".CobblemonSMPLauncher"))
}

fn is_within(path: &Path, root: &Path) -> bool {
    let path = path.canonicalize().map_err(|e| e.to_string());
    let root = root.canonicalize().map_err(|e| e.to_string());
    matches!((path, root), (Ok(path), Ok(root)) if path.starts_with(&root))
}

fn append_log(log: &Arc<Mutex<std::fs::File>>, line: &str) {
    if let Ok(mut file) = log.lock() {
        let _ = writeln!(file, "{line}");
        let _ = file.flush();
    }
}

fn forward_output<R: Read + Send + 'static>(
    app: AppHandle,
    stream: R,
    prefix: &'static str,
    log: Arc<Mutex<std::fs::File>>,
) {
    thread::spawn(move || {
        for line in BufReader::new(stream).lines() {
            match line {
                Ok(line) => {
                    append_log(&log, &format!("{prefix}{line}"));
                    let _ = app.emit("game-log", format!("{prefix}{line}"));
                }
                Err(_) => break,
            }
        }
    });
}

#[tauri::command]
pub fn start_java_process(
    app: AppHandle,
    state: State<'_, GameProcess>,
    java_path: String,
    args: Vec<String>,
    working_dir: String,
) -> Result<u32, String> {
    let java = PathBuf::from(&java_path);
    let java_name = java
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if java_name != "java.exe" && java_name != "javaw.exe" {
        return Err("Chỉ chấp nhận java.exe hoặc javaw.exe".into());
    }
    if !java.is_file() {
        return Err("Không tìm thấy Java executable".into());
    }
    let root = launcher_data_dir()?;
    let cwd = PathBuf::from(working_dir);
    if !cwd.is_dir() || !is_within(&cwd, &root.join("instances")) {
        return Err("Thư mục chạy game không hợp lệ hoặc nằm ngoài thư mục instances".into());
    }
    if args.len() > 4096
        || args
            .iter()
            .any(|arg| arg.len() > 32768 || arg.contains('\0'))
    {
        return Err("Danh sách tham số Java không hợp lệ".into());
    }
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    if guard
        .as_mut()
        .is_some_and(|child| child.try_wait().ok().flatten().is_none())
    {
        return Err("Minecraft đang chạy".into());
    }
    *guard = None;
    let log_dir = cwd.join("launcher-logs");
    fs::create_dir_all(&log_dir)
        .map_err(|e| format!("Không tạo được thư mục log khởi chạy: {e}"))?;
    let log_path = log_dir.join("latest-launch.log");
    let log_file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&log_path)
        .map_err(|e| format!("Không tạo được log khởi chạy: {e}"))?;
    let log = Arc::new(Mutex::new(log_file));
    append_log(&log, &format!("Java: {}", java.display()));
    append_log(&log, &format!("Working directory: {}", cwd.display()));
    append_log(&log, &format!("Argument count: {}", args.len()));
    for (index, arg) in args.iter().enumerate() {
        append_log(&log, &format!("ARG[{index}]: {arg}"));
    }
    let mut command = Command::new(&java);
    command
        .args(&args)
        .current_dir(&cwd)
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("_JAVA_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Java's console subsystem otherwise opens a second black console window.
    // CREATE_NO_WINDOW hides only that console; Minecraft's LWJGL game window remains independent.
    #[cfg(windows)]
    command.creation_flags(0x08000000);

    let mut child = command.spawn().map_err(|e| {
        let message = format!("Không thể khởi chạy Java: {e}");
        append_log(&log, &message);
        message
    })?;
    let pid = child.id();
    append_log(&log, &format!("Started Java process PID={pid}"));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    *guard = Some(child);
    drop(guard);

    if let Some(stream) = stdout {
        forward_output(app.clone(), stream, "", Arc::clone(&log));
    }
    if let Some(stream) = stderr {
        forward_output(app.clone(), stream, "[ERR] ", Arc::clone(&log));
    }
    let app = app.clone();
    thread::spawn(move || loop {
        thread::sleep(std::time::Duration::from_millis(500));
        let outcome = match app.state::<GameProcess>().0.lock() {
            Ok(mut guard) => match guard.as_mut() {
                Some(active) if active.id() == pid => match active.try_wait() {
                    Ok(Some(status)) => {
                        append_log(&log, &format!("Java exited: {:?}", status.code()));
                        *guard = None;
                        Some(Some(status.code().unwrap_or(-1)))
                    }
                    Ok(None) => None,
                    Err(_) => Some(Some(-1)),
                },
                _ => Some(None),
            },
            Err(_) => Some(Some(-1)),
        };
        match outcome {
            Some(Some(code)) => {
                thread::sleep(std::time::Duration::from_millis(250));
                let log_lines: Vec<String> = fs::read_to_string(&log_path)
                    .unwrap_or_default()
                    .lines()
                    .rev()
                    .take(500)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(str::to_string)
                    .collect();
                let _ = app.emit(
                    "game-exited",
                    serde_json::json!({
                        "pid": pid,
                        "code": code,
                        "logPath": log_path.to_string_lossy(),
                        "logs": log_lines
                    }),
                );
                break;
            }
            Some(None) => break,
            None => {}
        }
    });
    Ok(pid)
}

#[tauri::command]
pub fn stop_java_process(state: State<'_, GameProcess>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    if let Some(child) = guard.as_mut() {
        child
            .kill()
            .map_err(|e| format!("Không thể dừng Minecraft: {e}"))?;
        let _ = child.wait();
        *guard = None;
    }
    Ok(())
}
