use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const SERVER_HOST: &str = "play.mineclubvn.com";
// The public Minecraft SRV record currently points to this host on port 23043.
const SERVER_PORT: u16 = 23043;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[tauri::command]
pub async fn get_server_status() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(get_server_status_blocking)
        .await
        .map_err(|error| format!("Worker kiểm tra máy chủ bị lỗi: {error}"))?
}

fn write_varint(mut value: i32, output: &mut Vec<u8>) {
    loop {
        if value & !0x7f == 0 {
            output.push(value as u8);
            return;
        }
        output.push(((value & 0x7f) | 0x80) as u8);
        value = ((value as u32) >> 7) as i32;
    }
}

fn read_varint<R: Read>(reader: &mut R) -> Result<i32, String> {
    let mut result = 0u32;
    for index in 0..5 {
        let mut byte = [0u8; 1];
        reader
            .read_exact(&mut byte)
            .map_err(|error| format!("Không đọc được Minecraft status packet: {error}"))?;
        result |= ((byte[0] & 0x7f) as u32) << (7 * index);
        if byte[0] & 0x80 == 0 {
            return Ok(result as i32);
        }
    }
    Err("Minecraft status packet có VarInt không hợp lệ".into())
}

fn write_string(value: &str, output: &mut Vec<u8>) -> Result<(), String> {
    let length = i32::try_from(value.len()).map_err(|_| "Hostname quá dài")?;
    write_varint(length, output);
    output.extend_from_slice(value.as_bytes());
    Ok(())
}

fn write_packet(payload: &[u8], stream: &mut TcpStream) -> Result<(), String> {
    let mut framed = Vec::with_capacity(payload.len() + 5);
    write_varint(
        i32::try_from(payload.len()).map_err(|_| "Minecraft packet quá dài")?,
        &mut framed,
    );
    framed.extend_from_slice(payload);
    stream
        .write_all(&framed)
        .map_err(|error| format!("Không gửi được Minecraft status packet: {error}"))
}

fn read_status<R: Read>(stream: &mut R) -> Result<Value, String> {
    let packet_length = read_varint(stream)?;
    if packet_length <= 0 || packet_length > 1024 * 1024 {
        return Err(format!(
            "Minecraft status packet có kích thước bất thường: {packet_length}"
        ));
    }
    let mut packet = vec![0u8; packet_length as usize];
    stream
        .read_exact(&mut packet)
        .map_err(|error| format!("Không nhận đủ Minecraft status packet: {error}"))?;

    let mut cursor = std::io::Cursor::new(packet);
    let packet_id = read_varint(&mut cursor)?;
    if packet_id != 0 {
        return Err(format!(
            "Minecraft trả status packet ID không hợp lệ: {packet_id}"
        ));
    }
    let json_length = read_varint(&mut cursor)?;
    if json_length < 0 || json_length > 1024 * 1024 {
        return Err("Minecraft status JSON có kích thước không hợp lệ".into());
    }
    let mut json = vec![0u8; json_length as usize];
    cursor
        .read_exact(&mut json)
        .map_err(|error| format!("Minecraft status JSON không đầy đủ: {error}"))?;
    serde_json::from_slice(&json)
        .map_err(|error| format!("Minecraft trả status JSON không hợp lệ: {error}"))
}

fn get_server_status_blocking() -> Result<Value, String> {
    let started = Instant::now();
    let addresses = (SERVER_HOST, SERVER_PORT)
        .to_socket_addrs()
        .map_err(|error| format!("Không phân giải được {SERVER_HOST}: {error}"))?;
    let mut last_error = None;
    let mut stream = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(connection) => {
                stream = Some(connection);
                break;
            }
            Err(error) => last_error = Some(error),
        }
    }
    let mut stream = stream.ok_or_else(|| {
        format!(
            "Không kết nối được máy chủ Minecraft {SERVER_HOST}:{SERVER_PORT}: {}",
            last_error
                .map(|error| error.to_string())
                .unwrap_or_else(|| "DNS không trả về địa chỉ IP".into())
        )
    })?;
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(IO_TIMEOUT))
        .map_err(|error| error.to_string())?;

    // Minecraft Java status handshake (protocol 767 = Java 1.21.1).
    let mut handshake = Vec::new();
    write_varint(0, &mut handshake);
    write_varint(767, &mut handshake);
    write_string(SERVER_HOST, &mut handshake)?;
    handshake.extend_from_slice(&SERVER_PORT.to_be_bytes());
    write_varint(1, &mut handshake);
    write_packet(&handshake, &mut stream)?;

    // Status request packet: packet ID 0, empty body.
    write_packet(&[0], &mut stream)?;
    let status = read_status(&mut stream)?;
    let online = status
        .get("players")
        .and_then(|players| players.get("online"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let max = status
        .get("players")
        .and_then(|players| players.get("max"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    Ok(serde_json::json!({
        "server": {"ip": SERVER_HOST, "name": "Cobblemon SMP"},
        "ping": started.elapsed().as_millis().min(u64::MAX as u128) as u64,
        "players": online,
        "maxPlayers": max,
        "version": status.get("version").and_then(|value| value.get("name")),
        "motd": status.get("description"),
        "icon": status.get("favicon")
    }))
}

#[cfg(test)]
mod tests {
    use super::{read_status, read_varint, write_varint};
    use std::io::Cursor;

    #[test]
    fn varint_round_trips_minecraft_status_values() {
        for value in [0, 1, 127, 128, 767, 25565, 23043] {
            let mut encoded = Vec::new();
            write_varint(value, &mut encoded);
            assert_eq!(read_varint(&mut Cursor::new(encoded)).unwrap(), value);
        }
    }

    #[test]
    fn parses_a_minecraft_status_response() {
        let json = br#"{"players":{"online":2,"max":50},"version":{"name":"1.21.1"}}"#;
        let mut payload = Vec::new();
        write_varint(0, &mut payload);
        write_varint(json.len() as i32, &mut payload);
        payload.extend_from_slice(json);
        let mut packet = Vec::new();
        write_varint(payload.len() as i32, &mut packet);
        packet.extend_from_slice(&payload);

        let status = read_status(&mut Cursor::new(packet)).unwrap();
        assert_eq!(
            status.pointer("/players/online").and_then(|v| v.as_u64()),
            Some(2)
        );
        assert_eq!(
            status.pointer("/players/max").and_then(|v| v.as_u64()),
            Some(50)
        );
        assert_eq!(
            status.pointer("/version/name").and_then(|v| v.as_str()),
            Some("1.21.1")
        );
    }

    #[test]
    #[ignore = "requires network access and the live Cobblemon SMP server"]
    fn live_server_status_uses_the_minecraft_java_protocol() {
        let status = super::get_server_status_blocking().expect("Minecraft status ping");
        assert_eq!(
            status.pointer("/server/ip").and_then(|v| v.as_str()),
            Some("play.mineclubvn.com")
        );
        assert!(status.get("ping").and_then(|v| v.as_u64()).is_some());
        assert!(
            status
                .get("maxPlayers")
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                > 0
        );
    }
}
