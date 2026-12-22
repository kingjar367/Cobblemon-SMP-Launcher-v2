use reqwest::blocking::Client;
use serde::Serialize;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter};

const ASSET_BASE: &str = "https://resources.download.minecraft.net";

#[derive(Clone)]
struct DownloadTask {
    url: String,
    path: PathBuf,
    sha1: Option<String>,
    size: Option<u64>,
    kind: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledResources {
    pub client_jar: String,
    pub libraries: Vec<String>,
    pub natives_dir: String,
    pub assets_dir: String,
    pub asset_index: String,
    pub downloaded: usize,
    pub total: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledFabric {
    pub main_class: String,
    pub libraries: Vec<String>,
    pub downloaded: usize,
    pub total: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntime {
    pub java_path: String,
    pub major_version: u64,
    pub downloaded: usize,
    pub total: usize,
}

fn launcher_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "KhĂ´ng tĂ¬m tháº¥y thÆ° má»¥c APPDATA".to_string())?;
    Ok(appdata.join(".CobblemonSMPLauncher").join("launcher"))
}

fn safe_relative_path(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if value.is_empty()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(format!("ÄÆ°á»ng dáº«n tĂ i nguyĂªn khĂ´ng an toĂ n: {value}"));
    }
    Ok(path.to_path_buf())
}

fn sha1_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}

fn is_valid_file(path: &Path, expected_sha1: Option<&str>, expected_size: Option<u64>) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if expected_size.is_some_and(|size| metadata.len() != size) {
        return false;
    }
    if let Some(expected) = expected_sha1 {
        let Ok(bytes) = fs::read(path) else {
            return false;
        };
        return sha1_hex(&bytes).eq_ignore_ascii_case(expected);
    }
    metadata.len() > 0
}

fn download_one(client: &Client, task: &DownloadTask) -> Result<bool, String> {
    if is_valid_file(&task.path, task.sha1.as_deref(), task.size) {
        return Ok(false);
    }
    let parsed =
        reqwest::Url::parse(&task.url).map_err(|e| format!("URL táº£i khĂ´ng há»£p lá»‡: {e}"))?;
    if parsed.scheme() != "https" {
        return Err(format!("Tá»« chá»‘i URL khĂ´ng dĂ¹ng HTTPS: {}", task.url));
    }
    let response = client
        .get(parsed)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Táº£i {} tháº¥t báº¡i: {e}", task.url))?;
    let bytes = response
        .bytes()
        .map_err(|e| format!("KhĂ´ng Ä‘á»c Ä‘Æ°á»£c dá»¯ liá»‡u táº£i vá»: {e}"))?;
    if task.size.is_some_and(|size| bytes.len() as u64 != size) {
        return Err(format!(
            "KĂ­ch thÆ°á»›c file khĂ´ng khá»›p: {}",
            task.path.display()
        ));
    }
    if task
        .sha1
        .as_deref()
        .is_some_and(|expected| !sha1_hex(&bytes).eq_ignore_ascii_case(expected))
    {
        return Err(format!("SHA-1 khĂ´ng khá»›p: {}", task.path.display()));
    }
    let parent = task.path.parent().ok_or("ÄÆ°á»ng dáº«n file khĂ´ng há»£p lá»‡")?;
    fs::create_dir_all(parent).map_err(|e| format!("KhĂ´ng táº¡o Ä‘Æ°á»£c thÆ° má»¥c: {e}"))?;
    let temp = task.path.with_extension(format!("{}.tmp", task.kind));
    let mut file = File::create(&temp).map_err(|e| format!("KhĂ´ng táº¡o Ä‘Æ°á»£c file táº¡m: {e}"))?;
    file.write_all(&bytes)
        .map_err(|e| format!("KhĂ´ng ghi Ä‘Æ°á»£c file táº¡m: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("KhĂ´ng Ä‘á»“ng bá»™ Ä‘Æ°á»£c file táº¡m: {e}"))?;
    if task.path.exists() {
        fs::remove_file(&task.path).map_err(|e| format!("KhĂ´ng thay tháº¿ Ä‘Æ°á»£c file cÅ©: {e}"))?;
    }
    fs::rename(&temp, &task.path).map_err(|e| format!("KhĂ´ng hoĂ n táº¥t lÆ°u file: {e}"))?;
    Ok(true)
}

fn current_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn native_classifier() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "natives-windows"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "natives-windows-arm64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86"))]
    {
        "natives-windows-x86"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "natives-macos-arm64"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "natives-macos"
    }
    #[cfg(target_os = "linux")]
    {
        "natives-linux"
    }
}

fn library_applies(library: &Value) -> bool {
    let Some(rules) = library.get("rules").and_then(Value::as_array) else {
        return true;
    };
    let mut allowed = false;
    for rule in rules {
        let os_matches = rule
            .get("os")
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            .map_or(true, |name| name == current_os());
        if os_matches {
            allowed = rule.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

fn add_download(
    tasks: &mut Vec<DownloadTask>,
    url: &str,
    path: PathBuf,
    sha1: Option<&str>,
    size: Option<u64>,
    kind: &'static str,
) {
    tasks.push(DownloadTask {
        url: url.to_string(),
        path,
        sha1: sha1.map(str::to_string),
        size,
        kind,
    });
}

fn extract_native(jar: &Path, destination: &Path, excludes: &[String]) -> Result<(), String> {
    let file = File::open(jar).map_err(|e| format!("KhĂ´ng má»Ÿ Ä‘Æ°á»£c native archive: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Native archive lá»—i: {e}"))?;
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if name.starts_with("META-INF/") || excludes.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        let Some(file_name) = Path::new(&name).file_name() else {
            continue;
        };
        let extension = Path::new(&name)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("");
        if !["dll", "so", "dylib", "jnilib"]
            .iter()
            .any(|ext| extension.eq_ignore_ascii_case(ext))
        {
            continue;
        }
        let output = destination.join(file_name);
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        fs::write(output, bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn emit_progress(app: &AppHandle, phase: &str, done: usize, total: usize, log: String) {
    let percent = done
        .saturating_mul(100)
        .checked_div(total)
        .unwrap_or(100)
        .min(100);
    let _ = app.emit(
        "launcher:progress",
        serde_json::json!({
            "phase": phase, "percent": percent, "doneFiles": done, "totalFiles": total, "log": log
        }),
    );
}

#[tauri::command]
pub async fn install_minecraft_resources(
    app: AppHandle,
    game_version: String,
) -> Result<InstalledResources, String> {
    tauri::async_runtime::spawn_blocking(move || {
        install_minecraft_resources_blocking(app, game_version)
    })
    .await
    .map_err(|error| format!("Worker táº£i Minecraft resources bá»‹ lá»—i: {error}"))?
}

fn install_minecraft_resources_blocking(
    app: AppHandle,
    game_version: String,
) -> Result<InstalledResources, String> {
    if game_version.is_empty()
        || game_version.len() > 64
        || !game_version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("Minecraft version ID khĂ´ng há»£p lá»‡".into());
    }
    let root = launcher_dir()?;
    let version_dir = root.join("versions").join(&game_version);
    let metadata_path = version_dir.join(format!("{game_version}.json"));
    let metadata: Value = serde_json::from_slice(
        &fs::read(&metadata_path)
            .map_err(|e| format!("ChÆ°a cĂ³ metadata Minecraft Ä‘Ă£ xĂ¡c thá»±c: {e}"))?,
    )
    .map_err(|e| format!("Metadata Minecraft khĂ´ng há»£p lá»‡: {e}"))?;

    let libraries_dir = root.join("libraries");
    let assets_dir = root.join("assets");
    let natives_dir = version_dir.join("natives");
    fs::create_dir_all(&version_dir).map_err(|e| e.to_string())?;
    // Minecraft 1.21.x metadata represents native classifiers as ordinary
    // artifacts whose Maven name ends in :natives-windows. Always create the
    // directory even when a metadata variant contains no native archives.
    fs::create_dir_all(&natives_dir).map_err(|e| e.to_string())?;
    let mut tasks = Vec::new();
    let mut native_archives: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let mut classpath = Vec::new();

    if let Some(libraries) = metadata.get("libraries").and_then(Value::as_array) {
        for library in libraries.iter().filter(|lib| library_applies(lib)) {
            let downloads = &library["downloads"];
            if let Some(artifact) = downloads.get("artifact") {
                if let (Some(url), Some(relative)) =
                    (artifact["url"].as_str(), artifact["path"].as_str())
                {
                    let relative = safe_relative_path(relative)?;
                    let path = libraries_dir.join(relative);
                    let artifact_name = library
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let native_suffix = format!(":{}", native_classifier());
                    if artifact_name.contains(&native_suffix)
                        || Path::new(relative)
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.contains(native_classifier()))
                    {
                        let excludes = library
                            .get("extract")
                            .and_then(|v| v.get("exclude"))
                            .and_then(Value::as_array)
                            .map(|items| {
                                items
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                        add_download(
                            &mut tasks,
                            url,
                            path.clone(),
                            artifact["sha1"].as_str(),
                            artifact["size"].as_u64(),
                            "native",
                        );
                        native_archives.push((path, excludes));
                    } else {
                        classpath.push(path.clone());
                        add_download(
                            &mut tasks,
                            url,
                            path,
                            artifact["sha1"].as_str(),
                            artifact["size"].as_u64(),
                            "library",
                        );
                    }
                }
            }
            if let Some(native_key) = library
                .get("natives")
                .and_then(|v| v.get(current_os()))
                .and_then(Value::as_str)
            {
                let classifier = library
                    .get("downloads")
                    .and_then(|v| v.get("classifiers"))
                    .and_then(|v| v.get(native_key));
                if let Some(native) = classifier {
                    if let (Some(url), Some(relative)) =
                        (native["url"].as_str(), native["path"].as_str())
                    {
                        let path = libraries_dir.join(safe_relative_path(relative)?);
                        let excludes = library
                            .get("extract")
                            .and_then(|v| v.get("exclude"))
                            .and_then(Value::as_array)
                            .map(|items| {
                                items
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                        add_download(
                            &mut tasks,
                            url,
                            path.clone(),
                            native["sha1"].as_str(),
                            native["size"].as_u64(),
                            "native",
                        );
                        native_archives.push((path, excludes));
                    }
                }
            }
        }
    }

    let asset_index = metadata
        .get("assetIndex")
        .ok_or("Metadata thiáº¿u assetIndex")?;
    let index_id = asset_index["id"].as_str().ok_or("Asset index thiáº¿u ID")?;
    let index_url = asset_index["url"].as_str().ok_or("Asset index thiáº¿u URL")?;
    let index_path = assets_dir.join("indexes").join(format!("{index_id}.json"));
    add_download(
        &mut tasks,
        index_url,
        index_path.clone(),
        asset_index["sha1"].as_str(),
        asset_index["size"].as_u64(),
        "index",
    );

    // Fetch the small asset index before building the object download queue.
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(90))
        .user_agent("CobblemonSMPLauncher/0.2.0")
        .build()
        .map_err(|e| e.to_string())?;
    let index_task = tasks.pop().ok_or("KhĂ´ng táº¡o Ä‘Æ°á»£c tĂ¡c vá»¥ asset index")?;
    emit_progress(
        &app,
        "libraries",
        0,
        tasks.len(),
        "Äang táº£i Minecraft libraries...".into(),
    );
    let mut completed = 0usize;
    let mut downloaded = 0usize;
    let total_libs = tasks.len();
    run_download_queue(
        &client,
        &tasks,
        8,
        |done, _| {
            completed = done;
            emit_progress(
                &app,
                "libraries",
                done,
                total_libs,
                format!("Libraries: {done}/{total_libs}"),
            );
        },
        &mut downloaded,
    )?;

    download_one(&client, &index_task)?;
    let index_bytes =
        fs::read(&index_path).map_err(|e| format!("KhĂ´ng Ä‘á»c Ä‘Æ°á»£c asset index: {e}"))?;
    let index_json: Value =
        serde_json::from_slice(&index_bytes).map_err(|e| format!("Asset index JSON lá»—i: {e}"))?;
    let objects = index_json
        .get("objects")
        .and_then(Value::as_object)
        .ok_or("Asset index thiáº¿u objects")?;
    let mut asset_tasks = Vec::with_capacity(objects.len());
    for object in objects.values() {
        let hash = object["hash"].as_str().ok_or("Asset object thiáº¿u SHA-1")?;
        if hash.len() != 40 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Asset object cĂ³ SHA-1 khĂ´ng há»£p lá»‡".into());
        }
        let relative = PathBuf::from(&hash[..2]).join(hash);
        add_download(
            &mut asset_tasks,
            &format!("{ASSET_BASE}/{}/{}", &hash[..2], hash),
            assets_dir.join("objects").join(relative),
            Some(hash),
            object["size"].as_u64(),
            "asset",
        );
    }
    let asset_total = asset_tasks.len();
    emit_progress(
        &app,
        "assets",
        0,
        asset_total,
        format!("Äang kiá»ƒm tra {} assets...", asset_total),
    );
    run_download_queue(
        &client,
        &asset_tasks,
        16,
        |done, total| {
            emit_progress(
                &app,
                "assets",
                done,
                total,
                format!("Assets: {done}/{total}"),
            );
        },
        &mut downloaded,
    )?;

    for (archive, excludes) in &native_archives {
        extract_native(archive, &natives_dir, excludes)?;
    }

    let client_download = metadata
        .get("downloads")
        .and_then(|v| v.get("client"))
        .ok_or("Metadata thiáº¿u client.jar")?;
    let client_jar = version_dir.join(format!("{game_version}.jar"));
    let client_task = DownloadTask {
        url: client_download["url"]
            .as_str()
            .ok_or("Client jar thiáº¿u URL")?
            .to_string(),
        path: client_jar.clone(),
        sha1: client_download["sha1"].as_str().map(str::to_string),
        size: client_download["size"].as_u64(),
        kind: "client",
    };
    if download_one(&client, &client_task)? {
        downloaded += 1;
    }
    classpath.retain(|path| path.exists());
    let marker = version_dir.join(".assets.ready");
    fs::write(marker, chrono::Utc::now().to_rfc3339()).map_err(|e| e.to_string())?;
    emit_progress(
        &app,
        "done",
        1,
        1,
        "Minecraft libraries vĂ  assets Ä‘Ă£ sáºµn sĂ ng".into(),
    );
    Ok(InstalledResources {
        client_jar: client_jar.to_string_lossy().into_owned(),
        libraries: classpath
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        natives_dir: natives_dir.to_string_lossy().into_owned(),
        assets_dir: assets_dir.to_string_lossy().into_owned(),
        asset_index: index_id.to_string(),
        downloaded,
        total: total_libs + asset_total + 1,
    })
}

fn run_download_queue<F>(
    client: &Client,
    tasks: &[DownloadTask],
    concurrency: usize,
    mut on_progress: F,
    downloaded: &mut usize,
) -> Result<(), String>
where
    F: FnMut(usize, usize) + Send,
{
    if tasks.is_empty() {
        return Ok(());
    }
    let queue = Arc::new(Mutex::new(tasks.iter().cloned().enumerate()));
    let (tx, rx) = mpsc::channel();
    let workers = concurrency.min(tasks.len());
    thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let tx = tx.clone();
            let client = client.clone();
            scope.spawn(move || loop {
                let task = queue.lock().ok().and_then(|mut q| q.next());
                let Some((index, task)) = task else { break };
                let result = download_one(&client, &task);
                if tx.send((index, result)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        let mut results: Vec<Option<Result<bool, String>>> =
            (0..tasks.len()).map(|_| None).collect();
        let mut received = 0;
        while let Ok((index, result)) = rx.recv() {
            results[index] = Some(result);
            received += 1;
            on_progress(received, tasks.len());
        }
        for result in results.into_iter().flatten() {
            match result {
                Ok(true) => *downloaded += 1,
                Ok(false) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    })
}

#[tauri::command]
pub async fn install_fabric_loader(
    app: AppHandle,
    game_version: String,
    loader_version: String,
) -> Result<InstalledFabric, String> {
    tauri::async_runtime::spawn_blocking(move || {
        install_fabric_loader_blocking(app, game_version, loader_version)
    })
    .await
    .map_err(|error| format!("Worker cĂ i Fabric bá»‹ lá»—i: {error}"))?
}

fn install_fabric_loader_blocking(
    app: AppHandle,
    game_version: String,
    loader_version: String,
) -> Result<InstalledFabric, String> {
    for (label, value) in [("Minecraft", &game_version), ("Fabric", &loader_version)] {
        if value.is_empty()
            || value.len() > 64
            || !value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c))
        {
            return Err(format!("PhiĂªn báº£n {label} khĂ´ng há»£p lá»‡"));
        }
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .user_agent("CobblemonSMPLauncher/0.2.0")
        .build()
        .map_err(|e| e.to_string())?;
    let profile_url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json",
        game_version, loader_version
    );
    emit_progress(
        &app,
        "fabric",
        0,
        0,
        format!("Äang láº¥y Fabric profile {game_version} / {loader_version}..."),
    );
    let profile: Value = client
        .get(&profile_url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("KhĂ´ng táº£i Ä‘Æ°á»£c Fabric profile: {e}"))?
        .json()
        .map_err(|e| format!("Fabric profile JSON khĂ´ng há»£p lá»‡: {e}"))?;
    let main_class = profile
        .get("mainClass")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or("Fabric profile thiáº¿u mainClass")?
        .to_string();
    let root = launcher_dir()?.join("libraries");
    let mut tasks = Vec::new();
    let mut paths = Vec::new();
    if let Some(libraries) = profile.get("libraries").and_then(Value::as_array) {
        for library in libraries {
            let Some(name) = library.get("name").and_then(Value::as_str) else {
                continue;
            };
            let parts: Vec<&str> = name.split(':').collect();
            if parts.len() < 3 {
                continue;
            }
            let group_path = parts[0].replace('.', "/");
            let artifact = parts[1];
            let version = parts[2];
            let relative = format!("{group_path}/{artifact}/{version}/{artifact}-{version}.jar");
            let relative = safe_relative_path(&relative)?;
            let path = root.join(relative);
            let base = library
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("https://maven.fabricmc.net/")
                .trim_end_matches('/');
            let url = format!(
                "{base}/{}/{}/{}/{}-{}.jar",
                group_path, artifact, version, artifact, version
            );
            add_download(
                &mut tasks,
                &url,
                path.clone(),
                library.get("sha1").and_then(Value::as_str),
                library.get("size").and_then(Value::as_u64),
                "fabric",
            );
            paths.push(path.to_string_lossy().into_owned());
        }
    }
    let total = tasks.len();
    let mut downloaded = 0;
    emit_progress(
        &app,
        "fabric",
        0,
        total,
        format!("Äang cĂ i {total} Fabric libraries..."),
    );
    run_download_queue(
        &client,
        &tasks,
        8,
        |done, total| {
            emit_progress(
                &app,
                "fabric",
                done,
                total,
                format!("Fabric libraries: {done}/{total}"),
            );
        },
        &mut downloaded,
    )?;
    Ok(InstalledFabric {
        main_class,
        libraries: paths,
        downloaded,
        total,
    })
}

#[tauri::command]
pub async fn ensure_java_runtime(
    app: AppHandle,
    game_version: String,
) -> Result<JavaRuntime, String> {
    tauri::async_runtime::spawn_blocking(move || ensure_java_runtime_blocking(app, game_version))
        .await
        .map_err(|error| format!("Worker cĂ i Java bá»‹ lá»—i: {error}"))?
}

fn ensure_java_runtime_blocking(
    app: AppHandle,
    game_version: String,
) -> Result<JavaRuntime, String> {
    if game_version.is_empty()
        || game_version.len() > 64
        || !game_version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("Minecraft version ID khĂ´ng há»£p lá»‡".into());
    }
    let launcher = launcher_dir()?;
    let metadata_path = launcher
        .join("versions")
        .join(&game_version)
        .join(format!("{game_version}.json"));
    let version: Value = serde_json::from_slice(
        &fs::read(&metadata_path).map_err(|e| format!("KhĂ´ng Ä‘á»c Ä‘Æ°á»£c metadata Minecraft: {e}"))?,
    )
    .map_err(|e| format!("Metadata Minecraft khĂ´ng há»£p lá»‡: {e}"))?;
    let major = version
        .get("javaVersion")
        .and_then(|v| v.get("majorVersion"))
        .and_then(Value::as_u64)
        .unwrap_or(21);
    if major != 21 {
        return Err(format!(
            "Pipeline hiá»‡n chá»‰ cĂ i Java 21; metadata yĂªu cáº§u Java {major}"
        ));
    }
    let component = version
        .get("javaVersion")
        .and_then(|v| v.get("component"))
        .and_then(Value::as_str)
        .unwrap_or("java-runtime-delta");
    if !component
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err("TĂªn Java runtime component khĂ´ng há»£p lá»‡".into());
    }
    let java_dir = launcher
        .parent()
        .ok_or("KhĂ´ng xĂ¡c Ä‘á»‹nh Ä‘Æ°á»£c thÆ° má»¥c dá»¯ liá»‡u")?
        .join("runtimes")
        .join(component);
    let java_path = java_dir.join("bin").join("java.exe");
    if java_path.is_file() {
        let output = std::process::Command::new(&java_path)
            .arg("-version")
            .output()
            .map_err(|e| format!("KhĂ´ng cháº¡y Ä‘Æ°á»£c Java hiá»‡n cĂ³: {e}"))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if output.status.success() && text.contains("21.")
            || output.status.success() && text.contains("version \"21\"")
        {
            return Ok(JavaRuntime {
                java_path: java_path.to_string_lossy().into_owned(),
                major_version: major,
                downloaded: 0,
                total: 0,
            });
        }
        return Err("Java runtime cĂ³ sáºµn khĂ´ng Ä‘Ăºng phiĂªn báº£n 21; tá»« chá»‘i sá»­ dá»¥ng".into());
    }

    const RUNTIME_MANIFEST: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(90))
        .user_agent("CobblemonSMPLauncher/0.2.0")
        .build()
        .map_err(|e| e.to_string())?;
    emit_progress(
        &app,
        "java",
        0,
        0,
        "Äang táº£i manifest Java 21 tá»« Mojang...".into(),
    );
    let all: Value = client
        .get(RUNTIME_MANIFEST)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("KhĂ´ng táº£i Ä‘Æ°á»£c Java runtime manifest: {e}"))?
        .json()
        .map_err(|e| format!("Java runtime manifest JSON lá»—i: {e}"))?;
    let component_entries = all
        .get("windows-x64")
        .and_then(|v| v.get(component))
        .and_then(Value::as_array)
        .ok_or("Mojang khĂ´ng cung cáº¥p Java runtime cho Windows x64")?;
    let manifest_url = component_entries
        .first()
        .and_then(|v| v.get("manifest"))
        .and_then(|v| v.get("url"))
        .and_then(Value::as_str)
        .ok_or("Java manifest thiáº¿u URL")?;
    let file_manifest: Value = client
        .get(manifest_url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("KhĂ´ng táº£i Ä‘Æ°á»£c danh sĂ¡ch file Java: {e}"))?
        .json()
        .map_err(|e| format!("Danh sĂ¡ch file Java khĂ´ng há»£p lá»‡: {e}"))?;
    let files = file_manifest
        .get("files")
        .and_then(Value::as_object)
        .ok_or("Java file manifest thiáº¿u files")?;
    let mut tasks = Vec::new();
    for (relative, file) in files {
        if file.get("type").and_then(Value::as_str) != Some("file") {
            continue;
        }
        let Some(raw) = file.get("downloads").and_then(|v| v.get("raw")) else {
            continue;
        };
        let url = raw
            .get("url")
            .and_then(Value::as_str)
            .ok_or("Java file thiáº¿u URL")?;
        let path = java_dir.join(safe_relative_path(relative)?);
        add_download(
            &mut tasks,
            url,
            path,
            raw.get("sha1").and_then(Value::as_str),
            raw.get("size").and_then(Value::as_u64),
            "java",
        );
    }
    let total = tasks.len();
    let mut downloaded = 0;
    emit_progress(
        &app,
        "java",
        0,
        total,
        format!("Äang cĂ i Java 21 ({total} file)..."),
    );
    run_download_queue(
        &client,
        &tasks,
        8,
        |done, total| {
            emit_progress(
                &app,
                "java",
                done,
                total,
                format!("Java 21: {done}/{total}"),
            );
        },
        &mut downloaded,
    )?;
    if !java_path.is_file() {
        return Err(format!(
            "Thiáº¿u java.exe sau khi cĂ i Ä‘áº·t: {}",
            java_path.display()
        ));
    }
    let output = std::process::Command::new(&java_path)
        .arg("-version")
        .output()
        .map_err(|e| format!("KhĂ´ng khá»Ÿi cháº¡y Ä‘Æ°á»£c Java vá»«a cĂ i: {e}"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() || !(text.contains("21.") || text.contains("version \"21\"")) {
        return Err(format!(
            "Java runtime táº£i vá» khĂ´ng vÆ°á»£t qua kiá»ƒm tra phiĂªn báº£n: {text}"
        ));
    }
    emit_progress(&app, "java", total, total, "Java 21 Ä‘Ă£ sáºµn sĂ ng".into());
    Ok(JavaRuntime {
        java_path: java_path.to_string_lossy().into_owned(),
        major_version: major,
        downloaded,
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::safe_relative_path;

    #[test]
    fn accepts_nested_maven_paths() {
        assert!(safe_relative_path("org/example/library/1.0/library-1.0.jar").is_ok());
    }

    #[test]
    fn rejects_absolute_and_parent_paths() {
        assert!(safe_relative_path("../../outside.jar").is_err());
        assert!(safe_relative_path("C:\\outside.jar").is_err());
    }
}

