use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{fs, path::PathBuf, time::Duration};
use tauri::{AppHandle, Emitter};

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Deserialize)]
struct VersionManifest {
    versions: Vec<ManifestVersion>,
}

#[derive(Debug, Deserialize)]
struct ManifestVersion {
    id: String,
    url: String,
    sha1: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedVersion {
    pub id: String,
    pub version_type: String,
    pub metadata_path: String,
    pub main_class: String,
    pub assets: String,
    pub asset_index_id: String,
    pub asset_index_url: String,
    pub libraries_count: usize,
    pub downloads: serde_json::Value,
}

fn launcher_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Không tìm thấy thư mục APPDATA".to_string())?;
    Ok(appdata.join(".CobblemonSMPLauncher").join("launcher"))
}

fn valid_version_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn sha1_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}

#[tauri::command]
pub async fn resolve_minecraft_version(
    app: AppHandle,
    game_version: String,
) -> Result<ResolvedVersion, String> {
    tauri::async_runtime::spawn_blocking(move || {
        resolve_minecraft_version_blocking(app, game_version)
    })
    .await
    .map_err(|error| format!("Worker Minecraft metadata bị lỗi: {error}"))?
}

fn resolve_minecraft_version_blocking(
    app: AppHandle,
    game_version: String,
) -> Result<ResolvedVersion, String> {
    if !valid_version_id(&game_version) {
        return Err("Minecraft version ID không hợp lệ".into());
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(45))
        .user_agent("CobblemonSMPLauncher/0.2.0")
        .build()
        .map_err(|e| format!("Không tạo được HTTP client: {e}"))?;
    let _ = app.emit("launcher:progress", serde_json::json!({"phase":"resolve","percent":2,"log":"Đang tải Minecraft version manifest..."}));
    let manifest: VersionManifest = client
        .get(MANIFEST_URL)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Không tải được Minecraft version manifest: {e}"))?
        .json()
        .map_err(|e| format!("Minecraft manifest JSON không hợp lệ: {e}"))?;
    let version = manifest
        .versions
        .into_iter()
        .find(|v| v.id == game_version)
        .ok_or_else(|| {
            format!("Minecraft version {game_version} không tồn tại trong manifest chính thức")
        })?;

    let dir = launcher_dir()?.join("versions").join(&version.id);
    fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục version: {e}"))?;
    let metadata_path = dir.join(format!("{}.json", version.id));
    let cached = fs::read(&metadata_path)
        .ok()
        .filter(|bytes| sha1_hex(bytes) == version.sha1);
    let bytes = match cached {
        Some(bytes) => bytes,
        None => {
            let bytes = client
                .get(&version.url)
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|e| format!("Không tải được metadata Minecraft {}: {e}", version.id))?
                .bytes()
                .map_err(|e| format!("Không đọc được metadata Minecraft: {e}"))?
                .to_vec();
            if sha1_hex(&bytes) != version.sha1 {
                return Err("SHA-1 metadata Minecraft không khớp; đã từ chối lưu file".into());
            }
            let temp = metadata_path.with_extension("json.tmp");
            fs::write(&temp, &bytes).map_err(|e| format!("Không ghi được metadata: {e}"))?;
            fs::rename(&temp, &metadata_path)
                .map_err(|e| format!("Không hoàn tất lưu metadata: {e}"))?;
            bytes
        }
    };
    let json: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Metadata Minecraft không hợp lệ: {e}"))?;
    let asset_index = json.get("assetIndex").ok_or("Metadata thiếu assetIndex")?;
    let result = ResolvedVersion {
        id: version.id,
        version_type: version.kind,
        metadata_path: metadata_path.to_string_lossy().into_owned(),
        main_class: json
            .get("mainClass")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        assets: json
            .get("assets")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        asset_index_id: asset_index
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        asset_index_url: asset_index
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        libraries_count: json
            .get("libraries")
            .and_then(|v| v.as_array())
            .map_or(0, Vec::len),
        downloads: json
            .get("downloads")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    };
    let _ = app.emit("launcher:progress", serde_json::json!({"phase":"resolve","percent":5,"log":format!("Đã xác thực metadata Minecraft {}", result.id)}));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{sha1_hex, valid_version_id};

    #[test]
    fn accepts_normal_minecraft_version_ids() {
        assert!(valid_version_id("1.21.1"));
        assert!(valid_version_id("23w13a_or_b"));
    }

    #[test]
    fn rejects_path_traversal_and_empty_ids() {
        assert!(!valid_version_id(""));
        assert!(!valid_version_id("../outside"));
        assert!(!valid_version_id("1.21/../../x"));
    }

    #[test]
    fn sha1_uses_standard_hex_digest() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }
}
