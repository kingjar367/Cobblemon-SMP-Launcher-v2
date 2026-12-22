use serde_json::{json, Value};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

fn profile_root(profile_id: &str) -> Result<PathBuf, String> {
    let profiles_path = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or("Không xác định được AppData")?
        .join(".CobblemonSMPLauncher")
        .join("profiles.json");
    let data: Value = serde_json::from_slice(&fs::read(profiles_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let profile = data["profiles"]
        .as_array()
        .and_then(|items| items.iter().find(|p| p["id"].as_str() == Some(profile_id)))
        .ok_or("Profile không tồn tại")?;
    let raw = profile["instancePath"]
        .as_str()
        .ok_or("Đường dẫn profile không hợp lệ")?;
    let root = fs::canonicalize(raw).map_err(|e| format!("Không tìm thấy thư mục profile: {e}"))?;
    if !root.is_dir() {
        return Err("Đường dẫn profile không phải thư mục".into());
    }
    Ok(root)
}

fn safe_target(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let rel = Path::new(relative);
    if rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err("Đường dẫn không hợp lệ".into());
    }
    let target = root.join(rel);
    let parent = target.parent().ok_or("Đường dẫn không hợp lệ")?;
    let canonical_parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
    if !canonical_parent.starts_with(root) {
        return Err("Từ chối truy cập ngoài profile".into());
    }
    if target.exists() {
        let canonical = fs::canonicalize(&target).map_err(|e| e.to_string())?;
        if !canonical.starts_with(root) {
            return Err("Từ chối truy cập ngoài profile".into());
        }
    }
    Ok(target)
}

#[tauri::command]
pub fn profile_list_dir_full(profile_id: String, sub_path: String) -> Result<Value, String> {
    let root = profile_root(&profile_id)?;
    let folder = if sub_path.is_empty() {
        root.clone()
    } else {
        safe_target(&root, &sub_path)?
    };
    let canonical = fs::canonicalize(&folder).map_err(|e| e.to_string())?;
    if !canonical.starts_with(&root) || !canonical.is_dir() {
        return Err("Thư mục không hợp lệ".into());
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(canonical).map_err(|e| e.to_string())? {
        let item = item.map_err(|e| e.to_string())?;
        let name = item.file_name().to_string_lossy().to_string();
        let metadata = item.file_type().map_err(|e| e.to_string())?;
        if metadata.is_symlink() {
            continue;
        }
        let relative = item
            .path()
            .strip_prefix(&root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        let size = if metadata.is_file() {
            item.metadata().map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        entries.push(
            json!({"name": name, "path": relative, "isDir": metadata.is_dir(), "size": size}),
        );
    }
    entries.sort_by(|a, b| {
        b["isDir"]
            .as_bool()
            .cmp(&a["isDir"].as_bool())
            .then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap_or("")
                    .to_lowercase()
                    .cmp(&b["name"].as_str().unwrap_or("").to_lowercase())
            })
    });
    Ok(json!({"ok": true, "entries": entries}))
}

#[tauri::command]
pub fn profile_delete_path(profile_id: String, sub_path: String) -> Result<Value, String> {
    if sub_path.is_empty() {
        return Err("Không cho phép xóa thư mục gốc profile".into());
    }
    let root = profile_root(&profile_id)?;
    let target = safe_target(&root, &sub_path)?;
    let metadata = fs::symlink_metadata(&target).map_err(|e| e.to_string())?;
    if metadata.file_type().is_symlink() {
        return Err("Không cho phép xóa liên kết tượng trưng".into());
    }
    if metadata.is_dir() {
        fs::remove_dir_all(target).map_err(|e| e.to_string())?;
    } else {
        fs::remove_file(target).map_err(|e| e.to_string())?;
    }
    Ok(json!({"ok": true}))
}


fn copy_external_entry(source: &Path, destination: &Path) -> Result<u64, String> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|error| format!("Không đọc được {}: {error}", source.display()))?;
    if metadata.file_type().is_symlink() {
        return Err(format!("Không hỗ trợ liên kết tượng trưng: {}", source.display()));
    }
    if destination.exists() {
        return Err(format!("Đã tồn tại {}, không ghi đè dữ liệu", destination.display()));
    }
    if metadata.is_file() {
        return fs::copy(source, destination)
            .map_err(|error| format!("Không thể sao chép {}: {error}", source.display()));
    }
    if !metadata.is_dir() {
        return Err(format!("Loại tệp không được hỗ trợ: {}", source.display()));
    }

    fs::create_dir(destination).map_err(|error| error.to_string())?;
    let mut copied = 0;
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        copied += copy_external_entry(&entry.path(), &destination.join(entry.file_name()))?;
    }
    Ok(copied)
}

#[tauri::command]
pub fn profile_upload_files(
    profile_id: String,
    sub_path: String,
    source_paths: Vec<String>,
) -> Result<Value, String> {
    if source_paths.is_empty() {
        return Ok(json!({"ok": true, "copied": 0, "results": []}));
    }
    let root = profile_root(&profile_id)?;
    let destination_dir = if sub_path.is_empty() {
        root.clone()
    } else {
        safe_target(&root, &sub_path)?
    };
    let destination_dir = fs::canonicalize(destination_dir).map_err(|error| error.to_string())?;
    if !destination_dir.starts_with(&root) || !destination_dir.is_dir() {
        return Err("Thư mục đích không hợp lệ".into());
    }

    let mut results = Vec::with_capacity(source_paths.len());
    let mut copied = 0_u64;
    for raw_source in source_paths {
        let source = PathBuf::from(&raw_source);
        let Some(name) = source.file_name() else {
            results.push(json!({"source": raw_source, "ok": false, "error": "Tên tệp không hợp lệ"}));
            continue;
        };
        let destination = destination_dir.join(name);
        match copy_external_entry(&source, &destination) {
            Ok(count) => {
                copied += count.max(1);
                results.push(json!({"source": raw_source, "name": name.to_string_lossy(), "ok": true}));
            }
            Err(error) => results.push(json!({"source": raw_source, "ok": false, "error": error})),
        }
    }
    Ok(json!({"ok": true, "copied": copied, "results": results}))
}

#[cfg(test)]
mod tests {
    use super::safe_target;
    use std::{fs, path::PathBuf};
    use uuid::Uuid;

    #[test]
    fn rejects_absolute_and_parent_traversal_paths() {
        let root = PathBuf::from(r"C:\profile-root");
        assert!(safe_target(&root, r"C:\outside").is_err());
        assert!(safe_target(&root, "../outside").is_err());
        assert!(safe_target(&root, "mods/../../outside").is_err());
    }

    #[test]
    fn resolves_only_existing_paths_inside_profile_root() {
        let root = std::env::temp_dir().join(format!("cobblemon-profile-test-{}", Uuid::new_v4()));
        fs::create_dir_all(root.join("mods")).unwrap();
        let canonical_root = fs::canonicalize(&root).unwrap();
        let resolved = safe_target(&canonical_root, "mods").unwrap();
        assert_eq!(resolved, canonical_root.join("mods"));
        fs::remove_dir_all(root).unwrap();
    }
}
