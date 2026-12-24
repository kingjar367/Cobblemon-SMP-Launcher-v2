use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use reqwest::blocking::Client;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashSet, VecDeque},
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModpackVerification {
    pub installed: bool,
    pub version: Option<String>,
    pub verified_files: usize,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModpackInstallResult {
    pub version: String,
    pub file_name: String,
    pub installed_files: usize,
    pub mods_count: usize,
    pub downloaded_bytes: u64,
}

#[derive(Clone)]
struct ModDownload {
    url: String,
    path: PathBuf,
}

#[derive(Clone)]
struct CfFile {
    index: usize,
    project_id: u64,
    file_id: u64,
    file_name: String,
}

struct IncrementalUpdateRequest<'a> {
    old_version: &'a str,
    version: &'a str,
    latest_url: &'a str,
    latest_size: u64,
    cache_dir: &'a Path,
}

// GitHub release assets support HTTP byte ranges. This lets updates inspect a
// ZIP central directory and fetch only changed entries instead of downloading
// the entire 192 MB archive on every release.
struct HttpRangeReader {
    client: Client,
    url: String,
    length: u64,
    position: u64,
    cached_start: u64,
    cached: Vec<u8>,
    downloaded: u64,
}

impl HttpRangeReader {
    const BLOCK_SIZE: u64 = 256 * 1024;

    fn new(client: &Client, url: &str, length: u64) -> Self {
        Self {
            client: client.clone(),
            url: url.to_string(),
            length,
            position: 0,
            cached_start: u64::MAX,
            cached: Vec::new(),
            downloaded: 0,
        }
    }

    fn load_block(&mut self, start: u64) -> std::io::Result<()> {
        let end = start.saturating_add(Self::BLOCK_SIZE).min(self.length) - 1;
        let response = self
            .client
            .get(&self.url)
            .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
            .send()
            .and_then(|response| response.error_for_status())
            .map_err(std::io::Error::other)?;
        if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(std::io::Error::other(
                "GitHub không hỗ trợ tải từng phần ZIP (HTTP Range)",
            ));
        }
        let expected_range = format!("bytes {start}-{end}/{}", self.length);
        if response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            != Some(expected_range.as_str())
        {
            return Err(std::io::Error::other(
                "GitHub trả về Content-Range không khớp; từ chối đọc ZIP",
            ));
        }
        let bytes = response.bytes().map_err(std::io::Error::other)?;
        if bytes.len() as u64 != end - start + 1 {
            return Err(std::io::Error::other(
                "Dữ liệu ZIP tải từng phần bị thiếu hoặc không đầy đủ",
            ));
        }
        self.cached_start = start;
        self.cached = bytes.to_vec();
        self.downloaded = self.downloaded.saturating_add(bytes.len() as u64);
        Ok(())
    }
}

impl Read for HttpRangeReader {
    fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
        if output.is_empty() || self.position >= self.length {
            return Ok(0);
        }
        let mut written = 0usize;
        while written < output.len() && self.position < self.length {
            let block_start = self.position / Self::BLOCK_SIZE * Self::BLOCK_SIZE;
            if self.cached_start != block_start {
                self.load_block(block_start)?;
            }
            let offset = (self.position - self.cached_start) as usize;
            let count = (self.cached.len() - offset)
                .min(output.len() - written)
                .min((self.length - self.position) as usize);
            output[written..written + count].copy_from_slice(&self.cached[offset..offset + count]);
            self.position += count as u64;
            written += count;
        }
        Ok(written)
    }
}

impl Seek for HttpRangeReader {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        let next = match position {
            SeekFrom::Start(value) => value as i128,
            SeekFrom::Current(value) => self.position as i128 + value as i128,
            SeekFrom::End(value) => self.length as i128 + value as i128,
        };
        if next < 0 || next > u64::MAX as i128 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "ZIP seek nằm ngoài phạm vi hợp lệ",
            ));
        }
        self.position = next as u64;
        Ok(self.position)
    }
}

fn data_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "KhĂ´ng tĂ¬m tháº¥y thÆ° má»¥c APPDATA".to_string())?;
    Ok(appdata.join(".CobblemonSMPLauncher"))
}

// Iris persists per-user shader settings and must never be overwritten or removed by pack sync.
fn is_user_owned_config(relative: &str) -> bool {
    relative
        .replace('\\', "/")
        .eq_ignore_ascii_case("config/iris.properties")
}

fn safe_pack_path(input: &str) -> Result<PathBuf, String> {
    let normalized = input.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    if normalized.eq_ignore_ascii_case("options.txt")
        || normalized.eq_ignore_ascii_case("servers.dat")
    {
        return Ok(PathBuf::from(normalized));
    }
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.contains('\0')
        || parts
            .iter()
            .any(|part| part.is_empty() || *part == "." || *part == "..")
        || !matches!(
            parts.first().copied(),
            Some(
                "mods"
                    | "config"
                    | "kubejs"
                    | "resourcepacks"
                    | "shaderpacks"
                    | "defaultconfigs"
                    | "global_packs"
            )
        )
        || normalized.eq_ignore_ascii_case("options.txt")
        || normalized.eq_ignore_ascii_case("servers.dat")
        || normalized.contains("_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE")
    {
        return Err(format!("ÄÆ°á»ng dáº«n modpack khĂ´ng an toĂ n: {input}"));
    }
    Ok(parts.iter().collect())
}

#[derive(Clone, Debug)]
enum NbtValue {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(u8, Vec<NbtValue>),
    Compound(Vec<(String, NbtValue)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}
fn nbt_take<'a>(bytes: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8], String> {
    let end = (*pos).checked_add(len).ok_or("NBT length overflow")?;
    let value = bytes.get(*pos..end).ok_or("NBT data truncated")?;
    *pos = end;
    Ok(value)
}
fn nbt_u8(b: &[u8], p: &mut usize) -> Result<u8, String> {
    Ok(nbt_take(b, p, 1)?[0])
}
fn nbt_i16(b: &[u8], p: &mut usize) -> Result<i16, String> {
    Ok(i16::from_be_bytes(nbt_take(b, p, 2)?.try_into().unwrap()))
}
fn nbt_i32(b: &[u8], p: &mut usize) -> Result<i32, String> {
    Ok(i32::from_be_bytes(nbt_take(b, p, 4)?.try_into().unwrap()))
}
fn nbt_i64(b: &[u8], p: &mut usize) -> Result<i64, String> {
    Ok(i64::from_be_bytes(nbt_take(b, p, 8)?.try_into().unwrap()))
}
fn nbt_string(b: &[u8], p: &mut usize) -> Result<String, String> {
    let len = nbt_i16(b, p)? as u16 as usize;
    String::from_utf8(nbt_take(b, p, len)?.to_vec())
        .map_err(|e| format!("NBT string UTF-8 invalid: {e}"))
}
fn nbt_len(b: &[u8], p: &mut usize) -> Result<usize, String> {
    let len = nbt_i32(b, p)?;
    if !(0..=1_000_000).contains(&len) {
        return Err("NBT collection length outside safe limits".into());
    }
    Ok(len as usize)
}
fn nbt_read_payload(kind: u8, b: &[u8], p: &mut usize, depth: usize) -> Result<NbtValue, String> {
    if depth > 64 {
        return Err("NBT nesting too deep".into());
    }
    Ok(match kind {
        1 => NbtValue::Byte(nbt_u8(b, p)? as i8),
        2 => NbtValue::Short(nbt_i16(b, p)?),
        3 => NbtValue::Int(nbt_i32(b, p)?),
        4 => NbtValue::Long(nbt_i64(b, p)?),
        5 => NbtValue::Float(f32::from_bits(u32::from_be_bytes(
            nbt_take(b, p, 4)?.try_into().unwrap(),
        ))),
        6 => NbtValue::Double(f64::from_bits(u64::from_be_bytes(
            nbt_take(b, p, 8)?.try_into().unwrap(),
        ))),
        7 => {
            let n = nbt_len(b, p)?;
            NbtValue::ByteArray(nbt_take(b, p, n)?.iter().map(|v| *v as i8).collect())
        }
        8 => NbtValue::String(nbt_string(b, p)?),
        9 => {
            let child = nbt_u8(b, p)?;
            let n = nbt_len(b, p)?;
            if child == 0 && n > 0 {
                return Err("Invalid NBT end-tag list".into());
            }
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                v.push(nbt_read_payload(child, b, p, depth + 1)?)
            }
            NbtValue::List(child, v)
        }
        10 => {
            let mut v = Vec::new();
            loop {
                let child = nbt_u8(b, p)?;
                if child == 0 {
                    break;
                }
                let name = nbt_string(b, p)?;
                v.push((name, nbt_read_payload(child, b, p, depth + 1)?))
            }
            NbtValue::Compound(v)
        }
        11 => {
            let n = nbt_len(b, p)?;
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                v.push(nbt_i32(b, p)?)
            }
            NbtValue::IntArray(v)
        }
        12 => {
            let n = nbt_len(b, p)?;
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                v.push(nbt_i64(b, p)?)
            }
            NbtValue::LongArray(v)
        }
        _ => return Err(format!("Unsupported NBT tag type: {kind}")),
    })
}
fn nbt_put_string(out: &mut Vec<u8>, v: &str) -> Result<(), String> {
    let n = u16::try_from(v.len()).map_err(|_| "NBT string too long")?;
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(v.as_bytes());
    Ok(())
}
fn nbt_put_len(out: &mut Vec<u8>, n: usize) -> Result<(), String> {
    out.extend_from_slice(
        &i32::try_from(n)
            .map_err(|_| "NBT collection too large")?
            .to_be_bytes(),
    );
    Ok(())
}
fn nbt_kind(v: &NbtValue) -> u8 {
    match v {
        NbtValue::Byte(_) => 1,
        NbtValue::Short(_) => 2,
        NbtValue::Int(_) => 3,
        NbtValue::Long(_) => 4,
        NbtValue::Float(_) => 5,
        NbtValue::Double(_) => 6,
        NbtValue::ByteArray(_) => 7,
        NbtValue::String(_) => 8,
        NbtValue::List(_, _) => 9,
        NbtValue::Compound(_) => 10,
        NbtValue::IntArray(_) => 11,
        NbtValue::LongArray(_) => 12,
    }
}
fn nbt_write_payload(
    kind: u8,
    v: &NbtValue,
    out: &mut Vec<u8>,
    depth: usize,
) -> Result<(), String> {
    if depth > 64 {
        return Err("NBT nesting too deep".into());
    }
    match (kind, v) {
        (1, NbtValue::Byte(x)) => out.push(*x as u8),
        (2, NbtValue::Short(x)) => out.extend_from_slice(&x.to_be_bytes()),
        (3, NbtValue::Int(x)) => out.extend_from_slice(&x.to_be_bytes()),
        (4, NbtValue::Long(x)) => out.extend_from_slice(&x.to_be_bytes()),
        (5, NbtValue::Float(x)) => out.extend_from_slice(&x.to_bits().to_be_bytes()),
        (6, NbtValue::Double(x)) => out.extend_from_slice(&x.to_bits().to_be_bytes()),
        (7, NbtValue::ByteArray(x)) => {
            nbt_put_len(out, x.len())?;
            out.extend(x.iter().map(|b| *b as u8))
        }
        (8, NbtValue::String(x)) => nbt_put_string(out, x)?,
        (9, NbtValue::List(child, x)) => {
            out.push(*child);
            nbt_put_len(out, x.len())?;
            for item in x {
                nbt_write_payload(*child, item, out, depth + 1)?
            }
        }
        (10, NbtValue::Compound(x)) => {
            for (name, item) in x {
                let id = nbt_kind(item);
                out.push(id);
                nbt_put_string(out, name)?;
                nbt_write_payload(id, item, out, depth + 1)?
            }
            out.push(0)
        }
        (11, NbtValue::IntArray(x)) => {
            nbt_put_len(out, x.len())?;
            for n in x {
                out.extend_from_slice(&n.to_be_bytes())
            }
        }
        (12, NbtValue::LongArray(x)) => {
            nbt_put_len(out, x.len())?;
            for n in x {
                out.extend_from_slice(&n.to_be_bytes())
            }
        }
        _ => return Err("NBT tag/value mismatch".into()),
    }
    Ok(())
}
fn nbt_parse_root(raw: &[u8]) -> Result<(String, NbtValue), String> {
    let mut p = 0;
    if nbt_u8(raw, &mut p)? != 10 {
        return Err("servers.dat root is not an NBT compound".into());
    }
    let name = nbt_string(raw, &mut p)?;
    let root = nbt_read_payload(10, raw, &mut p, 0)?;
    if p != raw.len() {
        return Err("Unexpected trailing bytes in NBT".into());
    }
    Ok((name, root))
}
fn nbt_serialize_root(name: &str, root: &NbtValue) -> Result<Vec<u8>, String> {
    let mut out = vec![10];
    nbt_put_string(&mut out, name)?;
    nbt_write_payload(10, root, &mut out, 0)?;
    Ok(out)
}
fn nbt_read_servers(path: &Path) -> Result<(String, NbtValue), String> {
    let bytes = fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let raw = if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut d = GzDecoder::new(bytes.as_slice());
        let mut out = Vec::new();
        d.read_to_end(&mut out)
            .map_err(|e| format!("Invalid gzip servers.dat: {e}"))?;
        out
    } else {
        bytes
    };
    nbt_parse_root(&raw)
}
fn nbt_server_ip(v: &NbtValue) -> Option<&str> {
    if let NbtValue::Compound(fields) = v {
        fields.iter().find_map(|(k, v)| {
            if k == "ip" {
                if let NbtValue::String(s) = v {
                    Some(s.as_str())
                } else {
                    None
                }
            } else {
                None
            }
        })
    } else {
        None
    }
}
fn nbt_server_entry(name: &str, ip: &str) -> NbtValue {
    NbtValue::Compound(vec![
        ("name".into(), NbtValue::String(name.into())),
        ("ip".into(), NbtValue::String(ip.into())),
        ("acceptTextures".into(), NbtValue::Byte(1)),
    ])
}
fn nbt_merge_server_lists(target: &mut NbtValue, source: Option<NbtValue>) -> Result<(), String> {
    let fields = match target {
        NbtValue::Compound(v) => v,
        _ => return Err("Invalid servers.dat root".into()),
    };
    let mut incoming = Vec::new();
    if let Some(NbtValue::Compound(src)) = source {
        if let Some((_, NbtValue::List(10, items))) = src.iter().find(|(k, _)| k == "servers") {
            incoming.extend(items.clone())
        }
    }
    let idx = match fields.iter().position(|(k, _)| k == "servers") {
        Some(i) => i,
        None => {
            fields.push(("servers".into(), NbtValue::List(10, Vec::new())));
            fields.len() - 1
        }
    };
    let items = match &mut fields[idx].1 {
        NbtValue::List(10, v) => v,
        _ => return Err("servers.dat has an invalid servers list".into()),
    };
    // Remove the retired public hostname and the temporary fallback from both
    // the existing profile and the incoming pack list. The new official entry
    // is then added exactly once, while unrelated user servers are preserved.
    items.retain(|entry| {
        !matches!(
            nbt_server_ip(entry),
            Some("mineclubvn.com" | "r9-2.ivnbyte.com:23043" | "play.mineclubvn.com")
        )
    });
    incoming.retain(|entry| {
        !matches!(
            nbt_server_ip(entry),
            Some("mineclubvn.com" | "r9-2.ivnbyte.com:23043" | "play.mineclubvn.com")
        )
    });
    incoming.push(nbt_server_entry("Cobblemon SMP", "play.mineclubvn.com"));
    for entry in incoming {
        let Some(ip) = nbt_server_ip(&entry) else {
            continue;
        };
        if !items
            .iter()
            .any(|old| nbt_server_ip(old).is_some_and(|v| v.eq_ignore_ascii_case(ip)))
        {
            items.push(entry)
        }
    }
    Ok(())
}
fn merge_cobblemon_servers_dat(pack_file: Option<&Path>, destination: &Path) -> Result<(), String> {
    let (name, mut target) = if destination.is_file() {
        nbt_read_servers(destination)?
    } else {
        ("".into(), NbtValue::Compound(Vec::new()))
    };
    let source = if let Some(path) = pack_file.filter(|p| p.is_file()) {
        Some(nbt_read_servers(path)?.1)
    } else {
        None
    };
    nbt_merge_server_lists(&mut target, source)?;
    let raw = nbt_serialize_root(&name, &target)?;
    let temp = destination.with_extension("dat.cobblemon-tmp");
    let file = File::create(&temp).map_err(|e| e.to_string())?;
    let mut encoder = GzEncoder::new(file, Compression::default());
    encoder.write_all(&raw).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())?;
    if destination.exists() {
        fs::remove_file(destination).map_err(|e| e.to_string())?
    }
    fs::rename(&temp, destination).map_err(|e| e.to_string())
}

fn resource_pack_ids(resourcepacks_dir: &Path) -> Result<Vec<String>, String> {
    let mut ids = vec!["vanilla".to_string()];
    if !resourcepacks_dir.exists() {
        return Ok(ids);
    }
    for entry in fs::read_dir(resourcepacks_dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_zip = metadata.is_file()
            && Path::new(&name)
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
        let is_pack_folder = metadata.is_dir() && path.join("pack.mcmeta").is_file();
        if (is_zip || is_pack_folder) && !name.is_empty() {
            ids.push(format!("file/{name}"));
        }
    }
    ids[1..].sort_by_key(|value| value.to_lowercase());
    ids.dedup();
    Ok(ids)
}

fn set_all_resource_packs_enabled(options: &str, pack_ids: &[String]) -> Result<String, String> {
    let mut lines = Vec::new();
    let mut found_resource_packs = false;
    let mut found_incompatible = false;
    let resource_json = serde_json::to_string(pack_ids).map_err(|e| e.to_string())?;
    for line in options.lines() {
        if line.starts_with("resourcePacks:") {
            if !found_resource_packs {
                lines.push(format!("resourcePacks:{resource_json}"));
                found_resource_packs = true;
            }
        } else if line.starts_with("incompatibleResourcePacks:") {
            if !found_incompatible {
                lines.push("incompatibleResourcePacks:[]".to_string());
                found_incompatible = true;
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if !found_resource_packs {
        lines.push(format!("resourcePacks:{resource_json}"));
    }
    if !found_incompatible {
        lines.push("incompatibleResourcePacks:[]".to_string());
    }
    Ok(format!("{}\n", lines.join("\n")))
}

fn ensure_all_resource_packs_enabled(instance: &Path) -> Result<usize, String> {
    let packs = resource_pack_ids(&instance.join("resourcepacks"))?;
    let options_path = instance.join("options.txt");
    let current = fs::read_to_string(&options_path).unwrap_or_default();
    let updated = set_all_resource_packs_enabled(&current, &packs)?;
    if updated != current {
        let temp = instance.join("options.txt.cobblemon.tmp");
        fs::write(&temp, updated)
            .map_err(|e| format!("Không thể ghi cấu hình resource pack: {e}"))?;
        if options_path.exists() {
            fs::remove_file(&options_path)
                .map_err(|e| format!("Không thể cập nhật options.txt: {e}"))?;
        }
        fs::rename(&temp, &options_path)
            .map_err(|e| format!("Không thể áp dụng options.txt: {e}"))?;
    }
    Ok(packs.len().saturating_sub(1))
}

fn remove_legacy_vinamc_artifacts(profile: &Path) -> Result<Vec<String>, String> {
    let legacy_files = [
        "mods/vinamc-coin-gui-1.0.0.jar",
        "mods/vinamc-coin-ui-1.0.0.jar",
        "mods/cobbleauction-1.0.0.jar",
    ];
    let mut removed = Vec::new();
    for relative in legacy_files {
        let path = profile.join(relative);
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("Không thể kiểm tra tệp cũ {relative}: {error}")),
        };
        if !metadata.file_type().is_file() {
            return Err(format!(
                "Từ chối xóa {relative}: đây không phải tệp thông thường."
            ));
        }
        fs::remove_file(&path)
            .map_err(|error| format!("Không thể xóa thành phần VinaMC {relative}: {error}"))?;
        removed.push(relative.to_string());
    }

    // The key texture pack is still required for the five crate-key items.
    // Keep it installed and migrate its display filename instead of deleting it.
    let options_path = profile.join("options.txt");
    if options_path.is_file() {
        let original = fs::read_to_string(&options_path)
            .map_err(|error| format!("Không thể đọc options.txt: {error}"))?;
        let updated = original.replace(
            "file/VinaMC-Premium-Keys-1.21.1.zip",
            "file/Cobblemon-SMP-Premium-Keys-1.21.1.zip",
        );
        if updated != original {
            fs::write(&options_path, updated)
                .map_err(|error| format!("Không thể cập nhật tên resource pack: {error}"))?;
        }
    }

    let favorites_path = profile.join("config/roughlyenoughitems/favorites.json5");
    if favorites_path.is_file() {
        let original = fs::read_to_string(&favorites_path)
            .map_err(|error| format!("Không thể đọc REI favorites: {error}"))?;
        let mut lines = original
            .lines()
            .filter(|line| !line.to_ascii_lowercase().contains("vinamc:"))
            .map(str::to_string)
            .collect::<Vec<_>>();
        for index in 0..lines.len() {
            if lines[index].trim() == "]" {
                if let Some(previous) = lines[..index]
                    .iter_mut()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                {
                    if let Some(comma) = previous.rfind(',') {
                        if previous[comma + 1..].trim().is_empty() {
                            previous.remove(comma);
                        }
                    }
                }
            }
        }
        let updated = lines.join("\n");
        if updated != original.trim_end_matches(['\r', '\n']) {
            fs::write(&favorites_path, format!("{updated}\n"))
                .map_err(|error| format!("Không thể xóa mục VinaMC khỏi REI favorites: {error}"))?;
        }
    }

    Ok(removed)
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let file =
        File::open(path).map_err(|e| format!("KhĂ´ng Ä‘á»c Ä‘Æ°á»£c {}: {e}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn pack_progress_percent(phase: &str, done: usize, total: usize) -> u64 {
    let phase_percent = if total == 0 {
        100
    } else {
        done.saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100)
    };
    let (start, end) = match phase {
        "modpack-check" => (0u64, 1u64),
        "modpack-verify" => (1, 99),
        "modpack-delta-index" => (1, 5),
        "modpack-zip-download" => (10, 20),
        "modpack-resolve" => (20, 25),
        "modpack-download" => (25, 80),
        "modpack-delta-download" => (80, 85),
        "modpack-extract" => (80, 85),
        "modpack-apply" => (85, 95),
        "modpack-final-verify" => (95, 99),
        "modpack-done" => (100, 100),
        _ => (0, 100),
    };
    if phase == "modpack-done" {
        100
    } else {
        start + ((end - start) * phase_percent as u64 / 100)
    }
}

fn emit_pack_progress(app: &AppHandle, phase: &str, done: usize, total: usize, log: String) {
    let percent = pack_progress_percent(phase, done, total);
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
            "phase": phase, "percent": percent, "phasePercent": phase_percent,
            "doneFiles": done, "totalFiles": total, "log": log
        }),
    );
}

fn github_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(180))
        .user_agent("Cobblemon-SMP-Launcher")
        .build()
        .map_err(|e| e.to_string())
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
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("KhĂ´ng táº£i Ä‘Æ°á»£c ZIP modpack tá»« GitHub: {e}"))?;
    let parent = destination
        .parent()
        .ok_or("ÄÆ°á»ng dáº«n cache modpack khĂ´ng há»£p lá»‡")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = destination.with_extension("zip.download");
    let mut file = File::create(&temp).map_err(|e| e.to_string())?;
    let mut response = response;
    let mut downloaded = 0u64;
    let mut buffer = [0u8; 256 * 1024];
    loop {
        let count = response
            .read(&mut buffer)
            .map_err(|e| format!("Táº£i ZIP modpack bá»‹ giĂ¡n Ä‘oáº¡n: {e}"))?;
        if count == 0 {
            break;
        }
        file.write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
        downloaded = downloaded.saturating_add(count as u64);
        emit_pack_progress(
            app,
            "modpack-zip-download",
            downloaded.min(expected_size) as usize,
            expected_size.min(usize::MAX as u64) as usize,
            format!(
                "Äang táº£i ZIP modpack ({:.1}/{:.1} MB)",
                downloaded as f64 / 1_048_576.0,
                expected_size as f64 / 1_048_576.0
            ),
        );
    }
    file.flush().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    let size = fs::metadata(&temp).map_err(|e| e.to_string())?.len();
    if size != expected_size {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "KĂch thÆ°á»›c ZIP khĂ´ng khá»›p GitHub Release: {size}/{expected_size} bytes"
        ));
    }
    let hash = sha256_file(&temp)?;
    if !hash.eq_ignore_ascii_case(expected_sha256) {
        let _ = fs::remove_file(&temp);
        return Err(
            "SHA-256 ZIP khĂ´ng khá»›p GitHub Release; Ä‘Ă£ tá»« chá»‘i cĂ i Ä‘áº·t".into(),
        );
    }
    if destination.exists() {
        fs::remove_file(destination).map_err(|e| e.to_string())?;
    }
    fs::rename(&temp, destination).map_err(|e| e.to_string())?;
    Ok(size)
}

fn safe_mod_file_name(input: &str, file_id: u64) -> Result<String, String> {
    let name = if input.trim().is_empty() {
        format!("mod-{file_id}.jar")
    } else {
        input.to_string()
    };
    let path = Path::new(&name);
    let mut components = path.components();
    if !matches!(components.next(), Some(std::path::Component::Normal(_)))
        || components.next().is_some()
        || name.contains(['/', '\\', '\0'])
        || name == "."
        || name == ".."
    {
        return Err(format!("TĂªn tá»‡p mod khĂ´ng an toĂ n: {name}"));
    }
    Ok(name)
}

fn resolve_cf_file(client: &Client, file: &CfFile) -> Result<String, String> {
    let url = format!(
        "https://api.curse.tools/v1/cf/mods/{}/files/{}/download-url",
        file.project_id, file.file_id
    );
    let proxy_result = client
        .get(url)
        .timeout(Duration::from_secs(12))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|response| response.json::<Value>());
    if let Ok(response) = proxy_result {
        if let Some(download) = response.get("data").and_then(Value::as_str) {
            if let Ok(parsed) = reqwest::Url::parse(download) {
                if parsed.scheme() == "https" {
                    return Ok(download.to_string());
                }
            }
        }
    }

    // The third-party curse.tools resolver is occasionally unavailable. Use
    // CurseForge's public website download endpoint as a fallback; it responds
    // with a 307 redirect to the official ForgeCDN URL and needs no API key.
    let direct_url = format!(
        "https://www.curseforge.com/api/v1/mods/{}/files/{}/download",
        file.project_id, file.file_id
    );
    let direct_client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("KhĂ´ng khá»Ÿi táº¡o CurseForge fallback: {e}"))?;
    let response = direct_client
        .get(&direct_url)
        .header(reqwest::header::USER_AGENT, "CobblemonSMP-Launcher/0.2")
        .send()
        .map_err(|e| {
            format!(
                "CurseForge resolver vĂ  fallback Ä‘á»u tháº¥t báº¡i cho {} / {}: {e}",
                file.project_id, file.file_id
            )
        })?;
    if !response.status().is_redirection() {
        return Err(format!(
            "CurseForge fallback tráº£ HTTP {} cho file {}",
            response.status(),
            file.file_id
        ));
    }
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .ok_or("CurseForge fallback khĂ´ng tráº£ URL chuyá»ƒn hÆ°á»›ng")?;
    let parsed = response
        .url()
        .join(location)
        .map_err(|e| format!("CurseForge tráº£ redirect URL khĂ´ng há»£p lá»‡: {e}"))?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "https"
        || !(host == "forgecdn.net" || host.ends_with(".forgecdn.net"))
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("CurseForge fallback tráº£ CDN URL khĂ´ng an toĂ n".into());
    }
    Ok(parsed.to_string())
}

fn download_mod(client: &Client, task: &ModDownload) -> Result<u64, String> {
    let response = client
        .get(&task.url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| {
            format!(
                "Táº£i mod tháº¥t báº¡i {}: {e}",
                task.path.file_name().unwrap_or_default().to_string_lossy()
            )
        })?;
    if response.url().scheme() != "https" {
        return Err("CurseForge CDN chuyá»ƒn hÆ°á»›ng sang URL khĂ´ng an toĂ n".into());
    }
    let expected_size = response.content_length();
    if expected_size.is_some_and(|size| size == 0 || size > 512 * 1024 * 1024) {
        return Err(
            "KĂch thÆ°á»›c dependency CurseForge khĂ´ng há»£p lá»‡ hoáº·c vÆ°á»£t 512 MB".into(),
        );
    }
    let parent = task
        .path
        .parent()
        .ok_or("ÄÆ°á»ng dáº«n mod khĂ´ng há»£p lá»‡")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temp = task.path.with_extension("jar.download");
    let mut file = File::create(&temp).map_err(|e| e.to_string())?;
    let mut response = response;
    std::io::copy(&mut response, &mut file).map_err(|e| format!("Ghi mod bá»‹ lá»—i: {e}"))?;
    file.flush().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    let size = fs::metadata(&temp).map_err(|e| e.to_string())?.len();
    if size == 0 {
        let _ = fs::remove_file(&temp);
        return Err("Mod táº£i vá» rá»—ng".into());
    }
    if expected_size.is_some_and(|expected| expected != size) {
        let _ = fs::remove_file(&temp);
        return Err(format!(
            "KĂch thÆ°á»›c dependency khĂ´ng khá»›p: {size}/{} bytes",
            expected_size.unwrap_or_default()
        ));
    }
    if task.path.exists() {
        fs::remove_file(&task.path).map_err(|e| e.to_string())?;
    }
    fs::rename(&temp, &task.path).map_err(|e| e.to_string())?;
    Ok(size)
}

fn download_mod_queue(
    app: &AppHandle,
    client: &Client,
    tasks: &[ModDownload],
) -> Result<u64, String> {
    if tasks.is_empty() {
        return Ok(0);
    }
    let queue = Arc::new(Mutex::new(VecDeque::from(
        tasks.iter().cloned().enumerate().collect::<Vec<_>>(),
    )));
    let (tx, rx) = mpsc::channel();
    let workers = 8.min(tasks.len());
    let mut received = 0usize;
    let mut total_bytes = 0u64;
    let mut first_error = None;
    thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let tx = tx.clone();
            let client = client.clone();
            scope.spawn(move || loop {
                let item = queue.lock().ok().and_then(|mut q| q.pop_front());
                let Some((index, task)) = item else { break };
                let result = download_mod(&client, &task);
                if tx.send((index, result)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        for (index, result) in rx {
            received += 1;
            match result {
                Ok(size) => total_bytes = total_bytes.saturating_add(size),
                Err(error) if first_error.is_none() => first_error = Some(error),
                Err(_) => {}
            }
            emit_pack_progress(
                app,
                "modpack-download",
                received,
                tasks.len(),
                format!("Äang táº£i mod ({received}/{})", tasks.len()),
            );
            let _ = index;
        }
        Ok::<(), String>(())
    })?;
    if let Some(error) = first_error {
        return Err(error);
    }
    if received != tasks.len() {
        return Err("KhĂ´ng táº£i Ä‘á»§ cĂ¡c mod báº¯t buá»™c".into());
    }
    Ok(total_bytes)
}

fn resolve_mod_downloads(
    app: &AppHandle,
    client: &Client,
    files: &[CfFile],
) -> Result<Vec<ModDownload>, String> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let queue = Arc::new(Mutex::new(VecDeque::from(files.to_vec())));
    let (tx, rx) = mpsc::channel();
    let workers = 6.min(files.len());
    let mut resolved = vec![String::new(); files.len()];
    thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let tx = tx.clone();
            let client = client.clone();
            scope.spawn(move || loop {
                let item = queue.lock().ok().and_then(|mut q| q.pop_front());
                let Some(item) = item else { break };
                let result = resolve_cf_file(&client, &item);
                if tx.send((item.index, result)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        let mut received = 0;
        for (index, result) in rx {
            match result {
                Ok(url) if index < resolved.len() => {
                    resolved[index] = url;
                    received += 1;
                    emit_pack_progress(
                        app,
                        "modpack-resolve",
                        received,
                        files.len(),
                        format!("ÄĂ£ láº¥y link dependency ({received}/{})", files.len()),
                    );
                }
                Ok(_) => return Err("Chá»‰ sá»‘ mod khĂ´ng há»£p lá»‡".to_string()),
                Err(error) => return Err(error),
            }
        }
        if received != files.len() {
            return Err("KhĂ´ng resolve Ä‘á»§ link táº£i mod CurseForge".into());
        }
        Ok(())
    })?;
    Ok(files
        .iter()
        .enumerate()
        .map(|(index, file)| ModDownload {
            url: resolved[index].clone(),
            path: PathBuf::from("mods").join(&file.file_name),
        })
        .collect())
}

fn collect_overrides(
    app: &AppHandle,
    zip_path: &Path,
    overrides_prefix: &str,
    stage: &Path,
) -> Result<Vec<String>, String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("ZIP modpack khĂ´ng há»£p lá»‡: {e}"))?;
    let archive_len = archive.len();
    let mut staged = Vec::new();
    let mut total_uncompressed = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        if entry.is_dir() || !entry.name().starts_with(&format!("{overrides_prefix}/")) {
            if index % 25 == 0 {
                emit_pack_progress(
                    app,
                    "modpack-extract",
                    index + 1,
                    archive_len,
                    format!("Äang quĂ©t overrides ({}/{archive_len})", index + 1),
                );
            }
            continue;
        }
        total_uncompressed = total_uncompressed.saturating_add(entry.size());
        if entry.size() > 1024 * 1024 * 1024 || total_uncompressed > 5 * 1024 * 1024 * 1024 {
            return Err("ZIP modpack vÆ°á»£t giá»›i háº¡n giáº£i nĂ©n an toĂ n".into());
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("ZIP modpack chá»©a symbolic link; tá»« chá»‘i cĂ i Ä‘áº·t".into());
        }
        let relative = entry
            .name()
            .strip_prefix(&format!("{overrides_prefix}/"))
            .unwrap_or("");
        if is_user_owned_config(relative) {
            continue;
        }
        let safe = match safe_pack_path(relative) {
            Ok(path) => path,
            Err(_) => continue,
        };
        let dest = stage.join(&safe);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut output = File::create(&dest).map_err(|e| e.to_string())?;
        let entry_name = entry.name().to_string();
        std::io::copy(&mut entry, &mut output).map_err(|e| {
            format!(
                "Không giải nén/kiểm tra CRC entry {entry_name} trong ZIP modpack: {e}"
            )
        })?;
        staged.push(safe.to_string_lossy().replace('\\', "/"));
        emit_pack_progress(
            app,
            "modpack-extract",
            index + 1,
            archive_len,
            format!("Äang giáº£i nĂ©n overrides ({}/{archive_len})", index + 1),
        );
    }
    Ok(staged)
}

fn assert_no_symlink_path(base: &Path, relative: &Path) -> Result<(), String> {
    let mut current = base.to_path_buf();
    for component in relative.components() {
        current.push(component);
        if let Ok(metadata) = fs::symlink_metadata(&current) {
            if metadata.file_type().is_symlink() {
                return Err(format!(
                    "Tá»« chá»‘i Ä‘Æ°á»ng dáº«n cĂ³ symbolic link: {}",
                    relative.display()
                ));
            }
        }
    }
    Ok(())
}

fn apply_managed_files(
    app: &AppHandle,
    instance: &Path,
    stage: &Path,
    paths: &[String],
    version: &str,
) -> Result<usize, String> {
    let meta_path = instance.join(".cobblemon-smp-managed-files.json");
    let old: Value = fs::read(&meta_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| serde_json::json!({"files":{}}));
    let old_files = old
        .get("files")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut next_files = serde_json::Map::new();
    let mut unique = HashSet::new();
    let rollback = stage.join(".rollback");
    fs::create_dir_all(&rollback).map_err(|e| e.to_string())?;
    let mut changed: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut created: Vec<PathBuf> = Vec::new();
    let total_steps = paths.len().saturating_add(old_files.len()).max(1);
    let mut completed_steps = 0usize;
    let operation = (|| -> Result<(), String> {
        for relative in paths {
            if is_user_owned_config(relative) {
                completed_steps += 1;
                emit_pack_progress(
                    app,
                    "modpack-apply",
                    completed_steps,
                    total_steps,
                    format!("Giữ cấu hình cá nhân ({completed_steps}/{total_steps})"),
                );
                continue;
            }
            let safe = safe_pack_path(relative)?;
            let normalized = safe.to_string_lossy().replace('\\', "/");
            if !unique.insert(normalized.clone()) {
                return Err(format!(
                    "Modpack cĂ³ tá»‡p trĂ¹ng Ä‘Æ°á»ng dáº«n: {normalized}"
                ));
            }
            let source = stage.join(&safe);
            let destination = instance.join(&safe);
            assert_no_symlink_path(instance, &safe)?;

            // Keep personal options when upgrading; seed the original pack options on first install.
            if normalized.eq_ignore_ascii_case("options.txt") {
                if !destination.exists() {
                    fs::copy(&source, &destination).map_err(|e| e.to_string())?;
                    created.push(destination.clone());
                }
                completed_steps += 1;
                emit_pack_progress(
                    app,
                    "modpack-apply",
                    completed_steps,
                    total_steps,
                    format!("Giữ hoặc khởi tạo options.txt ({completed_steps}/{total_steps})"),
                );
                continue;
            }
            // The server list is merged after managed files to preserve entries added by players.
            if normalized.eq_ignore_ascii_case("servers.dat") {
                completed_steps += 1;
                emit_pack_progress(
                    app,
                    "modpack-apply",
                    completed_steps,
                    total_steps,
                    format!("Chuẩn bị danh sách máy chủ ({completed_steps}/{total_steps})"),
                );
                continue;
            }

            let next_hash = sha256_file(&source)?;
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            if destination.exists() {
                let current_hash = sha256_file(&destination)?;
                if current_hash != next_hash {
                    // Official config overrides are pack-owned; apply corrected pack defaults.
                    // Iris preferences are excluded earlier and remain user-owned.
                    if old_files.get(&normalized).and_then(Value::as_str)
                        != Some(current_hash.as_str())
                        && !normalized.starts_with("config/")
                    {
                        return Err(format!("File người chơi đã tồn tại hoặc bị chỉnh sửa: {normalized}. Không ghi đè."));
                    }
                    let backup = rollback.join(&safe);
                    if let Some(parent) = backup.parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    fs::copy(&destination, &backup).map_err(|e| e.to_string())?;
                    changed.push((destination.clone(), backup));
                }
            } else {
                created.push(destination.clone());
            }
            if !destination.exists() || sha256_file(&destination)? != next_hash {
                let temp = destination.with_extension("cobblemon-tmp");
                fs::copy(&source, &temp).map_err(|e| e.to_string())?;
                if destination.exists() {
                    fs::remove_file(&destination).map_err(|e| e.to_string())?;
                }
                fs::rename(&temp, &destination).map_err(|e| e.to_string())?;
            }
            next_files.insert(normalized, Value::String(next_hash));
            completed_steps += 1;
            emit_pack_progress(
                app,
                "modpack-apply",
                completed_steps,
                total_steps,
                format!("Áp dụng và xác minh tệp modpack ({completed_steps}/{total_steps})"),
            );
        }
        // Merge the official pack server list, replace retired server addresses,
        // and preserve unrelated servers the player has already saved.
        let servers_source = stage.join("servers.dat");
        let servers_destination = instance.join("servers.dat");
        assert_no_symlink_path(instance, Path::new("servers.dat"))?;
        if servers_destination.exists() {
            let backup = rollback.join("servers.dat");
            fs::copy(&servers_destination, &backup).map_err(|e| e.to_string())?;
            changed.push((servers_destination.clone(), backup));
        } else {
            created.push(servers_destination.clone());
        }
        merge_cobblemon_servers_dat(
            servers_source.is_file().then_some(servers_source.as_path()),
            &servers_destination,
        )?;

        for (relative, old_hash) in &old_files {
            if is_user_owned_config(relative) {
                continue;
            }
            if next_files.contains_key(relative) {
                completed_steps += 1;
                emit_pack_progress(
                    app,
                    "modpack-apply",
                    completed_steps,
                    total_steps,
                    format!("Đối chiếu tệp cũ ({completed_steps}/{total_steps})"),
                );
                continue;
            }
            let safe = match safe_pack_path(relative) {
                Ok(path) => path,
                Err(_) => continue,
            };
            let destination = instance.join(&safe);
            assert_no_symlink_path(instance, &safe)?;
            if destination.is_file()
                && sha256_file(&destination)? == old_hash.as_str().unwrap_or("")
            {
                let backup = rollback.join(&safe);
                if let Some(parent) = backup.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::copy(&destination, &backup).map_err(|e| e.to_string())?;
                changed.push((destination.clone(), backup));
                fs::remove_file(&destination).map_err(|e| e.to_string())?;
            }
            completed_steps += 1;
            emit_pack_progress(
                app,
                "modpack-apply",
                completed_steps,
                total_steps,
                format!("Đối chiếu tệp cũ ({completed_steps}/{total_steps})"),
            );
        }
        let metadata = serde_json::json!({"packVersion":version,"files":next_files});
        let temp = meta_path.with_extension("json.tmp");
        fs::write(
            &temp,
            serde_json::to_vec_pretty(&metadata).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if meta_path.exists() {
            fs::remove_file(&meta_path).map_err(|e| e.to_string())?;
        }
        fs::rename(temp, &meta_path).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(error) = operation {
        for path in created.iter().rev() {
            let _ = fs::remove_file(path);
        }
        for (destination, backup) in changed.iter().rev() {
            let _ = fs::copy(backup, destination);
        }
        return Err(error);
    }
    fs::write(instance.join(".cobblemon-smp-pack-version"), version).map_err(|e| e.to_string())?;
    Ok(unique.len())
}

fn release_zip_asset(
    client: &Client,
    repository: &str,
    tag: &str,
) -> Result<(String, u64), String> {
    let url = format!("https://api.github.com/repos/{repository}/releases/tags/{tag}");
    let release: Value = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|error| format!("Không đọc được release cũ {tag}: {error}"))?
        .json()
        .map_err(|error| format!("Release cũ {tag} trả JSON lỗi: {error}"))?;
    let asset = release
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| {
            assets.iter().find(|asset| {
                asset
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|name| {
                        (name.starts_with("Cobblemon-SMP-") || name.starts_with("Cobblemon SMP-"))
                            && name.to_ascii_lowercase().ends_with(".zip")
                    })
            })
        })
        .ok_or_else(|| format!("Release cũ {tag} không có ZIP modpack"))?;
    let url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .ok_or("Release cũ thiếu URL ZIP")?;
    let size = asset
        .get("size")
        .and_then(Value::as_u64)
        .filter(|size| *size > 0)
        .ok_or("Release cũ thiếu kích thước ZIP")?;
    Ok((url.to_string(), size))
}

fn zip_manifest(archive: &mut zip::ZipArchive<HttpRangeReader>) -> Result<Value, String> {
    let manifest_path = if archive.file_names().any(|name| name == "manifest.json") {
        "manifest.json"
    } else if archive
        .file_names()
        .any(|name| name == ".minecraft/manifest.json")
    {
        ".minecraft/manifest.json"
    } else {
        return Err("ZIP modpack thiếu manifest.json".into());
    };
    let mut entry = archive
        .by_name(manifest_path)
        .map_err(|error| error.to_string())?;
    if entry.size() > 10 * 1024 * 1024 {
        return Err("manifest.json vượt giới hạn kích thước".into());
    }
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| format!("manifest.json không hợp lệ: {error}"))
}

fn manifest_cf_files(manifest: &Value) -> Result<Vec<CfFile>, String> {
    if manifest
        .get("minecraft")
        .and_then(|value| value.get("version"))
        .and_then(Value::as_str)
        != Some("1.21.1")
    {
        return Err("Modpack không khai báo Minecraft 1.21.1".into());
    }
    let loader_ok = manifest
        .get("minecraft")
        .and_then(|value| value.get("modLoaders"))
        .and_then(Value::as_array)
        .is_some_and(|loaders| {
            loaders.iter().any(|loader| {
                loader.get("primary").and_then(Value::as_bool) == Some(true)
                    && loader
                        .get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| id.to_ascii_lowercase().starts_with("fabric-0.20.1"))
            })
        });
    if !loader_ok {
        return Err("Modpack không khai báo Fabric Loader 0.20.1 là loader chính".into());
    }
    let files = manifest
        .get("files")
        .and_then(Value::as_array)
        .ok_or("Manifest thiếu danh sách files")?;
    let mut result = Vec::new();
    let mut names = HashSet::new();
    for item in files
        .iter()
        .filter(|item| item.get("required").and_then(Value::as_bool) != Some(false))
    {
        let project_id = item
            .get("projectID")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
            .ok_or("Manifest có projectID không hợp lệ")?;
        let file_id = item
            .get("fileID")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
            .ok_or("Manifest có fileID không hợp lệ")?;
        let file_name = safe_mod_file_name(
            item.get("fileName").and_then(Value::as_str).unwrap_or(""),
            file_id,
        )?;
        if !names.insert(file_name.to_ascii_lowercase()) {
            return Err(format!("Manifest có fileName trùng: {file_name}"));
        }
        result.push(CfFile {
            index: result.len(),
            project_id,
            file_id,
            file_name,
        });
    }
    if result.is_empty() {
        return Err("Modpack không có dependency bắt buộc trong manifest".into());
    }
    Ok(result)
}

fn overrides_prefix(
    manifest: &Value,
    archive: &zip::ZipArchive<HttpRangeReader>,
) -> Result<String, String> {
    let root = if manifest
        .get("overrides")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.is_empty())
    {
        manifest.get("overrides").and_then(Value::as_str).unwrap()
    } else {
        "overrides"
    };
    let path = Path::new(root);
    if path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err("Tên thư mục overrides không an toàn".into());
    }
    let prefix = if archive
        .file_names()
        .any(|name| name == ".minecraft/manifest.json")
    {
        format!(".minecraft/{root}")
    } else {
        root.to_string()
    };
    Ok(prefix)
}

fn managed_hashes(instance: &Path) -> serde_json::Map<String, Value> {
    fs::read(instance.join(".cobblemon-smp-managed-files.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| value.get("files").and_then(Value::as_object).cloned())
        .unwrap_or_default()
}

fn local_managed_file_is_valid(
    instance: &Path,
    relative: &str,
    old_files: &serde_json::Map<String, Value>,
) -> bool {
    let Some(expected) = old_files.get(relative).and_then(Value::as_str) else {
        return false;
    };
    let Ok(path) = safe_pack_path(relative) else {
        return false;
    };
    let path = instance.join(path);
    path.is_file() && sha256_file(&path).is_ok_and(|hash| hash.eq_ignore_ascii_case(expected))
}

fn stage_existing_file(instance: &Path, stage: &Path, relative: &str) -> Result<(), String> {
    let safe = safe_pack_path(relative)?;
    let source = instance.join(&safe);
    let destination = stage.join(&safe);
    if !source.is_file() {
        return Err(format!("Không tìm thấy tệp cũ cần giữ lại: {relative}"));
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::copy(source, destination).map_err(|error| error.to_string())?;
    Ok(())
}

fn apply_incremental_update(
    app: &AppHandle,
    client: &Client,
    instance: &Path,
    request: IncrementalUpdateRequest<'_>,
) -> Result<ModpackInstallResult, String> {
    let IncrementalUpdateRequest {
        old_version,
        version,
        latest_url,
        latest_size,
        cache_dir,
    } = request;
    emit_pack_progress(
        app,
        "modpack-delta-index",
        0,
        1,
        "Đang đọc danh mục ZIP mới qua HTTP Range (không tải toàn bộ ZIP)...".into(),
    );
    let mut latest_zip =
        zip::ZipArchive::new(HttpRangeReader::new(client, latest_url, latest_size))
            .map_err(|error| format!("Không đọc được danh mục ZIP mới: {error}"))?;
    let latest_manifest = zip_manifest(&mut latest_zip)?;
    let new_cf_files = manifest_cf_files(&latest_manifest)?;
    let new_prefix = overrides_prefix(&latest_manifest, &latest_zip)?;
    emit_pack_progress(
        app,
        "modpack-delta-index",
        1,
        1,
        "Đã đọc manifest và danh mục ZIP; chuẩn bị chỉ tải tệp thay đổi".into(),
    );

    let old_archive =
        release_zip_asset(client, "kingjar367/Cobblemon-SMP-Launcher-v2", old_version).and_then(
            |(url, size)| {
                zip::ZipArchive::new(HttpRangeReader::new(client, &url, size))
                    .map_err(|error| format!("Không đọc được ZIP modpack cũ: {error}"))
            },
        );
    let (old_cf_files, old_override_meta, old_range_bytes) = if let Ok(mut archive) = old_archive {
        let old_manifest = zip_manifest(&mut archive)?;
        let old_cf = manifest_cf_files(&old_manifest)?;
        let old_prefix = overrides_prefix(&old_manifest, &archive)?;
        let mut overrides = std::collections::HashMap::new();
        let names: Vec<String> = archive.file_names().map(str::to_string).collect();
        for name in names {
            let Some(relative) = name.strip_prefix(&format!("{old_prefix}/")) else {
                continue;
            };
            if let Ok(safe) = safe_pack_path(relative) {
                let entry = archive.by_name(&name).map_err(|error| error.to_string())?;
                if entry.is_dir() {
                    continue;
                }
                overrides.insert(
                    safe.to_string_lossy().replace('\\', "/"),
                    (entry.crc32(), entry.size()),
                );
            }
        }
        let bytes = archive.into_inner().downloaded;
        (Some(old_cf), Some(overrides), bytes)
    } else {
        (None, None, 0)
    };

    let old_files = managed_hashes(instance);
    let stage = cache_dir.join("delta-staging");
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|error| error.to_string())?;
    }
    fs::create_dir_all(&stage).map_err(|error| error.to_string())?;

    let old_cf_by_path: std::collections::HashMap<String, (u64, u64)> = old_cf_files
        .unwrap_or_default()
        .into_iter()
        .map(|file| {
            (
                format!("mods/{}", file.file_name),
                (file.project_id, file.file_id),
            )
        })
        .collect();
    let mut changed_cf = Vec::new();
    let mut all_paths = Vec::new();
    for file in &new_cf_files {
        let relative = format!("mods/{}", file.file_name);
        let source_unchanged =
            old_cf_by_path.get(&relative) == Some(&(file.project_id, file.file_id));
        if source_unchanged && local_managed_file_is_valid(instance, &relative, &old_files) {
            stage_existing_file(instance, &stage, &relative)?;
        } else {
            changed_cf.push(CfFile {
                index: changed_cf.len(),
                project_id: file.project_id,
                file_id: file.file_id,
                file_name: file.file_name.clone(),
            });
        }
        all_paths.push(relative);
    }

    let old_override_meta = old_override_meta.unwrap_or_default();
    let names: Vec<String> = latest_zip.file_names().map(str::to_string).collect();
    let mut override_entries = Vec::new();
    for name in names {
        let Some(relative) = name.strip_prefix(&format!("{new_prefix}/")) else {
            continue;
        };
        if is_user_owned_config(relative) {
            continue;
        }
        let safe = match safe_pack_path(relative) {
            Ok(path) => path,
            Err(_) => continue,
        };
        let entry = latest_zip
            .by_name(&name)
            .map_err(|error| error.to_string())?;
        if entry.is_dir() {
            continue;
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(format!("ZIP modpack chứa symbolic link: {relative}"));
        }
        let managed_path = safe.to_string_lossy().replace('\\', "/");
        let unchanged_in_archive = old_override_meta
            .get(&managed_path)
            .is_some_and(|old| *old == (entry.crc32(), entry.size()));
        if unchanged_in_archive && local_managed_file_is_valid(instance, &managed_path, &old_files)
        {
            stage_existing_file(instance, &stage, &managed_path)?;
        } else {
            override_entries.push((name, managed_path.clone()));
        }
        all_paths.push(managed_path);
    }

    let mut download_tasks = Vec::new();
    if !changed_cf.is_empty() {
        let resolved = resolve_mod_downloads(app, client, &changed_cf)?;
        for task in resolved {
            download_tasks.push(ModDownload {
                url: task.url,
                path: stage.join(task.path),
            });
        }
    } else {
        emit_pack_progress(
            app,
            "modpack-resolve",
            0,
            0,
            "Không có dependency CurseForge nào thay đổi".into(),
        );
    }
    let mod_bytes = download_mod_queue(app, client, &download_tasks)?;
    if download_tasks.is_empty() {
        emit_pack_progress(
            app,
            "modpack-download",
            0,
            0,
            "Không cần tải lại mod nào".into(),
        );
    }

    let mut extracted = 0usize;
    let override_total = override_entries.len();
    for (name, relative) in override_entries {
        let mut entry = latest_zip
            .by_name(&name)
            .map_err(|error| error.to_string())?;
        let destination = stage.join(safe_pack_path(&relative)?);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut output = File::create(&destination).map_err(|error| error.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
        output.flush().map_err(|error| error.to_string())?;
        extracted += 1;
        emit_pack_progress(
            app,
            "modpack-delta-download",
            extracted,
            override_total,
            format!("Đã tải tệp thay đổi ({extracted}/{override_total}): {relative}"),
        );
    }
    if override_total == 0 {
        emit_pack_progress(
            app,
            "modpack-delta-download",
            0,
            0,
            "Không có file override mới hoặc thay đổi".into(),
        );
    }

    let mut unique = HashSet::new();
    for path in &all_paths {
        if !unique.insert(path.clone()) {
            return Err(format!(
                "Modpack có đường dẫn trùng giữa dependencies và overrides: {path}"
            ));
        }
    }
    emit_pack_progress(
        app,
        "modpack-apply",
        0,
        all_paths.len().max(1),
        "Đang áp dụng phần thay đổi và đối chiếu tệp đã xóa...".into(),
    );
    let installed_files = apply_managed_files(app, instance, &stage, &all_paths, version)?;
    remove_legacy_vinamc_artifacts(instance)?;
    let (_, verified_files) = verify_with_progress(instance, Some(app), "modpack-final-verify")?;
    if verified_files != installed_files {
        return Err(format!(
            "Số tệp xác minh không khớp: {verified_files}/{installed_files}"
        ));
    }
    let resource_packs = ensure_all_resource_packs_enabled(instance)?;
    let range_bytes = latest_zip
        .into_inner()
        .downloaded
        .saturating_add(old_range_bytes);
    let _ = fs::remove_dir_all(cache_dir);
    emit_pack_progress(
        app,
        "modpack-done",
        1,
        1,
        format!("Đã cập nhật {version}: {installed_files} tệp, {resource_packs} resource packs; tải gia tăng {} MB", (range_bytes + mod_bytes) as f64 / 1_048_576.0),
    );
    Ok(ModpackInstallResult {
        version: version.to_string(),
        file_name: "GitHub Release ZIP (HTTP Range)".into(),
        installed_files,
        mods_count: new_cf_files.len(),
        downloaded_bytes: range_bytes.saturating_add(mod_bytes),
    })
}

#[tauri::command]
fn install_github_modpack_blocking(
    app: AppHandle,
    instance_path: String,
) -> Result<ModpackInstallResult, String> {
    const REPOSITORY: &str = "kingjar367/Cobblemon-SMP-Launcher-v2";
    const ASSET_PREFIXES: [&str; 2] = ["Cobblemon-SMP-", "Cobblemon SMP-"];
    let instances_root = data_dir()?
        .join("instances")
        .canonicalize()
        .map_err(|e| format!("KhĂ´ng tĂ¬m tháº¥y thÆ° má»¥c instances: {e}"))?;
    let instance = PathBuf::from(&instance_path)
        .canonicalize()
        .map_err(|e| format!("Instance khĂ´ng tá»“n táº¡i: {e}"))?;
    if instance.parent() != Some(instances_root.as_path())
        || instance.file_name().and_then(|name| name.to_str()) != Some("cobblemon-smp")
    {
        return Err(
            "Chỉ cho phép cài đặt lại đúng instance instances/cobblemon-smp của launcher".into(),
        );
    }

    emit_pack_progress(
        &app,
        "modpack-check",
        0,
        1,
        "Äang kiá»ƒm tra GitHub Releases...".into(),
    );
    let client = github_client()?;
    let release_url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=100");
    let release_response = client
        .get(&release_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|e| format!("KhĂ´ng káº¿t ná»‘i Ä‘Æ°á»£c GitHub Releases: {e}"))?;
    if release_response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("Repository GitHub chưa có Release công khai. Hãy publish một Release kèm ZIP modpack Cobblemon-SMP-*.zip trước.".into());
    }
    let releases: Value = release_response
        .error_for_status()
        .map_err(|e| format!("GitHub Release API lá»—i: {e}"))?
        .json()
        .map_err(|e| format!("GitHub Release JSON lá»—i: {e}"))?;
    let release = releases
        .as_array()
        .and_then(|items| {
            items.iter().find(|item| {
                if item.get("draft").and_then(Value::as_bool) == Some(true)
                    || item.get("prerelease").and_then(Value::as_bool) == Some(true)
                {
                    return false;
                }
                item.get("assets")
                    .and_then(Value::as_array)
                    .is_some_and(|assets| {
                        assets.iter().any(|asset| {
                            asset
                                .get("name")
                                .and_then(Value::as_str)
                                .is_some_and(|name| {
                                    ASSET_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
                                        && name.to_ascii_lowercase().ends_with(".zip")
                                })
                        })
                    })
            })
        })
        .ok_or("GitHub chưa có stable Release chứa ZIP modpack Cobblemon SMP")?;
    let version = release
        .get("tag_name")
        .and_then(Value::as_str)
        .filter(|tag| {
            !tag.is_empty()
                && tag.len() <= 80
                && tag
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
        })
        .ok_or("GitHub Release thiáº¿u tag há»£p lá»‡")?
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
                        ASSET_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
                            && name.to_ascii_lowercase().ends_with(".zip")
                    })
            })
        })
        .ok_or_else(|| {
            format!(
                "Release {version} thiáº¿u ZIP modpack Cobblemon SMP Ä‘Ăºng Ä‘á»‹nh dáº¡ng tĂªn"
            )
        })?;
    let file_name = asset
        .get("name")
        .and_then(Value::as_str)
        .ok_or("Asset thiáº¿u tĂªn")?
        .to_string();
    let asset_id = asset
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("Asset thiáº¿u ID")?;
    let download_url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .ok_or("Asset thiáº¿u download URL")?;
    let parsed_url = reqwest::Url::parse(download_url).map_err(|e| e.to_string())?;
    if parsed_url.scheme() != "https" || parsed_url.host_str() != Some("github.com") {
        return Err("GitHub Release asset URL khĂ´ng há»£p lá»‡".into());
    }
    let digest = asset.get("digest").and_then(Value::as_str).unwrap_or("");
    let expected_sha256 = digest.strip_prefix("sha256:").ok_or(
        "GitHub Release asset thiáº¿u SHA-256 digest; tá»« chá»‘i cĂ i Ä‘áº·t ZIP khĂ´ng cĂ³ checksum",
    )?;
    if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("GitHub Release asset cĂ³ SHA-256 khĂ´ng há»£p lá»‡".into());
    }
    let expected_size = asset
        .get("size")
        .and_then(Value::as_u64)
        .filter(|size| *size > 0)
        .ok_or("GitHub Release asset thiáº¿u kĂch thÆ°á»›c há»£p lá»‡")?;

    if let Ok((local_version, _)) = verify(&instance) {
        if local_version == version {
            let (_, verified_files) =
                verify_with_progress(&instance, Some(&app), "modpack-verify")?;
            emit_pack_progress(
                &app,
                "modpack-done",
                1,
                1,
                format!("Modpack {version} Ä‘Ă£ má»›i nháº¥t ({verified_files} tá»‡p Ä‘Æ°á»£c xĂ¡c minh)"),
            );
            return Ok(ModpackInstallResult {
                version,
                file_name,
                installed_files: verified_files,
                mods_count: 0,
                downloaded_bytes: 0,
            });
        }
    }

    // A different release (or an invalid local installation) requires a clean
    // instance. The launcher intentionally removes every file in this profile,
    // including player-added files and personal settings, before downloading
    // the replacement pack. Do not attempt a delta update or preserve old data.
    emit_pack_progress(
        &app,
        "modpack-apply",
        0,
        1,
        format!("Phát hiện modpack cần cài lại ({version}); đang xóa toàn bộ instance cũ..."),
    );
    fs::remove_dir_all(&instance)
        .map_err(|error| format!("Không thể xóa instance modpack cũ: {error}"))?;
    fs::create_dir_all(&instance)
        .map_err(|error| format!("Không thể tạo lại thư mục instance: {error}"))?;

    let cache_dir = instance
        .join(".cobblemon-smp-sync-cache")
        .join(format!("cfpack-{asset_id}"));
    fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
    let zip_path = cache_dir.join("modpack.zip");
    emit_pack_progress(
        &app,
        "modpack-zip-download",
        0,
        1,
        format!("Äang táº£i {file_name} tá»« GitHub Releases..."),
    );
    let zip_bytes = download_release_zip(
        &app,
        &client,
        download_url,
        &zip_path,
        expected_size,
        expected_sha256,
    )?;
    emit_pack_progress(
        &app,
        "modpack-zip-download",
        1,
        1,
        "ÄĂ£ táº£i vĂ  xĂ¡c minh SHA-256 ZIP modpack".into(),
    );

    let zip_file = File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(zip_file)
        .map_err(|e| format!("ZIP modpack khĂ´ng há»£p lá»‡: {e}"))?;
    let manifest_path = if archive.file_names().any(|name| name == "manifest.json") {
        "manifest.json"
    } else if archive
        .file_names()
        .any(|name| name == ".minecraft/manifest.json")
    {
        ".minecraft/manifest.json"
    } else {
        return Err("ZIP modpack thiáº¿u manifest.json".into());
    };
    let mut manifest_entry = archive.by_name(manifest_path).map_err(|e| e.to_string())?;
    if manifest_entry.size() > 10 * 1024 * 1024 {
        return Err("manifest.json vÆ°á»£t giá»›i háº¡n kĂch thÆ°á»›c".into());
    }
    let mut manifest_text = String::new();
    manifest_entry
        .read_to_string(&mut manifest_text)
        .map_err(|e| {
            format!("Không đọc/kiểm tra CRC entry {manifest_path} trong ZIP modpack: {e}")
        })?;
    drop(manifest_entry);
    let manifest: Value = serde_json::from_str(&manifest_text)
        .map_err(|e| format!("manifest.json khĂ´ng há»£p lá»‡: {e}"))?;
    if manifest
        .get("minecraft")
        .and_then(|v| v.get("version"))
        .and_then(Value::as_str)
        != Some("1.21.1")
    {
        return Err("Modpack khĂ´ng khai bĂ¡o Minecraft 1.21.1".into());
    }
    let loader_ok = manifest
        .get("minecraft")
        .and_then(|v| v.get("modLoaders"))
        .and_then(Value::as_array)
        .is_some_and(|loaders| {
            loaders.iter().any(|loader| {
                loader.get("primary").and_then(Value::as_bool) == Some(true)
                    && loader
                        .get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| id.to_ascii_lowercase().starts_with("fabric-0.20.1"))
            })
        });
    if !loader_ok {
        return Err("Modpack khĂ´ng khai bĂ¡o Fabric Loader 0.20.1 lĂ  loader chĂnh".into());
    }

    let manifest_files = manifest
        .get("files")
        .and_then(Value::as_array)
        .ok_or("Manifest thiáº¿u danh sĂ¡ch files")?;
    let mut cf_files = Vec::new();
    for item in manifest_files
        .iter()
        .filter(|item| item.get("required").and_then(Value::as_bool) != Some(false))
    {
        let project_id = item
            .get("projectID")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
            .ok_or("Manifest cĂ³ projectID khĂ´ng há»£p lá»‡")?;
        let file_id = item
            .get("fileID")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
            .ok_or("Manifest cĂ³ fileID khĂ´ng há»£p lá»‡")?;
        let raw_name = item.get("fileName").and_then(Value::as_str).unwrap_or("");
        cf_files.push(CfFile {
            index: cf_files.len(),
            project_id,
            file_id,
            file_name: safe_mod_file_name(raw_name, file_id)?,
        });
    }
    if cf_files.is_empty() {
        return Err("Modpack khĂ´ng cĂ³ dependency báº¯t buá»™c trong manifest".into());
    }

    let root_entry = if manifest_path.starts_with(".minecraft/") {
        ".minecraft"
    } else {
        ""
    };
    let overrides = manifest
        .get("overrides")
        .and_then(Value::as_str)
        .unwrap_or("overrides");
    let overrides_path = Path::new(overrides);
    if overrides.is_empty()
        || overrides_path.is_absolute()
        || overrides_path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err("TĂªn thÆ° má»¥c overrides khĂ´ng an toĂ n".into());
    }
    let overrides_prefix = if root_entry.is_empty() {
        overrides.to_string()
    } else {
        format!("{root_entry}/{overrides}")
    };

    let stage_dir = cache_dir.join("staging");
    if stage_dir.exists() {
        fs::remove_dir_all(&stage_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&stage_dir).map_err(|e| e.to_string())?;
    emit_pack_progress(
        &app,
        "modpack-resolve",
        0,
        cf_files.len(),
        format!(
            "Äang láº¥y link táº£i {} dependency CurseForge...",
            cf_files.len()
        ),
    );
    let resolved = resolve_mod_downloads(&app, &client, &cf_files)?;
    emit_pack_progress(
        &app,
        "modpack-resolve",
        cf_files.len(),
        cf_files.len(),
        "ÄĂ£ láº¥y Ä‘á»§ link táº£i dependency".into(),
    );
    let mut download_tasks = Vec::with_capacity(resolved.len());
    let mut staged_paths = Vec::new();
    let mut unique_paths = HashSet::new();
    for task in resolved {
        let relative = task.path.to_string_lossy().replace('\\', "/");
        if !unique_paths.insert(relative.clone()) {
            return Err(format!("Manifest cĂ³ fileName trĂ¹ng: {relative}"));
        }
        staged_paths.push(relative);
        download_tasks.push(ModDownload {
            url: task.url,
            path: stage_dir.join(task.path),
        });
    }
    emit_pack_progress(
        &app,
        "modpack-download",
        0,
        download_tasks.len(),
        format!("Äang táº£i {} mod...", download_tasks.len()),
    );
    let mod_bytes = download_mod_queue(&app, &client, &download_tasks)?;

    emit_pack_progress(
        &app,
        "modpack-extract",
        0,
        1,
        "Äang trĂch xuáº¥t overrides an toĂ n...".into(),
    );
    let mut override_paths = collect_overrides(&app, &zip_path, &overrides_prefix, &stage_dir)?;
    let removed_legacy = remove_legacy_vinamc_artifacts(&stage_dir)?;
    override_paths.retain(|path| !removed_legacy.contains(path));
    for path in override_paths {
        if !unique_paths.insert(path.clone()) {
            return Err(format!(
                "Modpack cĂ³ Ä‘Æ°á»ng dáº«n trĂ¹ng giá»¯a mods vĂ  overrides: {path}"
            ));
        }
        staged_paths.push(path);
    }
    emit_pack_progress(
        &app,
        "modpack-extract",
        1,
        1,
        "ÄĂ£ trĂch xuáº¥t overrides".into(),
    );

    emit_pack_progress(
        &app,
        "modpack-apply",
        0,
        staged_paths.len(),
        "Äang xĂ¡c minh vĂ  Ă¡p dá»¥ng modpack; tá»‡p cĂ¡ nhĂ¢n sáº½ khĂ´ng bá»‹ ghi Ä‘Ă¨..."
            .into(),
    );
    let installed_files =
        apply_managed_files(&app, &instance, &stage_dir, &staged_paths, &version)?;
    remove_legacy_vinamc_artifacts(&instance)?;
    emit_pack_progress(
        &app,
        "modpack-apply",
        installed_files,
        installed_files,
        "ÄĂ£ Ă¡p dá»¥ng cĂ¡c tá»‡p modpack an toĂ n".into(),
    );
    let (_, verified_files) = verify_with_progress(&instance, Some(&app), "modpack-final-verify")?;
    if verified_files != installed_files {
        return Err(format!(
            "Số tệp xác minh không khớp sau cài đặt: {verified_files}/{installed_files}"
        ));
    }
    let enabled_resource_packs = ensure_all_resource_packs_enabled(&instance)?;
    let _ = fs::remove_dir_all(&cache_dir);
    emit_pack_progress(
        &app,
        "modpack-done",
        1,
        1,
        format!(
            "Đã cài modpack {version}: {installed_files} tệp, {} mods, {enabled_resource_packs} resource packs được bật",
            cf_files.len()
        ),
    );
    Ok(ModpackInstallResult {
        version,
        file_name,
        installed_files,
        mods_count: cf_files.len(),
        downloaded_bytes: zip_bytes.saturating_add(mod_bytes),
    })
}

fn verify(instance: &Path) -> Result<(String, usize), String> {
    let verified = verify_with_progress(instance, None, "modpack-verify")?;
    ensure_all_resource_packs_enabled(instance)?;
    Ok(verified)
}

fn verify_with_progress(
    instance: &Path,
    app: Option<&AppHandle>,
    phase: &str,
) -> Result<(String, usize), String> {
    let root = data_dir()?
        .join("instances")
        .canonicalize()
        .map_err(|e| format!("KhĂ´ng tĂ¬m tháº¥y thÆ° má»¥c instances: {e}"))?;
    let instance = instance
        .canonicalize()
        .map_err(|e| format!("Instance khĂ´ng tá»“n táº¡i: {e}"))?;
    if !instance.starts_with(&root) {
        return Err("Instance náº±m ngoĂ i thÆ° má»¥c quáº£n lĂ½ cá»§a launcher".into());
    }
    let version_path = instance.join(".cobblemon-smp-pack-version");
    let version = fs::read_to_string(&version_path)
        .map_err(|_| {
            "ChÆ°a cĂ i modpack Cobblemon SMP (thiáº¿u file phiĂªn báº£n Ä‘Ă£ xĂ¡c minh)."
                .to_string()
        })?
        .trim()
        .to_string();
    if version.is_empty() {
        return Err("File phiĂªn báº£n modpack rá»—ng".into());
    }
    let manifest_path = instance.join(".cobblemon-smp-managed-files.json");
    let manifest: Value = serde_json::from_slice(&fs::read(&manifest_path).map_err(|_| {
        "Thiáº¿u danh sĂ¡ch tá»‡p modpack Ä‘Ă£ xĂ¡c minh; cáº§n cĂ i Ä‘áº·t láº¡i modpack."
            .to_string()
    })?)
    .map_err(|e| format!("Danh sĂ¡ch tá»‡p modpack lá»—i: {e}"))?;
    let files = manifest
        .get("files")
        .and_then(Value::as_object)
        .ok_or("Danh sĂ¡ch tá»‡p modpack khĂ´ng há»£p lá»‡")?;
    if files.is_empty() {
        return Err("Danh sĂ¡ch tá»‡p modpack trá»‘ng; khĂ´ng thá»ƒ xĂ¡c minh bá»™ cĂ i".into());
    }
    let total = files
        .keys()
        .filter(|path| !is_user_owned_config(path))
        .count();
    if let Some(app) = app {
        emit_pack_progress(
            app,
            phase,
            0,
            total,
            format!("Đang xác minh SHA-256 (0/{total})"),
        );
    }
    let mut verified = 0usize;
    for (relative, expected) in files {
        if is_user_owned_config(relative) {
            continue;
        }
        verified += 1;
        let relative_path = safe_pack_path(relative)?;
        let expected = expected
            .as_str()
            .ok_or("SHA-256 trong manifest khĂ´ng há»£p lá»‡")?;
        if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("SHA-256 khĂ´ng há»£p lá»‡: {relative}"));
        }
        let mut current = instance.clone();
        for part in relative_path.components() {
            current.push(part);
            if let Ok(meta) = fs::symlink_metadata(&current) {
                if meta.file_type().is_symlink() {
                    return Err(format!(
                        "Tá»« chá»‘i symbolic link trong modpack: {relative}"
                    ));
                }
            }
        }
        if !current.is_file() {
            return Err(format!("Thiáº¿u tá»‡p modpack: {relative}"));
        }
        let actual = sha256_file(&current)?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!("Tá»‡p modpack Ä‘Ă£ bá»‹ thay Ä‘á»•i: {relative}"));
        }
        if let Some(app) = app {
            emit_pack_progress(
                app,
                phase,
                verified,
                total,
                format!("Đang xác minh SHA-256 ({verified}/{total})"),
            );
        }
    }
    Ok((version, verified))
}

fn verify_modpack_instance_blocking(instance_path: String) -> ModpackVerification {
    match verify(Path::new(&instance_path)) {
        Ok((version, verified_files)) => ModpackVerification {
            installed: true,
            version: Some(version),
            verified_files,
            error: None,
        },
        Err(error) => ModpackVerification {
            installed: false,
            version: None,
            verified_files: 0,
            error: Some(error),
        },
    }
}

#[tauri::command]
pub async fn verify_modpack_instance(instance_path: String) -> Result<ModpackVerification, String> {
    tauri::async_runtime::spawn_blocking(move || verify_modpack_instance_blocking(instance_path))
        .await
        .map_err(|error| format!("Worker xác minh modpack bị lỗi: {error}"))
}

#[tauri::command]
pub async fn install_github_modpack(
    app: AppHandle,
    instance_path: String,
) -> Result<ModpackInstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        install_github_modpack_blocking(app, instance_path)
    })
    .await
    .map_err(|error| format!("Worker cài modpack bị lỗi: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::{
        nbt_merge_server_lists, nbt_parse_root, nbt_serialize_root, nbt_server_entry,
        nbt_server_ip, pack_progress_percent, remove_legacy_vinamc_artifacts, safe_pack_path,
        set_all_resource_packs_enabled, NbtValue,
    };

    #[test]
    fn removes_old_coin_ui_and_disabled_cobbleauction_but_preserves_premium_key_assets() {
        let dir =
            std::env::temp_dir().join(format!("cobblemon-legacy-cleanup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mods = dir.join("mods");
        let packs = dir.join("resourcepacks");
        let favorites = dir.join("config/roughlyenoughitems/favorites.json5");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::create_dir_all(&packs).unwrap();
        std::fs::create_dir_all(favorites.parent().unwrap()).unwrap();
        for name in [
            "vinamc-coin-gui-1.0.0.jar",
            "vinamc-coin-ui-1.0.0.jar",
            "cobbleauction-1.0.0.jar",
        ] {
            std::fs::write(mods.join(name), b"legacy mod").unwrap();
        }
        std::fs::write(
            mods.join("vinamc-premium-keys-client-0.1.0.jar"),
            b"required premium key assets",
        )
        .unwrap();
        std::fs::write(packs.join("VinaMC-Premium-Keys-1.21.1.zip"), b"legacy pack").unwrap();
        std::fs::write(
            dir.join("options.txt"),
            "resourcePacks:[\"vanilla\",\"file/VinaMC-Premium-Keys-1.21.1.zip\",\"file/keep.zip\"]\n",
        ).unwrap();
        std::fs::write(
            &favorites,
            "{\n  \"favorites\": [\n    \"minecraft:iron_ore\",\n    \"vinamc:basic_crate_key\"\n  ]\n}\n",
        ).unwrap();

        let removed = remove_legacy_vinamc_artifacts(&dir).unwrap();
        assert_eq!(removed.len(), 3);
        assert!(!mods.join("vinamc-coin-gui-1.0.0.jar").exists());
        assert!(!mods.join("vinamc-coin-ui-1.0.0.jar").exists());
        assert!(!mods.join("cobbleauction-1.0.0.jar").exists());
        assert!(mods.join("vinamc-premium-keys-client-0.1.0.jar").exists());
        assert!(packs.join("VinaMC-Premium-Keys-1.21.1.zip").exists());
        let options = std::fs::read_to_string(dir.join("options.txt")).unwrap();
        assert!(options.contains("file/Cobblemon-SMP-Premium-Keys-1.21.1.zip"));
        assert!(!options.contains("file/VinaMC-Premium-Keys-1.21.1.zip"));
        assert!(options.contains("file/keep.zip"));
        let favorites_text = std::fs::read_to_string(&favorites).unwrap();
        assert!(!favorites_text.contains("vinamc:"));
        assert!(favorites_text.contains("minecraft:iron_ore"));
        serde_json::from_str::<serde_json::Value>(&favorites_text).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preserves_user_owned_iris_configuration() {
        assert!(super::is_user_owned_config("config/iris.properties"));
        assert!(super::is_user_owned_config("CONFIG/IRIS.PROPERTIES"));
        assert!(!super::is_user_owned_config("config/sodium-options.json"));
        assert!(!super::is_user_owned_config("config/iris.properties.bak"));
    }

    #[test]
    fn allows_managed_modpack_roots() {
        assert!(safe_pack_path("mods/example.jar").is_ok());
        assert!(safe_pack_path("config/example.json").is_ok());
    }

    #[test]
    fn rejects_paths_outside_managed_roots() {
        assert!(safe_pack_path("options.txt").is_ok());
        assert!(safe_pack_path("servers.dat").is_ok());
        assert!(safe_pack_path("saves/world/level.dat").is_err());
        assert!(safe_pack_path("mods/../../outside.jar").is_err());
    }

    #[test]
    fn replaces_old_cobblemon_ips_and_preserves_personal_servers() {
        let mut root = NbtValue::Compound(vec![(
            "servers".into(),
            NbtValue::List(
                10,
                vec![
                    nbt_server_entry("Personal", "play.example.org"),
                    nbt_server_entry("Old primary", "mineclubvn.com"),
                    nbt_server_entry("Fallback", "r9-2.ivnbyte.com:23043"),
                ],
            ),
        )]);
        nbt_merge_server_lists(&mut root, None).unwrap();
        let NbtValue::Compound(fields) = &root else {
            panic!("root compound")
        };
        let Some((_, NbtValue::List(10, servers))) = fields.iter().find(|(k, _)| k == "servers")
        else {
            panic!("servers list")
        };
        assert_eq!(servers.len(), 2);
        assert!(servers
            .iter()
            .any(|v| nbt_server_ip(v) == Some("play.example.org")));
        assert!(servers
            .iter()
            .any(|v| nbt_server_ip(v) == Some("play.mineclubvn.com")));
        assert!(!servers
            .iter()
            .any(|v| nbt_server_ip(v) == Some("mineclubvn.com")));
        assert!(!servers
            .iter()
            .any(|v| nbt_server_ip(v) == Some("r9-2.ivnbyte.com:23043")));
    }

    #[test]
    fn nbt_servers_list_round_trips() {
        let root = NbtValue::Compound(vec![(
            "servers".into(),
            NbtValue::List(
                10,
                vec![nbt_server_entry("Cobblemon SMP", "play.mineclubvn.com")],
            ),
        )]);
        let bytes = nbt_serialize_root("", &root).unwrap();
        let (_, parsed) = nbt_parse_root(&bytes).unwrap();
        let NbtValue::Compound(fields) = parsed else {
            panic!("root compound")
        };
        let Some((_, NbtValue::List(10, servers))) = fields.iter().find(|(k, _)| k == "servers")
        else {
            panic!("servers list")
        };
        assert_eq!(servers.len(), 1);
        assert_eq!(nbt_server_ip(&servers[0]), Some("play.mineclubvn.com"));
    }

    #[test]
    fn enables_all_resource_packs_and_preserves_other_options() {
        let options = "sound:1.0\nresourcePacks:[\"vanilla\",\"file/old.zip\"]\nincompatibleResourcePacks:[\"file/new.zip\"]\ngamma:1.0\n";
        let packs = vec![
            "vanilla".to_string(),
            "file/new.zip".to_string(),
            "file/old.zip".to_string(),
        ];
        let updated = set_all_resource_packs_enabled(options, &packs).unwrap();
        assert!(updated.contains("resourcePacks:[\"vanilla\",\"file/new.zip\",\"file/old.zip\"]"));
        assert!(updated.contains("incompatibleResourcePacks:[]"));
        assert!(updated.contains("sound:1.0"));
        assert!(updated.contains("gamma:1.0"));
    }

    #[test]
    fn adds_resource_pack_options_when_missing() {
        let updated =
            set_all_resource_packs_enabled("sound:1.0", &["vanilla".to_string()]).unwrap();
        assert!(updated.contains("resourcePacks:[\"vanilla\"]"));
        assert!(updated.contains("incompatibleResourcePacks:[]"));
    }

    #[test]
    fn modpack_progress_is_continuous_across_stage_boundaries() {
        let existing_pack = [
            ("modpack-check", 0, 1),
            ("modpack-verify", 0, 100),
            ("modpack-verify", 100, 100),
            ("modpack-done", 1, 1),
        ];
        let fresh_install = [
            ("modpack-check", 0, 1),
            ("modpack-zip-download", 0, 100),
            ("modpack-zip-download", 100, 100),
            ("modpack-resolve", 0, 100),
            ("modpack-resolve", 100, 100),
            ("modpack-download", 0, 100),
            ("modpack-download", 100, 100),
            ("modpack-extract", 0, 100),
            ("modpack-extract", 100, 100),
            ("modpack-apply", 0, 100),
            ("modpack-apply", 100, 100),
            ("modpack-final-verify", 0, 100),
            ("modpack-final-verify", 100, 100),
            ("modpack-done", 1, 1),
        ];
        let incremental_update = [
            ("modpack-check", 0, 1),
            ("modpack-delta-index", 0, 1),
            ("modpack-delta-index", 1, 1),
            ("modpack-resolve", 0, 100),
            ("modpack-resolve", 100, 100),
            ("modpack-download", 0, 100),
            ("modpack-download", 100, 100),
            ("modpack-delta-download", 0, 100),
            ("modpack-delta-download", 100, 100),
            ("modpack-apply", 0, 100),
            ("modpack-apply", 100, 100),
            ("modpack-final-verify", 0, 100),
            ("modpack-final-verify", 100, 100),
            ("modpack-done", 1, 1),
        ];
        for checkpoints in [
            &existing_pack[..],
            &fresh_install[..],
            &incremental_update[..],
        ] {
            let values: Vec<u64> = checkpoints
                .iter()
                .map(|(phase, done, total)| pack_progress_percent(phase, *done, *total))
                .collect();
            assert!(
                values.windows(2).all(|pair| pair[0] <= pair[1]),
                "progress moved backwards: {values:?}"
            );
            assert_eq!(values.last(), Some(&100));
        }
    }
}
