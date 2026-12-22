use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, path::PathBuf};
use uuid::Uuid;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchArguments {
    pub java_path: String,
    pub working_dir: String,
    pub args: Vec<String>,
    pub main_class: String,
    pub classpath_entries: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    game_version: String,
    username: String,
    uuid: String,
    ram_mb: u32,
    server_address: String,
    instance_path: String,
    java_path: String,
    fabric_main_class: String,
    fabric_libraries: Vec<String>,
}

fn data_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Không tìm thấy thư mục APPDATA".to_string())?;
    Ok(appdata.join(".CobblemonSMPLauncher"))
}

fn valid_version(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn os_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn library_applies(library: &Value) -> bool {
    let Some(rules) = library.get("rules").and_then(Value::as_array) else {
        return true;
    };
    let mut allowed = false;
    for rule in rules {
        let matches_os = rule
            .get("os")
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            .map_or(true, |name| name == os_name());
        if matches_os {
            allowed = rule.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

fn rules_allow(rules: &[Value]) -> bool {
    let mut allowed = false;
    for rule in rules {
        let os_match = rule
            .get("os")
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            .map_or(true, |name| name == os_name());
        let features_match =
            rule.get("features")
                .and_then(Value::as_object)
                .map_or(true, |features| {
                    features.iter().all(|(key, value)| {
                        let actual = match key.as_str() {
                            "is_demo_user"
                            | "has_custom_resolution"
                            | "is_quick_play_singleplayer"
                            | "is_quick_play_multiplayer"
                            | "is_quick_play_realms" => Some(false),
                            _ => None,
                        };
                        actual.is_some_and(|actual| value.as_bool() == Some(actual))
                    })
                });
        if os_match && features_match {
            allowed = rule.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

fn substitute(value: &str, vars: &serde_json::Map<String, Value>) -> String {
    let mut result = value.to_string();
    for (key, value) in vars {
        if let Some(replacement) = value.as_str() {
            result = result.replace(&format!("${{{key}}}"), replacement);
        }
    }
    result
}

fn flatten_arguments(value: Option<&Value>, vars: &serde_json::Map<String, Value>) -> Vec<String> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for item in items {
        if let Some(text) = item.as_str() {
            result.push(substitute(text, vars));
            continue;
        }
        let Some(object) = item.as_object() else {
            continue;
        };
        if object
            .get("rules")
            .and_then(Value::as_array)
            .is_some_and(|rules| !rules_allow(rules))
        {
            continue;
        }
        if let Some(value) = object.get("value") {
            match value {
                Value::String(text) => result.push(substitute(text, vars)),
                Value::Array(values) => result.extend(
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|text| substitute(text, vars)),
                ),
                _ => {}
            }
        }
    }
    result
}

fn maven_path(name: &str) -> Option<String> {
    let mut parts = name.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    if parts.next().is_some()
        || [group, artifact, version]
            .iter()
            .any(|v| v.is_empty() || v.contains(['/', '\\']))
    {
        return None;
    }
    Some(format!(
        "{}/{}/{}/{}-{}.jar",
        group.replace('.', "/"),
        artifact,
        version,
        artifact,
        version
    ))
}

fn java_compatible_path(path: &std::path::Path) -> String {
    let value = path.to_string_lossy();
    #[cfg(windows)]
    {
        if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        if let Some(normal) = value.strip_prefix(r"\\?\") {
            return normal.to_string();
        }
    }
    value.into_owned()
}

#[tauri::command]
pub fn build_minecraft_launch_arguments(request: LaunchRequest) -> Result<LaunchArguments, String> {
    let LaunchRequest {
        game_version,
        username,
        uuid,
        ram_mb,
        server_address,
        instance_path,
        java_path,
        fabric_main_class,
        fabric_libraries,
    } = request;
    if !valid_version(&game_version) {
        return Err("Minecraft version ID không hợp lệ".into());
    }
    if !(3..=16).contains(&username.len())
        || !username
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || Uuid::parse_str(&uuid).is_err()
    {
        return Err("Tài khoản offline không hợp lệ".into());
    }
    if !(1024..=65536).contains(&ram_mb) {
        return Err("RAM phải nằm trong khoảng 1024–65536 MB".into());
    }
    let java = PathBuf::from(&java_path);
    if !java.is_file()
        || java.file_name().and_then(|v| v.to_str()).map_or(true, |v| {
            !matches!(v.to_ascii_lowercase().as_str(), "java.exe" | "javaw.exe")
        })
    {
        return Err("Đường dẫn Java không hợp lệ".into());
    }
    let root = data_dir()?;
    let instance = PathBuf::from(&instance_path);
    let instances_root = root.join("instances");
    let canonical_instance = instance
        .canonicalize()
        .map_err(|e| format!("Instance không tồn tại: {e}"))?;
    let canonical_root = instances_root
        .canonicalize()
        .map_err(|e| format!("Không tìm thấy thư mục instances: {e}"))?;
    if !canonical_instance.starts_with(&canonical_root) {
        return Err("Instance phải nằm trong thư mục quản lý của Cobblemon SMP Launcher".into());
    }
    let launcher = root.join("launcher");
    let version_dir = launcher.join("versions").join(&game_version);
    let metadata_path = version_dir.join(format!("{game_version}.json"));
    let metadata: Value = serde_json::from_slice(
        &fs::read(&metadata_path).map_err(|e| format!("Không đọc được metadata Minecraft: {e}"))?,
    )
    .map_err(|e| format!("Metadata Minecraft không hợp lệ: {e}"))?;
    let client_jar = version_dir.join(format!("{game_version}.jar"));
    let natives_dir = version_dir.join("natives");
    let assets_dir = launcher.join("assets");
    if !client_jar.is_file() || !natives_dir.is_dir() {
        return Err("Minecraft libraries/assets chưa được cài đặt đầy đủ".into());
    }
    let asset_index = metadata
        .get("assetIndex")
        .and_then(|v| v.get("id"))
        .and_then(Value::as_str)
        .ok_or("Metadata thiếu asset index ID")?;

    let libraries_root = launcher.join("libraries");
    let mut classpath = Vec::<String>::new();
    if let Some(libraries) = metadata.get("libraries").and_then(Value::as_array) {
        for library in libraries.iter().filter(|library| library_applies(library)) {
            let artifact_path = library
                .get("downloads")
                .and_then(|v| v.get("artifact"))
                .and_then(|v| v.get("path"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    library
                        .get("name")
                        .and_then(Value::as_str)
                        .and_then(maven_path)
                });
            if let Some(relative) = artifact_path {
                if relative.contains("natives-") {
                    continue;
                }
                let path = libraries_root.join(relative);
                if path.is_file() {
                    classpath.push(path.to_string_lossy().into_owned());
                }
            }
        }
    }
    let canonical_libraries_root = libraries_root
        .canonicalize()
        .map_err(|e| format!("Thư mục libraries chưa sẵn sàng: {e}"))?;
    for library in fabric_libraries {
        let path = PathBuf::from(&library);
        if let Ok(canonical) = path.canonicalize() {
            if canonical.starts_with(&canonical_libraries_root)
                && canonical.is_file()
                && !classpath
                    .iter()
                    .any(|entry| entry.eq_ignore_ascii_case(&library))
            {
                // Rust canonicalize() returns Windows extended-length paths (\\?\C:\...).
                // The Java classpath parser treats those as an invalid UNC path, so the
                // Fabric loader JAR is silently invisible and KnotClient cannot be loaded.
                classpath.push(java_compatible_path(&canonical));
            }
        }
    }
    if !classpath
        .iter()
        .any(|entry| entry.eq_ignore_ascii_case(&client_jar.to_string_lossy()))
    {
        classpath.push(client_jar.to_string_lossy().into_owned());
    }
    let classpath_value = classpath.join(";");
    let main_class = if fabric_main_class.trim().is_empty() {
        metadata
            .get("mainClass")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    } else {
        fabric_main_class
    };
    if main_class.is_empty() || main_class.contains(['\r', '\n', '\0']) {
        return Err("Minecraft mainClass không hợp lệ".into());
    }

    let mut vars = serde_json::Map::new();
    macro_rules! set_var {
        ($key:expr, $value:expr) => {
            vars.insert($key.into(), Value::String(($value).to_string()));
        };
    }
    set_var!("auth_player_name", username);
    set_var!("version_name", game_version);
    set_var!("game_directory", java_compatible_path(&canonical_instance));
    set_var!("assets_root", assets_dir.to_string_lossy().into_owned());
    set_var!("assets_index_name", asset_index);
    set_var!("auth_uuid", uuid);
    set_var!("auth_access_token", "0");
    set_var!("clientid", "0");
    set_var!("auth_xuid", "0");
    set_var!("user_type", "legacy");
    set_var!(
        "version_type",
        metadata
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("release")
    );
    set_var!("natives_directory", java_compatible_path(&natives_dir));
    set_var!("classpath", classpath_value);
    set_var!("classpath_separator", ";");
    set_var!("library_directory", java_compatible_path(&libraries_root));
    set_var!("launcher_name", "Cobblemon SMP");
    set_var!("launcher_version", "1.0.0");
    set_var!("resolution_width", "1280");
    set_var!("resolution_height", "720");
    set_var!("user_properties", "{}");

    let mut args = vec![
        format!("-Xmx{ram_mb}m"),
        "-Xms512m".into(),
        format!("-Djava.library.path={}", natives_dir.display()),
        "-Dfile.encoding=UTF-8".into(),
        "-Dstdout.encoding=UTF-8".into(),
        "-Dstderr.encoding=UTF-8".into(),
        "--add-opens=java.base/java.lang=ALL-UNNAMED".into(),
    ];
    let jvm_args = flatten_arguments(metadata.get("arguments").and_then(|v| v.get("jvm")), &vars);
    if jvm_args.is_empty() {
        args.extend(["-cp".into(), classpath_value]);
    } else {
        args.extend(jvm_args);
    }
    args.push(main_class.clone());
    args.extend(flatten_arguments(
        metadata.get("arguments").and_then(|v| v.get("game")),
        &vars,
    ));

    if !server_address.trim().is_empty() {
        let (host, port) = match server_address.rsplit_once(':') {
            Some((host, port)) if port.bytes().all(|c| c.is_ascii_digit()) => {
                let port: u16 = port.parse().map_err(|_| "Cổng server không hợp lệ")?;
                (host, port)
            }
            _ => (server_address.as_str(), 25565),
        };
        if host.is_empty() || host.chars().any(char::is_whitespace) {
            return Err("Địa chỉ server không hợp lệ".into());
        }
        if host.chars().any(char::is_control) {
            return Err("Địa chỉ server chứa ký tự điều khiển không hợp lệ".into());
        }
        args.extend([
            "--server".into(),
            host.into(),
            "--port".into(),
            port.to_string(),
        ]);
    }

    Ok(LaunchArguments {
        java_path: java.to_string_lossy().into_owned(),
        working_dir: canonical_instance.to_string_lossy().into_owned(),
        args,
        main_class,
        classpath_entries: classpath.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::{java_compatible_path, rules_allow, substitute};
    use serde_json::{json, Map, Value};

    #[test]
    fn substitutes_launch_variables_without_shell_expansion() {
        let mut vars = Map::new();
        vars.insert("auth_player_name".into(), Value::String("KingJar".into()));
        assert_eq!(
            substitute("--username ${auth_player_name}", &vars),
            "--username KingJar"
        );
    }

    #[test]
    fn applies_platform_rules() {
        assert!(rules_allow(&[
            json!({"action":"allow","os":{"name":"windows"}})
        ]));
        assert!(!rules_allow(&[
            json!({"action":"allow","os":{"name":"macos"}})
        ]));
    }

    #[cfg(windows)]
    #[test]
    fn strips_windows_extended_prefix_for_java_classpath() {
        assert_eq!(
            java_compatible_path(std::path::Path::new(
                r"\\?\C:\Users\Player\libraries\fabric-loader.jar"
            )),
            r"C:\Users\Player\libraries\fabric-loader.jar"
        );
        assert_eq!(
            java_compatible_path(std::path::Path::new(
                r"\\?\UNC\server\share\fabric-loader.jar"
            )),
            r"\\server\share\fabric-loader.jar"
        );
    }
}
