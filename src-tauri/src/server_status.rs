use serde_json::Value;
use std::time::{Duration, Instant};

#[tauri::command]
pub async fn get_server_status() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(get_server_status_blocking)
        .await
        .map_err(|error| format!("Worker kiểm tra máy chủ bị lỗi: {error}"))?
}

fn get_server_status_blocking() -> Result<Value, String> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .user_agent("Cobblemon-SMP-Launcher")
        .build()
        .map_err(|error| error.to_string())?;
    let started = Instant::now();
    let mut selected_ip = "mineclubvn.com";
    let mut status = None;
    for address in ["mineclubvn.com", "r9-2.ivnbyte.com:23043"] {
        let response = client
            .get(format!("https://api.mcsrvstat.us/3/{address}"))
            .send()
            .and_then(|response| response.error_for_status());
        if let Ok(response) = response {
            if let Ok(value) = response.json::<Value>() {
                if value.get("online").and_then(Value::as_bool) == Some(true) {
                    selected_ip = address;
                    status = Some(value);
                    break;
                }
            }
        }
    }
    let Some(status) = status else {
        return Ok(serde_json::json!({
            "server": {"ip":"r9-2.ivnbyte.com:23043", "name":"Cobblemon SMP"},
            "error":"Máy chủ hiện chưa phản hồi trên cả hai địa chỉ; launcher đã chọn IP dự phòng."
        }));
    };

    let online = status
        .pointer("/players/online")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let max = status
        .pointer("/players/max")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let ping = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    Ok(serde_json::json!({
        "server": {"ip":selected_ip, "name":"Cobblemon SMP"},
        "ping": ping,
        "players": online,
        "maxPlayers": max
    }))
}
