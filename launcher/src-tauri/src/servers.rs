//! Lista de servidores con ping (Server List Ping) y entrada directa.

use crate::professional::data_root;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_SERVERS: usize = 100;
const MAX_STATUS_BYTES: usize = 256 * 1024;
const TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedServer {
    pub id: String,
    pub name: String,
    pub address: String,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub online: bool,
    pub latency_ms: Option<u64>,
    pub version: String,
    pub players_online: i64,
    pub players_max: i64,
    pub motd: String,
    pub favicon: Option<String>,
    pub error: Option<String>,
}

/// Dirección validada: `host`, `host:puerto` o `[ipv6]:puerto`.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct ServerAddress {
    pub host: String,
    pub port: u16,
}

impl ServerAddress {
    pub fn parse(input: &str) -> Result<Self, String> {
        let input = input.trim();
        let invalid = || format!("Dirección de servidor no válida: {input}");
        if input.is_empty() || input.len() > 260 {
            return Err(invalid());
        }
        let (host, port) = if let Some(rest) = input.strip_prefix('[') {
            let (host, after) = rest.split_once(']').ok_or_else(invalid)?;
            if host.is_empty() || !host.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
                return Err(invalid());
            }
            let port = match after.strip_prefix(':') {
                Some(port) => port,
                None if after.is_empty() => "25565",
                None => return Err(invalid()),
            };
            (host.to_string(), port)
        } else {
            let (host, port) = match input.rsplit_once(':') {
                Some((host, port)) => (host, port),
                None => (input, "25565"),
            };
            let label_ok = |label: &str| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            };
            if host.len() > 253 || !host.split('.').all(label_ok) {
                return Err(invalid());
            }
            // Se respetan las mayúsculas: Aternos, por ejemplo, solo acepta el
            // nombre tal cual. Las comparaciones se hacen sin distinguirlas.
            (host.to_string(), port)
        };
        let port: u16 = port.parse().map_err(|_| invalid())?;
        if port == 0 {
            return Err(invalid());
        }
        Ok(Self { host, port })
    }

    /// Forma que acepta `--quickPlayMultiplayer`.
    pub fn display(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else if self.port == 25565 {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn servers_file() -> Result<std::path::PathBuf, String> {
    Ok(data_root()?.join("servers.json"))
}

fn read_servers() -> Result<Vec<SavedServer>, String> {
    let path = servers_file()?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn write_servers(servers: &[SavedServer]) -> Result<(), String> {
    let path = servers_file()?;
    let temporary = path.with_extension("json.tmp");
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(servers).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    fs::rename(temporary, path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_servers() -> Result<Vec<SavedServer>, String> {
    read_servers()
}

#[tauri::command]
pub fn save_server(name: String, address: String) -> Result<SavedServer, String> {
    let address = ServerAddress::parse(&address)?.display();
    let name = name.trim();
    let name = if name.is_empty() { address.as_str() } else { name };
    if name.chars().count() > 48 || name.chars().any(char::is_control) {
        return Err("El nombre del servidor debe tener hasta 48 caracteres".into());
    }
    let mut servers = read_servers()?;
    if servers.iter().any(|server| server.address.eq_ignore_ascii_case(&address)) {
        return Err("Ese servidor ya está en la lista".into());
    }
    if servers.len() >= MAX_SERVERS {
        return Err(format!("La lista admite hasta {MAX_SERVERS} servidores"));
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let id = format!("{:x}", Sha256::digest(format!("{address}-{nonce}")))[..16].to_string();
    let server = SavedServer {
        id,
        name: name.to_string(),
        address,
    };
    servers.push(server.clone());
    write_servers(&servers)?;
    Ok(server)
}

#[tauri::command]
pub fn remove_server(id: String) -> Result<(), String> {
    let mut servers = read_servers()?;
    let before = servers.len();
    servers.retain(|server| server.id != id);
    if servers.len() == before {
        return Err("Ese servidor no está en la lista".into());
    }
    write_servers(&servers)
}

fn write_varint(buffer: &mut Vec<u8>, value: i32) {
    let mut value = value as u32;
    loop {
        if value & !0x7F == 0 {
            buffer.push(value as u8);
            return;
        }
        buffer.push(((value & 0x7F) | 0x80) as u8);
        value >>= 7;
    }
}

fn read_varint(reader: &mut impl Read) -> Result<i32, String> {
    let mut result: u32 = 0;
    for position in 0..5 {
        let mut byte = [0u8; 1];
        reader.read_exact(&mut byte).map_err(|e| e.to_string())?;
        result |= ((byte[0] & 0x7F) as u32) << (7 * position);
        if byte[0] & 0x80 == 0 {
            return Ok(result as i32);
        }
    }
    Err("Respuesta del servidor no válida".into())
}

fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    let mut payload = Vec::new();
    write_varint(&mut payload, id);
    payload.extend_from_slice(body);
    let mut framed = Vec::new();
    write_varint(&mut framed, payload.len() as i32);
    framed.extend(payload);
    framed
}

fn handshake(address: &ServerAddress) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, -1);
    write_varint(&mut body, address.host.len() as i32);
    body.extend_from_slice(address.host.as_bytes());
    body.extend_from_slice(&address.port.to_be_bytes());
    write_varint(&mut body, 1);
    packet(0, &body)
}

/// Convierte el MOTD (texto o componente de chat) en texto plano.
pub fn motd_text(value: &serde_json::Value) -> String {
    fn walk(value: &serde_json::Value, output: &mut String) {
        match value {
            serde_json::Value::String(text) => output.push_str(text),
            serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, output)),
            serde_json::Value::Object(map) => {
                if let Some(text) = map.get("text") {
                    walk(text, output);
                }
                if let Some(extra) = map.get("extra") {
                    walk(extra, output);
                }
            }
            _ => {}
        }
    }
    let mut raw = String::new();
    walk(value, &mut raw);
    let mut output = String::new();
    let mut characters = raw.chars();
    while let Some(character) = characters.next() {
        if character == '§' {
            characters.next();
        } else if !character.is_control() || character == '\n' {
            output.push(character);
        }
    }
    output.trim().chars().take(200).collect()
}

pub fn parse_status(json: &serde_json::Value, latency_ms: Option<u64>) -> ServerStatus {
    let favicon = json["favicon"]
        .as_str()
        .filter(|value| value.starts_with("data:image/png;base64,") && value.len() < 120_000)
        .map(str::to_string);
    ServerStatus {
        online: true,
        latency_ms,
        version: json["version"]["name"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(64)
            .collect(),
        players_online: json["players"]["online"].as_i64().unwrap_or(0),
        players_max: json["players"]["max"].as_i64().unwrap_or(0),
        motd: motd_text(&json["description"]),
        favicon,
        error: None,
    }
}

fn ping_blocking(address: ServerAddress) -> Result<ServerStatus, String> {
    let target = (address.host.as_str(), address.port)
        .to_socket_addrs()
        .map_err(|_| "No se pudo resolver la dirección".to_string())?
        .next()
        .ok_or("No se pudo resolver la dirección")?;
    let mut stream = TcpStream::connect_timeout(&target, TIMEOUT)
        .map_err(|_| "El servidor no respondió".to_string())?;
    stream.set_read_timeout(Some(TIMEOUT)).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(|e| e.to_string())?;
    stream.write_all(&handshake(&address)).map_err(|e| e.to_string())?;
    stream.write_all(&packet(0, &[])).map_err(|e| e.to_string())?;
    let length = read_varint(&mut stream)?;
    if length <= 0 || length as usize > MAX_STATUS_BYTES {
        return Err("Respuesta del servidor demasiado grande o vacía".into());
    }
    let mut body = vec![0u8; length as usize];
    stream.read_exact(&mut body).map_err(|e| e.to_string())?;
    let mut cursor = body.as_slice();
    if read_varint(&mut cursor)? != 0 {
        return Err("Respuesta del servidor no válida".into());
    }
    let text_length = read_varint(&mut cursor)?;
    if text_length < 0 || text_length as usize > cursor.len() {
        return Err("Respuesta del servidor no válida".into());
    }
    let json: serde_json::Value = serde_json::from_slice(&cursor[..text_length as usize])
        .map_err(|_| "El servidor envió un estado ilegible".to_string())?;
    let started = Instant::now();
    let latency = stream
        .write_all(&packet(1, &42i64.to_be_bytes()))
        .ok()
        .and_then(|_| read_varint(&mut stream).ok())
        .and_then(|pong_length| {
            let mut pong = vec![0u8; pong_length.clamp(0, 16) as usize];
            stream.read_exact(&mut pong).ok()
        })
        .map(|_| started.elapsed().as_millis() as u64);
    Ok(parse_status(&json, latency))
}

/// Minecraft busca primero un registro SRV `_minecraft._tcp.<host>` cuando
/// la dirección no lleva puerto: así funcionan Aternos y muchos hosts, que
/// usan otro puerto distinto de 25565. Devuelve el host y puerto reales.
async fn resolve_srv(host: &str) -> Option<ServerAddress> {
    if host == "localhost" || host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    let (config, mut options) = hickory_resolver::system_conf::read_system_conf().ok()?;
    options.timeout = Duration::from_secs(3);
    options.attempts = 1;
    let resolver = hickory_resolver::TokioAsyncResolver::tokio(config, options);
    let lookup = resolver
        .srv_lookup(format!("_minecraft._tcp.{host}."))
        .await
        .ok()?;
    let record = lookup.iter().min_by_key(|record| record.priority())?;
    let mut resolved = srv_target(&record.target().to_utf8(), record.port())?;
    if resolved.host.eq_ignore_ascii_case(host) {
        resolved.host = host.to_string();
    }
    Some(resolved)
}

fn srv_target(target: &str, port: u16) -> Option<ServerAddress> {
    let host = target.trim_end_matches('.');
    if host.is_empty() || port == 0 {
        return None;
    }
    let mut address = ServerAddress::parse(&format!("{host}:{port}")).ok()?;
    // Se conserva tal cual: algunos hosts (Aternos) distinguen mayúsculas.
    address.host = host.to_string();
    Some(address)
}


#[tauri::command]
pub async fn ping_server(address: String) -> Result<ServerStatus, String> {
    let explicit_port = address.trim().contains(':');
    let mut address = ServerAddress::parse(&address)?;
    if !explicit_port {
        if let Some(resolved) = resolve_srv(&address.host).await {
            address = resolved;
        }
    }
    let result = tauri::async_runtime::spawn_blocking(move || ping_blocking(address))
        .await
        .map_err(|e| e.to_string())?;
    Ok(result.unwrap_or_else(|error| ServerStatus {
        error: Some(error),
        ..ServerStatus::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_validated_and_normalized() {
        assert_eq!(
            ServerAddress::parse("Mc.Hypixel.net").unwrap(),
            ServerAddress { host: "Mc.Hypixel.net".into(), port: 25565 }
        );
        assert_eq!(ServerAddress::parse("play.example.org:25570").unwrap().port, 25570);
        assert_eq!(ServerAddress::parse("[::1]:25566").unwrap().display(), "[::1]:25566");
        assert_eq!(ServerAddress::parse("127.0.0.1").unwrap().display(), "127.0.0.1");
        for bad in [
            "",
            "--server evil",
            "host:0",
            "host:70000",
            "a b.com",
            "-bad.com",
            "exa_mple.com",
            "[::1",
            "host:25565:1",
            "javascript:alert(1)",
        ] {
            assert!(ServerAddress::parse(bad).is_err(), "{bad} debía rechazarse");
        }
    }

    #[test]
    fn varints_round_trip() {
        for value in [0, 1, 127, 128, 25565, 2_097_151, -1] {
            let mut buffer = Vec::new();
            write_varint(&mut buffer, value);
            assert_eq!(read_varint(&mut buffer.as_slice()).unwrap(), value);
        }
    }

    #[test]
    fn srv_targets_become_addresses() {
        let address = srv_target("vanilland2.aternos.me.", 37425).unwrap();
        assert_eq!(address.host, "vanilland2.aternos.me");
        assert_eq!(address.port, 37425);
        assert!(srv_target(".", 25565).is_none());
        assert_eq!(srv_target("Vanilland2.aternos.me.", 37425).unwrap().host, "Vanilland2.aternos.me");
        assert!(srv_target("play.example.org", 0).is_none());
    }

    #[test]
    fn handshake_matches_the_protocol_layout() {
        let address = ServerAddress::parse("localhost").unwrap();
        let bytes = handshake(&address);
        // longitud, id 0x00, protocolo -1 (5 bytes), host, puerto, estado 1
        assert_eq!(bytes[0] as usize, bytes.len() - 1);
        assert_eq!(bytes[1], 0x00);
        assert_eq!(&bytes[2..7], &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
        assert_eq!(bytes[7] as usize, "localhost".len());
        assert_eq!(&bytes[8..17], b"localhost");
        assert_eq!(&bytes[17..19], &25565u16.to_be_bytes());
        assert_eq!(bytes[19], 1);
    }

    #[test]
    fn status_parsing_flattens_the_motd() {
        let json = serde_json::json!({
            "version": {"name": "1.21.11", "protocol": 774},
            "players": {"online": 12, "max": 200},
            "description": {"text": "§aBienvenido ", "extra": [{"text": "a Aureus"}, "§l!"]},
            "favicon": "data:image/png;base64,AAAA"
        });
        let status = parse_status(&json, Some(31));
        assert!(status.online);
        assert_eq!(status.motd, "Bienvenido a Aureus!");
        assert_eq!(status.players_online, 12);
        assert_eq!(status.latency_ms, Some(31));
        assert!(status.favicon.is_some());
        let unsafe_icon = serde_json::json!({"favicon": "javascript:alert(1)"});
        assert!(parse_status(&unsafe_icon, None).favicon.is_none());
    }

    #[test]
    fn ping_reads_a_local_status_response() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _handshake_length = read_varint(&mut stream).unwrap();
            let mut handshake = vec![0u8; _handshake_length as usize];
            stream.read_exact(&mut handshake).unwrap();
            let request_length = read_varint(&mut stream).unwrap();
            let mut request = vec![0u8; request_length as usize];
            stream.read_exact(&mut request).unwrap();
            let json = br#"{"version":{"name":"1.21.11"},"players":{"online":3,"max":20},"description":"Hola"}"#;
            let mut body = Vec::new();
            write_varint(&mut body, json.len() as i32);
            body.extend_from_slice(json);
            stream.write_all(&packet(0, &body)).unwrap();
            let ping_length = read_varint(&mut stream).unwrap();
            let mut ping = vec![0u8; ping_length as usize];
            stream.read_exact(&mut ping).unwrap();
            stream.write_all(&packet(1, &ping[1..])).unwrap();
        });
        let status = ping_blocking(ServerAddress::parse(&format!("127.0.0.1:{port}")).unwrap()).unwrap();
        server.join().unwrap();
        assert!(status.online);
        assert_eq!(status.motd, "Hola");
        assert_eq!(status.players_online, 3);
        assert!(status.latency_ms.is_some());
    }
}
