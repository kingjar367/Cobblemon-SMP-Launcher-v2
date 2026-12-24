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
    let selected_ip = "play.mineclubvn.com";
    let status_result = client
        .get(format!("https://api.mcsrvstat.us/3/{selected_ip}"))
        .send()
        .and_then(|response| response.error_for_status())
        .and_then(|response| response.json::<Value>());
    let status = match status_result {
        Ok(value) if value.get("online").and_then(Value::as_bool) == Some(true) => value,
        _ => {
            return Ok(serde_json::json!({
                "server": {"ip":selected_ip, "name":"Cobblemon SMP"},
                "error":"Máy chủ hiện chưa phản hồi tại play.mineclubvn.com."
            }));
        }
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
