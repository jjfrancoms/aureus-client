//! Discord Rich Presence por IPC local, sin dependencias externas.
//!
//! Discord expone un socket local (`discord-ipc-N`): una tubería con nombre en
//! Windows y un socket Unix en macOS/Linux. Cada mensaje es
//! `[opcode u32 LE][longitud u32 LE][JSON]`. La actividad dura mientras la
//! conexión siga abierta, así que se mantiene en un hilo propio hasta que
//! Minecraft se cierra.
//!
//! Requiere el ID de una aplicación de Discord, definido al compilar con
//! `AUREUS_DISCORD_CLIENT_ID`. Está desactivado por defecto.

use crate::professional::data_root;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc,
};

const CLIENT_ID: Option<&str> = option_env!("AUREUS_DISCORD_CLIENT_ID");
const MAX_FRAME: u32 = 64 * 1024;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiscordSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub show_server: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordStatus {
    pub available: bool,
    pub enabled: bool,
    pub show_server: bool,
}

pub struct PresenceInfo {
    pub version: String,
    pub mode: Option<String>,
    pub server: Option<String>,
    pub started_at: u64,
}

fn settings_path() -> Result<PathBuf, String> {
    Ok(data_root()?.join("discord.json"))
}

pub fn settings() -> DiscordSettings {
    settings_path()
        .ok()
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn valid_client_id(value: &str) -> bool {
    (17..=20).contains(&value.len()) && value.chars().all(|c| c.is_ascii_digit())
}

fn client_id() -> Option<&'static str> {
    CLIENT_ID.filter(|value| valid_client_id(value))
}

#[tauri::command]
pub fn discord_status() -> DiscordStatus {
    let current = settings();
    DiscordStatus {
        available: client_id().is_some(),
        enabled: current.enabled,
        show_server: current.show_server,
    }
}

#[tauri::command]
pub fn save_discord_settings(enabled: bool, show_server: bool) -> Result<DiscordStatus, String> {
    let value = DiscordSettings {
        enabled,
        show_server,
    };
    fs::write(
        settings_path()?,
        serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(discord_status())
}

pub fn frame(opcode: u32, payload: &serde_json::Value) -> Vec<u8> {
    let body = payload.to_string().into_bytes();
    let mut output = Vec::with_capacity(body.len() + 8);
    output.extend_from_slice(&opcode.to_le_bytes());
    output.extend_from_slice(&(body.len() as u32).to_le_bytes());
    output.extend(body);
    output
}

fn read_frame<R: Read + ?Sized>(reader: &mut R) -> Result<(u32, serde_json::Value), String> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header).map_err(|e| e.to_string())?;
    let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    if length > MAX_FRAME {
        return Err("Respuesta de Discord demasiado grande".into());
    }
    let mut body = vec![0u8; length as usize];
    reader.read_exact(&mut body).map_err(|e| e.to_string())?;
    Ok((opcode, serde_json::from_slice(&body).unwrap_or_default()))
}

pub fn activity_payload(info: &PresenceInfo, show_server: bool, pid: u32) -> serde_json::Value {
    let details = match &info.mode {
        Some(mode) => format!("Minecraft {} · {mode}", info.version),
        None => format!("Minecraft {}", info.version),
    };
    let state = match (&info.server, show_server) {
        (Some(server), true) => format!("En {server}"),
        (Some(_), false) => "En un servidor".to_string(),
        (None, _) => "Jugando con Aureus".to_string(),
    };
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": {
                "details": details,
                "state": state,
                "timestamps": { "start": info.started_at },
                "instance": false
            }
        },
        "nonce": format!("aureus-{}-{}", pid, info.started_at)
    })
}

trait IpcStream: Read + Write + Send {}
impl<T: Read + Write + Send> IpcStream for T {}

fn socket_candidates() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        (0..10)
            .map(|index| PathBuf::from(format!(r"\\?\pipe\discord-ipc-{index}")))
            .collect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut bases: Vec<PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
            .iter()
            .filter_map(|name| std::env::var_os(name).map(PathBuf::from))
            .collect();
        bases.push(PathBuf::from("/tmp"));
        let mut output = Vec::new();
        for base in bases {
            for prefix in ["", "app/com.discordapp.Discord/", "snap.discord/"] {
                for index in 0..10 {
                    output.push(base.join(format!("{prefix}discord-ipc-{index}")));
                }
            }
        }
        output
    }
}

fn connect() -> Option<Box<dyn IpcStream>> {
    for path in socket_candidates() {
        #[cfg(target_os = "windows")]
        {
            if let Ok(pipe) = fs::OpenOptions::new().read(true).write(true).open(&path) {
                return Some(Box::new(pipe));
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Ok(stream) = std::os::unix::net::UnixStream::connect(&path) {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                return Some(Box::new(stream));
            }
        }
    }
    None
}

fn announce(stream: &mut dyn IpcStream, client_id: &str, activity: &serde_json::Value) -> Result<(), String> {
    stream
        .write_all(&frame(0, &json!({ "v": 1, "client_id": client_id })))
        .map_err(|e| e.to_string())?;
    let (opcode, ready) = read_frame(stream)?;
    if opcode != 1 || ready["evt"] != "READY" {
        return Err("Discord rechazó la conexión".into());
    }
    stream
        .write_all(&frame(1, activity))
        .map_err(|e| e.to_string())?;
    let _ = read_frame(stream);
    Ok(())
}

/// Presencia activa; al soltarla se cierra la conexión y Discord la borra.
pub struct Presence {
    stop: mpsc::Sender<()>,
}

impl Drop for Presence {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

/// Inicia la presencia si el usuario la activó y Discord está abierto.
/// Nunca bloquea ni falla el inicio de Minecraft.
pub fn start(info: PresenceInfo) -> Option<Presence> {
    let current = settings();
    let client_id = client_id()?;
    if !current.enabled {
        return None;
    }
    let (stop, stopped) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let Some(mut stream) = connect() else { return };
        let activity = activity_payload(&info, current.show_server, std::process::id());
        if announce(stream.as_mut(), client_id, &activity).is_ok() {
            let _ = stopped.recv();
        }
    });
    Some(Presence { stop })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(server: Option<&str>) -> PresenceInfo {
        PresenceInfo {
            version: "1.21.11".into(),
            mode: Some("Bedwars".into()),
            server: server.map(str::to_string),
            started_at: 1_765_000_000,
        }
    }

    #[test]
    fn frames_use_little_endian_header() {
        let bytes = frame(1, &json!({"a": 1}));
        assert_eq!(&bytes[..4], &1u32.to_le_bytes());
        assert_eq!(&bytes[4..8], &7u32.to_le_bytes());
        let (opcode, body) = read_frame(&mut bytes.as_slice()).unwrap();
        assert_eq!(opcode, 1);
        assert_eq!(body["a"], 1);
    }

    #[test]
    fn server_address_is_hidden_unless_allowed() {
        let hidden = activity_payload(&info(Some("play.example.org")), false, 7);
        assert_eq!(hidden["args"]["activity"]["state"], "En un servidor");
        assert!(!hidden.to_string().contains("play.example.org"));
        let shown = activity_payload(&info(Some("play.example.org")), true, 7);
        assert_eq!(shown["args"]["activity"]["state"], "En play.example.org");
        assert_eq!(shown["args"]["activity"]["details"], "Minecraft 1.21.11 · Bedwars");
        assert_eq!(shown["args"]["pid"], 7);
    }

    #[test]
    fn client_ids_must_be_discord_snowflakes() {
        assert!(valid_client_id("123456789012345678"));
        assert!(!valid_client_id(""));
        assert!(!valid_client_id("abc"));
        assert!(!valid_client_id("1234567890123456789012"));
    }

    #[cfg(unix)]
    #[test]
    fn announce_speaks_the_ipc_protocol() {
        use std::os::unix::net::{UnixListener, UnixStream};
        let path = std::env::temp_dir().join(format!("aureus-discord-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let fake = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (opcode, hello) = read_frame(&mut stream).unwrap();
            assert_eq!(opcode, 0);
            assert_eq!(hello["client_id"], "123456789012345678");
            stream.write_all(&frame(1, &json!({"cmd": "DISPATCH", "evt": "READY"}))).unwrap();
            let (opcode, activity) = read_frame(&mut stream).unwrap();
            stream.write_all(&frame(1, &json!({"cmd": "SET_ACTIVITY"}))).unwrap();
            (opcode, activity)
        });
        let mut client = UnixStream::connect(&path).unwrap();
        let payload = activity_payload(&info(None), false, 1);
        announce(&mut client, "123456789012345678", &payload).unwrap();
        let (opcode, activity) = fake.join().unwrap();
        assert_eq!(opcode, 1);
        assert_eq!(activity["cmd"], "SET_ACTIVITY");
        fs::remove_file(path).unwrap();
    }
}
