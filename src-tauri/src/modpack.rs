use reqwest::blocking::Client;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Emitter};

const REPOSITORY: &str = "kingjar367/Cobblemon-SMP-Launcher-v2";
const ASSET_PREFIX: &str = "CobblemonSMP-Full-";
const MAX_RELEASE_ASSET_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_ARCHIVE_UNPACKED_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const MAX_ENTRY_UNPACKED_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 100_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModpackInstallResult {
    pub version: String,
    pub file_name: String,
    pub installed_files: usize,
    pub mods_count: usize,
    pub downloaded_bytes: u64,
}

fn data_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Không tìm thấy thư mục APPDATA".to_string())?;
    Ok(appdata.join(".CobblemonSMPLauncher"))
}

fn installed_pack_version(instance: &Path) -> Option<String> {
    fs::read_to_string(instance.join(".cobblemon-smp-pack-version"))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn github_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60 * 60))
        .user_agent("Cobblemon-SMP-Launcher")
        .build()
        .map_err(|error| error.to_string())
}

fn progress_percent(phase: &str, done: u64, total: u64) -> u64 {
    let ratio = if total == 0 {
        100
    } else {
        done.saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100)
    };
    let (start, end) = match phase {
        "modpack-check" => (0, 2),
        "modpack-zip-download" => (2, 45),
        "modpack-extract" => (45, 98),
        "modpack-apply" => (98, 99),
        "modpack-done" => (100, 100),
        _ => (0, 100),
    };
    start + (end - start) * ratio / 100
}

fn emit_pack_progress(app: Option<&AppHandle>, phase: &str, done: u64, total: u64, log: String) {
    let Some(app) = app else { return };
    let phase_percent = if total == 0 {
        100
    } else {
        done.saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100)
    };
    let _ = app.emit(
        "launcher:progress",
        serde_json::json!({
            "phase": phase,
            "percent": progress_percent(phase, done, total),
            "phasePercent": phase_percent,
            "doneFiles": done,
            "totalFiles": total,
            "log": log
        }),
    );
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let file =
        File::open(path).map_err(|error| format!("Không mở được {}: {error}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 256 * 1024];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn download_release_zip(
    app: &AppHandle,
    client: &Client,
    url: &str,
    destination: &Path,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<u64, String> {
    let response = client
        .get(url)
        .header("Accept", "application/octet-stream")
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|error| format!("Không tải được ZIP modpack từ GitHub: {error}"))?;
    if response.url().scheme() != "https" {
        return Err("GitHub chuyển hướng ZIP sang kết nối không an toàn".into());
    }
    let parent = destination
        .parent()
        .ok_or("Đường dẫn lưu ZIP không hợp lệ")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temp = destination.with_extension("zip.download");
    let mut file = File::create(&temp).map_err(|error| error.to_string())?;
    let mut response = response;
    let mut downloaded = 0u64;
    let mut buffer = [0u8; 256 * 1024];
    loop {
        let count = response
            .read(&mut buffer)
            .map_err(|error| format!("Tải ZIP bị gián đoạn: {error}"))?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])
            .map_err(|error| error.to_string())?;
        downloaded = downloaded.saturating_add(count as u64);
        emit_pack_progress(
            Some(app),
            "modpack-zip-download",
            downloaded,
            expected_size,
            format!(
                "Đang tải gói Minecraft đầy đủ ({:.1}/{:.1} MB)",
                downloaded as f64 / 1_048_576.0,
                expected_size as f64 / 1_048_576.0
            ),
        );
    }
    file.flush().map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    let actual_size = fs::metadata(&temp)
        .map_err(|error| error.to_string())?
        .len();
    if actual_size != expected_size {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "Kích thước ZIP không khớp GitHub: {actual_size}/{expected_size} bytes"
        ));
    }
    let actual_sha256 = sha256_file(&temp)?;
    if !actual_sha256.eq_ignore_ascii_case(expected_sha256) {
        let _ = fs::remove_file(&temp);
        return Err("SHA-256 ZIP không khớp GitHub; đã từ chối cài đặt".into());
    }
    if destination.exists() {
        fs::remove_file(destination).map_err(|error| error.to_string())?;
    }
    fs::rename(&temp, destination).map_err(|error| error.to_string())?;
    Ok(actual_size)
}

fn safe_archive_path(raw: &str) -> Result<PathBuf, String> {
    let normalized = raw.replace('\\', "/");
    let normalized = normalized.trim_end_matches('/');
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.contains(':')
        || normalized.contains('\0')
    {
        return Err(format!("Đường dẫn trong ZIP không an toàn: {raw}"));
    }
    let mut path = PathBuf::new();
    for part in normalized.split('/') {
        let upper = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (upper.len() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && upper.as_bytes()[3].is_ascii_digit()
                && upper.as_bytes()[3] != b'0');
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with('.')
            || part.ends_with(' ')
            || part
                .chars()
                .any(|ch| matches!(ch, '<' | '>' | '"' | '|' | '?' | '*'))
            || reserved
        {
            return Err(format!(
                "Đường dẫn trong ZIP không hợp lệ trên Windows: {raw}"
            ));
        }
        path.push(part);
    }
    Ok(path)
}

fn is_sensitive_archive_path(path: &Path) -> bool {
    let full = path.to_string_lossy().to_lowercase();
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    full.contains("_ias_accounts_do_not_send_to_anyone")
        || matches!(
            name.as_str(),
            "launcher_accounts.json"
                | "accounts.json"
                | "msa_credentials.json"
                | "credentials.json"
                | "auth.json"
        )
}

fn detect_common_root(names: &[String]) -> Option<String> {
    let mut common: Option<&str> = None;
    let mut has_nested_instance_content = false;
    for name in names {
        let parts: Vec<&str> = name.split('/').filter(|part| !part.is_empty()).collect();
        if parts.len() < 2 {
            return None;
        }
        match common {
            Some(root) if root != parts[0] => return None,
            None => common = Some(parts[0]),
            _ => {}
        }
        let child = parts[1].to_ascii_lowercase();
        if matches!(
            child.as_str(),
            "mods" | "config" | "resourcepacks" | "shaderpacks" | "options.txt" | "servers.dat"
        ) {
            has_nested_instance_content = true;
        }
    }
    if !has_nested_instance_content {
        return None;
    }
    common.map(str::to_string)
}

fn extract_full_instance_zip(
    zip_path: &Path,
    staging: &Path,
    version: &str,
    app: Option<&AppHandle>,
) -> Result<(usize, usize), String> {
    if staging.exists() {
        fs::remove_dir_all(staging).map_err(|error| error.to_string())?;
    }
    fs::create_dir_all(staging).map_err(|error| error.to_string())?;
    let file = File::open(zip_path).map_err(|error| error.to_string())?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("ZIP modpack không hợp lệ: {error}"))?;
    if archive.is_empty() || archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "Số lượng entry trong ZIP không hợp lệ: {}",
            archive.len()
        ));
    }

    let mut names = Vec::new();
    let mut total_unpacked = 0u64;
    let mut seen = HashSet::new();
    let mut mods_count = 0usize;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("Không đọc được entry ZIP #{index}: {error}"))?;
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(format!(
                "ZIP chứa symbolic link không được hỗ trợ: {}",
                entry.name()
            ));
        }
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry.name().to_string();
        let path = safe_archive_path(&raw_name)?;
        if is_sensitive_archive_path(&path) {
            return Err(format!(
                "ZIP chứa tệp có thể lưu thông tin đăng nhập: {raw_name}"
            ));
        }
        let normalized = path.to_string_lossy().replace('\\', "/");
        if !seen.insert(normalized.to_lowercase()) {
            return Err(format!(
                "ZIP có hai tệp trùng đường dẫn trên Windows: {normalized}"
            ));
        }
        if entry.size() > MAX_ENTRY_UNPACKED_BYTES {
            return Err(format!("Tệp trong ZIP vượt giới hạn 8 GiB: {raw_name}"));
        }
        total_unpacked = total_unpacked.saturating_add(entry.size());
        if total_unpacked > MAX_ARCHIVE_UNPACKED_BYTES {
            return Err("Tổng dung lượng giải nén vượt giới hạn 20 GiB".into());
        }
        names.push(raw_name);
    }
    let strip_root = detect_common_root(&names);

    // Preflight all final paths and confirm this is a real modded Minecraft instance.
    let mut final_paths = Vec::with_capacity(names.len());
    for raw_name in &names {
        let normalized = raw_name.replace('\\', "/");
        let relative = if let Some(root) = &strip_root {
            normalized
                .strip_prefix(&format!("{root}/"))
                .ok_or_else(|| format!("ZIP có cấu trúc thư mục gốc không đồng nhất: {raw_name}"))?
        } else {
            normalized.as_str()
        };
        let path = safe_archive_path(relative)?;
        let text = path.to_string_lossy().replace('\\', "/");
        if text
            .to_lowercase()
            .starts_with(".cobblemon-smp-modpack-cache/")
        {
            return Err("ZIP không được chứa cache nội bộ của launcher; hãy đóng gói thư mục instance, không đóng gói cache.".into());
        }
        if text.to_lowercase().starts_with("mods/") && text.to_lowercase().ends_with(".jar") {
            mods_count += 1;
        }
        final_paths.push(path);
    }
    if mods_count == 0 {
        return Err("ZIP không có mods/*.jar ở thư mục gốc. Hãy nén nội dung thư mục Minecraft/instance, không nén nhầm thư mục cha.".into());
    }

    let mut installed = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Không đọc được entry ZIP #{index}: {error}"))?;
        if entry.is_dir() {
            continue;
        }
        let destination = staging.join(&final_paths[installed]);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut output = File::create(&destination)
            .map_err(|error| format!("Không tạo được {}: {error}", destination.display()))?;
        let mut copied = 0u64;
        let mut buffer = [0u8; 256 * 1024];
        loop {
            let count = entry
                .read(&mut buffer)
                .map_err(|error| format!("Lỗi giải nén/CRC {}: {error}", entry.name()))?;
            if count == 0 {
                break;
            }
            output
                .write_all(&buffer[..count])
                .map_err(|error| error.to_string())?;
            copied = copied.saturating_add(count as u64);
        }
        if copied != entry.size() {
            return Err(format!(
                "Kích thước sau giải nén không khớp: {} ({copied}/{})",
                entry.name(),
                entry.size()
            ));
        }
        output.flush().map_err(|error| error.to_string())?;
        installed += 1;
        if installed % 20 == 0 || installed == names.len() {
            emit_pack_progress(
                app,
                "modpack-extract",
                installed as u64,
                names.len() as u64,
                format!(
                    "Đang giải nén toàn bộ instance ({installed}/{})",
                    names.len()
                ),
            );
        }
    }

    // These are launcher bookkeeping, not Minecraft files. All game files and
    // user-facing configuration from the archive are otherwise kept verbatim.
    let _ = fs::remove_file(staging.join(".cobblemon-smp-managed-files.json"));
    let _ = fs::remove_dir_all(staging.join(".cobblemon-smp-modpack-cache"));
    fs::write(staging.join(".cobblemon-smp-pack-version"), version)
        .map_err(|error| format!("Không ghi được marker phiên bản modpack: {error}"))?;
    Ok((installed, mods_count))
}

fn install_staged_instance(staging: &Path, instance: &Path) -> Result<(), String> {
    let backup = instance.with_file_name("cobblemon-smp.previous");
    if backup.exists() {
        fs::remove_dir_all(&backup)
            .map_err(|error| format!("Không thể dọn instance dự phòng cũ: {error}"))?;
    }

    let had_instance = instance.exists();
    if had_instance {
        fs::rename(instance, &backup)
            .map_err(|error| format!("Không thể chuyển instance hiện tại sang dự phòng: {error}"))?;
    }

    if let Err(error) = fs::rename(staging, instance) {
        if had_instance {
            if let Err(restore_error) = fs::rename(&backup, instance) {
                return Err(format!(
                    "Không thể cài instance mới: {error}; đồng thời không thể khôi phục instance cũ: {restore_error}"
                ));
            }
        }
        return Err(format!("Không thể đưa instance mới vào vị trí cài đặt: {error}"));
    }

    if had_instance {
        fs::remove_dir_all(&backup)
            .map_err(|error| format!("Đã cài instance mới nhưng không thể xóa bản dự phòng: {error}"))?;
    }
    Ok(())
}

fn check_and_update_github_modpack_blocking(
    app: AppHandle,
    instance_path: String,
) -> Result<ModpackInstallResult, String> {
    let data = data_dir()?;
    let instances_root = data.join("instances");
    fs::create_dir_all(&instances_root).map_err(|error| error.to_string())?;
    let instances_root = instances_root
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let requested = PathBuf::from(&instance_path);
    if requested.file_name().and_then(|name| name.to_str()) != Some("cobblemon-smp") {
        return Err("Chỉ cho phép cài đặt đúng instance instances/cobblemon-smp".into());
    }
    let parent = requested
        .parent()
        .ok_or("Đường dẫn instance không hợp lệ")?
        .canonicalize()
        .map_err(|error| format!("Không tìm thấy thư mục instances: {error}"))?;
    if parent != instances_root {
        return Err("Instance nằm ngoài thư mục quản lý của launcher".into());
    }
    let instance = instances_root.join("cobblemon-smp");
    if let Ok(metadata) = fs::symlink_metadata(&instance) {
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err("Instance hiện tại không phải thư mục thông thường".into());
        }
    }

    emit_pack_progress(
        Some(&app),
        "modpack-check",
        0,
        1,
        "Đang kiểm tra bản Minecraft đầy đủ mới nhất trên GitHub...".into(),
    );
    let client = github_client()?;
    let release_url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=100");
    let response = client
        .get(&release_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|error| format!("Không kết nối được GitHub Releases: {error}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("Repository chưa có Release ZIP Minecraft đầy đủ. Cần asset CobblemonSMP-Full-x.y.z.zip.".into());
    }
    let releases: Value = response
        .error_for_status()
        .map_err(|error| format!("GitHub Release API lỗi: {error}"))?
        .json()
        .map_err(|error| format!("GitHub Release JSON lỗi: {error}"))?;
    let release = releases
        .as_array()
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("draft").and_then(Value::as_bool) != Some(true)
                    && item.get("prerelease").and_then(Value::as_bool) != Some(true)
                    && item
                        .get("assets")
                        .and_then(Value::as_array)
                        .is_some_and(|assets| {
                            assets.iter().any(|asset| {
                                asset
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .is_some_and(|name| {
                                        name.starts_with(ASSET_PREFIX)
                                            && name.to_ascii_lowercase().ends_with(".zip")
                                    })
                            })
                        })
            })
        })
        .ok_or("GitHub chưa có stable Release chứa ZIP Minecraft đầy đủ Cobblemon SMP")?;
    let version = release
        .get("tag_name")
        .and_then(Value::as_str)
        .filter(|tag| {
            !tag.is_empty()
                && tag.len() <= 80
                && tag
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-+".contains(&byte))
        })
        .ok_or("GitHub Release thiếu tag hợp lệ")?
        .to_string();
    let asset = release
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| {
            assets.iter().find(|asset| {
                asset
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|name| {
                        name.starts_with(ASSET_PREFIX)
                            && name.to_ascii_lowercase().ends_with(".zip")
                    })
            })
        })
        .ok_or("Release thiếu ZIP Minecraft đầy đủ")?;
    let file_name = asset
        .get("name")
        .and_then(Value::as_str)
        .ok_or("Asset thiếu tên")?
        .to_string();
    let asset_id = asset
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("Asset thiếu ID")?;
    let download_url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .ok_or("Asset thiếu URL tải")?;
    let parsed_url = reqwest::Url::parse(download_url).map_err(|error| error.to_string())?;
    if parsed_url.scheme() != "https" || parsed_url.host_str() != Some("github.com") {
        return Err("GitHub Release asset URL không hợp lệ".into());
    }
    let digest = asset.get("digest").and_then(Value::as_str).unwrap_or("");
    let expected_sha256 = digest
        .strip_prefix("sha256:")
        .ok_or("GitHub asset thiếu SHA-256 digest; từ chối cài đặt")?;
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("SHA-256 của GitHub asset không hợp lệ".into());
    }
    let expected_size = asset
        .get("size")
        .and_then(Value::as_u64)
        .filter(|size| *size > 0 && *size <= MAX_RELEASE_ASSET_BYTES)
        .ok_or("ZIP phải có kích thước từ 1 byte đến 2 GiB để tương thích GitHub Releases")?;

    if installed_pack_version(&instance).as_deref() == Some(version.as_str()) {
        emit_pack_progress(
            Some(&app),
            "modpack-done",
            1,
            1,
            format!("Đang dùng bản Minecraft đầy đủ mới nhất {version}; không cần tải lại."),
        );
        return Ok(ModpackInstallResult {
            version,
            file_name,
            installed_files: 0,
            mods_count: 0,
            downloaded_bytes: 0,
        });
    }

    // Keep the current instance intact while downloading, verifying the digest,
    // and extracting the complete replacement into staging. The old instance
    // is removed only by install_staged_instance after the new archive is valid.

    let download_dir = data.join("modpack-downloads");
    fs::create_dir_all(&download_dir).map_err(|error| error.to_string())?;
    let zip_path = download_dir.join(format!("{asset_id}.zip"));
    let downloaded_bytes = download_release_zip(
        &app,
        &client,
        download_url,
        &zip_path,
        expected_size,
        expected_sha256,
    )?;

    let staging = data.join("modpack-staging").join(asset_id.to_string());
    let (installed_files, mods_count) =
        extract_full_instance_zip(&zip_path, &staging, &version, Some(&app))?;
    emit_pack_progress(
        Some(&app),
        "modpack-apply",
        1,
        1,
        "ZIP đã được giải nén và kiểm tra; đang thay thế toàn bộ instance...".into(),
    );
    install_staged_instance(&staging, &instance)?;
    let _ = fs::remove_file(&zip_path);
    emit_pack_progress(
        Some(&app),
        "modpack-done",
        1,
        1,
        format!("Đã cài nguyên gói Minecraft {version}: {installed_files} tệp, {mods_count} mod."),
    );
    Ok(ModpackInstallResult {
        version,
        file_name,
        installed_files,
        mods_count,
        downloaded_bytes,
    })
}

#[tauri::command]
pub async fn check_and_update_github_modpack(
    app: AppHandle,
    instance_path: String,
) -> Result<ModpackInstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        check_and_update_github_modpack_blocking(app, instance_path)
    })
    .await
    .map_err(|error| format!("Worker cài modpack bị lỗi: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::{
        detect_common_root, extract_full_instance_zip, install_staged_instance,
        installed_pack_version, is_sensitive_archive_path, progress_percent, safe_archive_path,
    };
    use std::io::Write;

    #[test]
    fn full_instance_accepts_all_normal_minecraft_paths() {
        for path in [
            "mods/example.jar",
            "config/example.json",
            "config/iris.properties",
            "resourcepacks/custom.zip",
            "shaderpacks/custom.zip",
            "options.txt",
            "servers.dat",
            "saves/world/level.dat",
            "defaultconfigs/example.json",
            "kubejs/server_scripts/main.js",
            "logs/latest.log",
        ] {
            assert!(safe_archive_path(path).is_ok(), "path was filtered: {path}");
        }
    }

    #[test]
    fn rejects_zip_slip_and_windows_special_paths() {
        for path in [
            "../outside.txt",
            "mods/../../outside.jar",
            "/absolute/file",
            "C:/Windows/file",
            "mods/CON.jar",
            "mods/bad?.jar",
        ] {
            assert!(
                safe_archive_path(path).is_err(),
                "unsafe path accepted: {path}"
            );
        }
    }

    #[test]
    fn rejects_account_and_session_files_in_public_archives() {
        for path in [
            "launcher_accounts.json",
            "config/accounts.json",
            "config/msa_credentials.json",
            "_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE",
        ] {
            assert!(
                is_sensitive_archive_path(std::path::Path::new(path)),
                "sensitive path accepted: {path}"
            );
        }
        assert!(!is_sensitive_archive_path(std::path::Path::new(
            "config/sodium-options.json"
        )));
    }

    #[test]
    fn strips_only_a_single_wrapper_directory() {
        let names = vec![
            "minecraft/mods/a.jar".into(),
            "minecraft/config/a.json".into(),
            "minecraft/options.txt".into(),
        ];
        assert_eq!(detect_common_root(&names).as_deref(), Some("minecraft"));
        let root_names = vec![
            "mods/a.jar".into(),
            "config/a.json".into(),
            "options.txt".into(),
        ];
        assert_eq!(detect_common_root(&root_names), None);
        let unrelated = vec!["mods/a.jar".into(), "mods/b.jar".into()];
        assert_eq!(detect_common_root(&unrelated), None);
    }

    #[test]
    fn reads_installed_version_marker() {
        let dir = std::env::temp_dir().join(format!(
            "cobblemon-full-pack-version-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(installed_pack_version(&dir), None);
        std::fs::write(dir.join(".cobblemon-smp-pack-version"), "modpack-v7.0.6\n").unwrap();
        assert_eq!(
            installed_pack_version(&dir).as_deref(),
            Some("modpack-v7.0.6")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn extracts_every_minecraft_file_without_overrides_or_path_allowlists() {
        let root =
            std::env::temp_dir().join(format!("cobblemon-full-zip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let zip_path = root.join("full.zip");
        let staging = root.join("staging");
        std::fs::create_dir_all(&root).unwrap();
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in [
            ("minecraft/mods/example.jar", b"mod bytes".as_slice()),
            (
                "minecraft/config/iris.properties",
                b"iris custom settings".as_slice(),
            ),
            (
                "minecraft/options.txt",
                b"resourcePacks:[\\\"file/custom.zip\\\"]".as_slice(),
            ),
            ("minecraft/servers.dat", b"server list bytes".as_slice()),
            (
                "minecraft/resourcepacks/custom.zip",
                b"resource pack bytes".as_slice(),
            ),
            (
                "minecraft/shaderpacks/custom.zip",
                b"shader pack bytes".as_slice(),
            ),
            ("minecraft/saves/world/level.dat", b"world bytes".as_slice()),
            (
                "minecraft/extra-folder/custom.bin",
                b"unlisted folder bytes".as_slice(),
            ),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();

        let (installed, mods) =
            extract_full_instance_zip(&zip_path, &staging, "modpack-v7.0.6", None).unwrap();
        assert_eq!(installed, 8);
        assert_eq!(mods, 1);
        for (relative, expected) in [
            ("mods/example.jar", b"mod bytes".as_slice()),
            ("config/iris.properties", b"iris custom settings".as_slice()),
            (
                "options.txt",
                b"resourcePacks:[\\\"file/custom.zip\\\"]".as_slice(),
            ),
            ("servers.dat", b"server list bytes".as_slice()),
            (
                "resourcepacks/custom.zip",
                b"resource pack bytes".as_slice(),
            ),
            ("shaderpacks/custom.zip", b"shader pack bytes".as_slice()),
            ("saves/world/level.dat", b"world bytes".as_slice()),
            (
                "extra-folder/custom.bin",
                b"unlisted folder bytes".as_slice(),
            ),
        ] {
            assert_eq!(
                std::fs::read(staging.join(relative)).unwrap(),
                expected,
                "lost {relative}"
            );
        }
        assert_eq!(
            installed_pack_version(&staging).as_deref(),
            Some("modpack-v7.0.6")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn replacing_an_instance_removes_all_old_files() {
        let root =
            std::env::temp_dir().join(format!("cobblemon-instance-replace-{}", std::process::id()));
        let instance = root.join("instances/cobblemon-smp");
        let staging = root.join("staging/new-instance");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&instance).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(instance.join("old-player-file.txt"), b"must be deleted").unwrap();
        std::fs::write(staging.join("new-modpack-file.txt"), b"new archive payload").unwrap();

        install_staged_instance(&staging, &instance).unwrap();

        assert!(!instance.join("old-player-file.txt").exists());
        assert_eq!(
            std::fs::read(instance.join("new-modpack-file.txt")).unwrap(),
            b"new archive payload"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn full_zip_progress_is_monotonic() {
        let points = [
            ("modpack-check", 0, 1),
            ("modpack-zip-download", 0, 100),
            ("modpack-zip-download", 100, 100),
            ("modpack-extract", 0, 100),
            ("modpack-extract", 100, 100),
            ("modpack-apply", 1, 1),
            ("modpack-done", 1, 1),
        ];
        let values: Vec<u64> = points
            .iter()
            .map(|(phase, done, total)| progress_percent(phase, *done, *total))
            .collect();
        assert!(values.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(values.last(), Some(&100));
    }
}
