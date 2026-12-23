use chrono::Utc;
use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::Command};
use uuid::Uuid;

fn data_dir() -> Result<PathBuf, String> {
    let roaming = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Không xác định được thư mục AppData của Windows".to_string())?;
    Ok(roaming.join(".CobblemonSMPLauncher"))
}

fn json_file(name: &str, default: Value) -> Result<(PathBuf, Value), String> {
    let path = data_dir()?.join(name);
    fs::create_dir_all(path.parent().unwrap()).map_err(|error| error.to_string())?;
    if !path.exists() {
        fs::write(
            &path,
            serde_json::to_vec_pretty(&default).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    }
    let bytes = fs::read(&path).map_err(|error| error.to_string())?;
    let value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("JSON không hợp lệ tại {}: {error}", path.display()))?;
    Ok((path, value))
}

fn write_json(path: &PathBuf, value: &Value) -> Result<(), String> {
    let temp = path.with_extension("json.tmp");
    fs::write(
        &temp,
        serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    if path.exists() {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    fs::rename(temp, path).map_err(|error| error.to_string())
}

fn valid_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok()
}

fn default_settings() -> Value {
    json!({
        "autoCheckUpdate": true,
        "hideLauncherOnLaunch": true,
        "showLogWindow": true,
        // Match the legacy Electron default. The verified GitHub modpack
        // installer replaces the old ZIP sync path; never opt users into it.
        "dataSyncEnabled": true,
        "discordRPC": true,
        "starTrail": true,
        "boostMode": true,
        "bigCoreMode": true,
        "fontId": "system",
        "colorAccent": "#4ade80",
        "colorHover": "#86efac",
        "colorActive": "#22c55e",
        "background": "dark",
        "customBgPath": "",
        "theme": "default",
        "borderRadius": 12,
        "borderColor": "rgba(255,255,255,0.08)",
        "agreedTos": false,
        "agreedPrivacy": false,
        "language": "vi",
        "gamingMode": false,
        "initialSetupCompleted": false,
        "closeBehavior": "ask",
        "gameOptionsDefaultsV1": false
    })
}

fn setting_allowed(key: &str) -> bool {
    matches!(
        key,
        "autoCheckUpdate"
            | "hideLauncherOnLaunch"
            | "showLogWindow"
            | "dataSyncEnabled"
            | "discordRPC"
            | "starTrail"
            | "boostMode"
            | "bigCoreMode"
            | "fontId"
            | "colorAccent"
            | "colorHover"
            | "colorActive"
            | "background"
            | "customBgPath"
            | "theme"
            | "borderRadius"
            | "borderColor"
            | "agreedTos"
            | "agreedPrivacy"
            | "language"
            | "gamingMode"
            | "initialSetupCompleted"
            | "closeBehavior"
            | "gameOptionsDefaultsV1"
    )
}

#[tauri::command]
pub fn get_accounts() -> Result<Value, String> {
    Ok(json_file("accounts.json", json!({"accounts": [], "selectedId": null}))?.1)
}

#[tauri::command]
pub fn add_account(account: Value) -> Result<Value, String> {
    let username = account["username"].as_str().unwrap_or("");
    let uuid = account["uuid"].as_str().unwrap_or("");
    if account["type"] != "offline" {
        return Ok(json!({"error": "Loại tài khoản không hợp lệ"}));
    }
    if !(3..=16).contains(&username.len())
        || !username
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Ok(json!({"error": "Username chỉ được chứa chữ, số và _ (3-16 ký tự)"}));
    }
    if !valid_id(uuid) {
        return Ok(json!({"error": "UUID không hợp lệ"}));
    }
    let account_id = account["id"].as_str().unwrap_or(uuid);
    if !valid_id(account_id) {
        return Ok(json!({"error": "ID tài khoản không hợp lệ"}));
    }
    let (path, mut data) = json_file("accounts.json", json!({"accounts": [], "selectedId": null}))?;
    let accounts = data["accounts"]
        .as_array_mut()
        .ok_or("Danh sách tài khoản không hợp lệ")?;
    if accounts
        .iter()
        .any(|item| item["username"] == username && item["type"] == "offline")
    {
        return Ok(json!({"error": "Tài khoản đã tồn tại"}));
    }
    let safe = json!({
        "id": account_id,
        "uuid": uuid,
        "type": "offline",
        "username": username,
        "createdAt": Utc::now().to_rfc3339()
    });
    accounts.push(safe.clone());
    if data["selectedId"].is_null() {
        data["selectedId"] = safe["id"].clone();
    }
    write_json(&path, &data)?;
    Ok(json!({"ok": true, "data": data}))
}

#[tauri::command]
pub fn remove_account(id: String) -> Result<Value, String> {
    if !valid_id(&id) {
        return Ok(json!({"error": "ID không hợp lệ"}));
    }
    let (path, mut data) = json_file("accounts.json", json!({"accounts": [], "selectedId": null}))?;
    let selected_removed = data["selectedId"].as_str() == Some(&id);
    let next_selected = {
        let accounts = data["accounts"]
            .as_array_mut()
            .ok_or("Danh sách tài khoản không hợp lệ")?;
        accounts.retain(|item| item["id"].as_str() != Some(&id));
        accounts.first().map(|item| item["id"].clone())
    };
    if selected_removed {
        data["selectedId"] = next_selected.unwrap_or(Value::Null);
    }
    write_json(&path, &data)?;
    Ok(json!({"ok": true, "data": data}))
}

#[tauri::command]
pub fn select_account(id: String) -> Result<Value, String> {
    if !valid_id(&id) {
        return Ok(json!({"error": "ID không hợp lệ"}));
    }
    let (path, mut data) = json_file("accounts.json", json!({"accounts": [], "selectedId": null}))?;
    let exists = data["accounts"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["id"].as_str() == Some(&id)));
    if !exists {
        return Ok(json!({"error": "Tài khoản không tồn tại"}));
    }
    data["selectedId"] = json!(id);
    write_json(&path, &data)?;
    Ok(json!({"ok": true, "data": data}))
}

#[tauri::command]
pub fn get_settings() -> Result<Value, String> {
    let (_, stored) = json_file("settings.json", default_settings())?;
    let mut merged = default_settings();
    if let (Some(target), Some(source)) = (merged.as_object_mut(), stored.as_object()) {
        for (key, value) in source {
            if setting_allowed(key) {
                target.insert(key.clone(), value.clone());
            }
        }
    }
    Ok(merged)
}

#[tauri::command]
pub fn save_settings(patch: Value) -> Result<Value, String> {
    let (path, _) = json_file("settings.json", default_settings())?;
    let mut current = get_settings()?;
    let target = current.as_object_mut().ok_or("Cấu hình không hợp lệ")?;
    let updates = patch.as_object().ok_or("Dữ liệu không hợp lệ")?;
    for (key, value) in updates {
        if setting_allowed(key) {
            target.insert(key.clone(), value.clone());
        }
    }
    write_json(&path, &current)?;
    Ok(json!({"ok": true, "data": current}))
}

#[tauri::command]
pub fn is_initial_setup_required() -> Result<bool, String> {
    Ok(!get_settings()?["initialSetupCompleted"]
        .as_bool()
        .unwrap_or(false))
}

#[tauri::command]
pub fn get_profiles() -> Result<Value, String> {
    let (path, mut data) = json_file(
        "profiles.json",
        json!({"profiles": [], "selectedProfileId": null}),
    )?;
    if !data["profiles"].is_array() {
        return Err("Danh sách profile không hợp lệ".to_string());
    }
    let existing = data["profiles"]
        .as_array()
        .and_then(|profiles| profiles.iter().find(|item| item["name"] == "Cobblemon SMP"))
        .cloned();
    let mut profile = if let Some(profile) = existing {
        profile
    } else {
        let instance = data_dir()?.join("instances").join("cobblemon-smp");
        fs::create_dir_all(&instance).map_err(|error| error.to_string())?;
        json!({
            "id": Uuid::new_v4().to_string(),
            "name": "Cobblemon SMP",
            "loader": "fabric",
            "gameVersion": "1.21.1",
            "loaderVersion": "0.20.1",
            "jvmArgs": "",
            "instancePath": instance.to_string_lossy(),
            "isCustomPath": false,
            "createdAt": Utc::now().to_rfc3339(),
            "lastPlayed": null,
            "sizeBytes": 0,
            "importSource": null,
            "importIconUrl": null,
            "importBgUrl": null
        })
    };
    profile["loader"] = json!("fabric");
    profile["gameVersion"] = json!("1.21.1");
    profile["loaderVersion"] = json!("0.20.1");
    let profile_id = profile["id"].clone();
    data["profiles"] = json!([profile]);
    if data["selectedProfileId"] != profile_id {
        data["selectedProfileId"] = profile_id;
    }
    write_json(&path, &data)?;
    Ok(data)
}

#[tauri::command]
pub fn select_profile(id: String) -> Result<Value, String> {
    let mut data = get_profiles()?;
    let exists = data["profiles"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["id"].as_str() == Some(&id)));
    if !exists {
        return Ok(json!({"error": "Profile không tồn tại"}));
    }
    data["selectedProfileId"] = json!(id);
    write_json(&profiles_file()?, &data)?;
    Ok(json!({"ok": true, "data": data}))
}

fn profiles_file() -> Result<PathBuf, String> {
    Ok(data_dir()?.join("profiles.json"))
}

#[tauri::command]
pub fn update_profile_ram(id: String, ram_gb: f64) -> Result<Value, String> {
    if !valid_id(&id) || !(1.0..=64.0).contains(&ram_gb) {
        return Ok(json!({"error": "RAM hoặc ID không hợp lệ"}));
    }
    let mut data = get_profiles()?;
    let Some(profile) = data["profiles"].as_array_mut().and_then(|items| {
        items
            .iter_mut()
            .find(|item| item["id"].as_str() == Some(&id))
    }) else {
        return Ok(json!({"error": "Profile không tồn tại"}));
    };
    profile["ramGb"] = json!(ram_gb);
    write_json(&profiles_file()?, &data)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
pub fn update_profile_settings(id: String, patch: Value) -> Result<Value, String> {
    if !valid_id(&id) {
        return Ok(json!({"error": "ID không hợp lệ"}));
    }
    let mut data = get_profiles()?;
    let Some(profile) = data["profiles"].as_array_mut().and_then(|items| {
        items
            .iter_mut()
            .find(|item| item["id"].as_str() == Some(&id))
    }) else {
        return Ok(json!({"error": "Profile không tồn tại"}));
    };
    let Some(updates) = patch.as_object() else {
        return Ok(json!({"error": "Dữ liệu không hợp lệ"}));
    };
    for (key, value) in updates {
        match key.as_str() {
            "name"
                if value
                    .as_str()
                    .is_some_and(|name| !name.trim().is_empty() && name.len() <= 64) =>
            {
                profile["name"] = value.clone()
            }
            "ramGb"
                if value
                    .as_f64()
                    .is_some_and(|ram| (1.0..=64.0).contains(&ram)) =>
            {
                profile["ramGb"] = value.clone()
            }
            "windowWidth"
                if value
                    .as_u64()
                    .is_some_and(|width| (640..=7680).contains(&width)) =>
            {
                profile["windowWidth"] = value.clone()
            }
            "windowHeight"
                if value
                    .as_u64()
                    .is_some_and(|height| (480..=4320).contains(&height)) =>
            {
                profile["windowHeight"] = value.clone()
            }
            "jvmArgs" if value.as_str().is_some_and(|args| args.len() <= 4096) => {
                profile["jvmArgs"] = value.clone()
            }
            "javaRuntime" if value.as_str().is_some_and(|path| path.len() <= 1024) => {
                profile["javaRuntime"] = value.clone()
            }
            _ => {}
        }
    }
    let updated = profile.clone();
    write_json(&profiles_file()?, &data)?;
    Ok(json!({"ok": true, "data": updated}))
}

#[tauri::command]
pub fn open_profile_folder(id: String) -> Result<Value, String> {
    if !valid_id(&id) {
        return Ok(json!({"error": "ID không hợp lệ"}));
    }
    let data = get_profiles()?;
    let Some(profile) = data["profiles"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["id"].as_str() == Some(&id)))
    else {
        return Ok(json!({"error": "Profile không tồn tại"}));
    };
    let folder = profile["instancePath"]
        .as_str()
        .ok_or("Đường dẫn profile không hợp lệ")?;
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    #[cfg(target_os = "windows")]
    Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(json!({"ok": true}))
}
