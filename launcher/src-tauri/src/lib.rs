#![recursion_limit = "256"]

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::{distr::Alphanumeric, Rng};
use serde::Deserialize;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::fs::File;
use std::io::{Read, Write};
use std::net::TcpListener;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager, State};
pub mod benchmarks;
pub mod content;
pub mod discord;
pub mod java_settings;
pub mod logs;
pub mod modes;
pub mod network;
pub mod owner;
pub mod professional;
pub mod servers;
pub mod version_manager;

const CLIENT_ID: &str = "c7d2ee0d-7dda-4de0-8e45-198e287ddc8b";
const MINECRAFT_VERSION: &str = "1.21.11";
const MOD_FILE_NAME: &str = "aureus-client-minecraft-1.21.11.jar";
const MOD_BYTES: &[u8] = include_bytes!("../../../outputs/aureus-client-minecraft-1.21.11.jar");
const FABRIC_API_FILE_NAME: &str = "fabric-api-0.141.6+1.21.11.jar";
const FABRIC_INSTALLER_BYTES: &[u8] = include_bytes!("../../../outputs/fabric-installer-1.1.2.jar");
const FABRIC_PROFILE: &str = "fabric-loader-0.19.3-1.21.11";
const DEFAULT_RESOURCE_PACK_NAME: &str = "better-default-1.21.11.zip";
const DEFAULT_RESOURCE_PACK_BYTES: &[u8] =
    include_bytes!("../resources/better-default-1.21.11.zip");

#[cfg(target_os = "windows")]
fn hidden_windows_command(program: &str) -> std::process::Command {
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let mut command = std::process::Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

struct PendingLogin {
    receiver: mpsc::Receiver<Result<String, String>>,
    verifier: String,
    redirect_uri: String,
}

struct AuthState {
    pending: Mutex<Option<PendingLogin>>,
    access_token: Mutex<Option<String>>,
    refresh_token: Mutex<Option<String>>,
    minecraft_session: Mutex<Option<MinecraftSession>>,
}

#[derive(Default)]
struct RuntimeState {
    cancel_requested: AtomicBool,
    game_pid: Mutex<Option<u32>>,
    started_at: Mutex<Option<u64>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeStatus {
    running: bool,
    pid: Option<u32>,
    started_at: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftVersionEntry {
    id: String,
    version_type: String,
    release_time: String,
    installed: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectedVersionStatus {
    version: String,
    prepared: bool,
    mode: String,
    mod_count: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstanceDescriptor {
    version: String,
    version_json: PathBuf,
    client_jar: PathBuf,
    asset_index: String,
    game_directory: PathBuf,
    state: String,
    loader_version: Option<String>,
    java_path: Option<PathBuf>,
}

#[derive(Deserialize)]
struct MojangManifest {
    versions: Vec<MojangVersion>,
}

#[derive(Deserialize)]
struct MojangVersion {
    id: String,
    #[serde(rename = "type")]
    version_type: String,
    #[serde(rename = "releaseTime")]
    release_time: String,
}

#[derive(Serialize, Deserialize)]
struct StoredSession {
    username: String,
    uuid: String,
    access_token: String,
    expires_at: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredAccountSummary {
    username: String,
    uuid: String,
    active: bool,
}

fn session_keyring() -> Result<keyring::Entry, String> {
    keyring::Entry::new("Aureus Launcher", "minecraft-session").map_err(|error| error.to_string())
}

fn load_stored_session() -> Option<MinecraftSession> {
    let secret = session_keyring().ok()?.get_password().ok()?;
    let stored: StoredSession = serde_json::from_str(&secret).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    if stored.expires_at <= now {
        return None;
    }
    Some(MinecraftSession {
        username: stored.username,
        uuid: stored.uuid,
        _access_token: stored.access_token,
    })
}

fn save_stored_session(session: &MinecraftSession, expires_in: u64) -> Result<(), String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    let stored = StoredSession {
        username: session.username.clone(),
        uuid: session.uuid.clone(),
        access_token: session._access_token.clone(),
        expires_at: now + expires_in.saturating_sub(60),
    };
    let secret = serde_json::to_string(&stored).map_err(|error| error.to_string())?;
    session_keyring()?
        .set_password(&secret)
        .map_err(|error| error.to_string())?;
    keyring::Entry::new("Aureus Launcher Account", &session.uuid)
        .map_err(|error| error.to_string())?
        .set_password(&secret)
        .map_err(|error| error.to_string())?;
    let path = aureus_data_directory()?.join("accounts.json");
    let mut accounts: Vec<StoredAccountSummary> = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    for account in &mut accounts {
        account.active = false;
    }
    if let Some(account) = accounts
        .iter_mut()
        .find(|account| account.uuid == session.uuid)
    {
        account.username = session.username.clone();
        account.active = true;
    } else {
        accounts.push(StoredAccountSummary {
            username: session.username.clone(),
            uuid: session.uuid.clone(),
            active: true,
        });
    }
    fs::write(
        path,
        serde_json::to_vec_pretty(&accounts).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}

fn accounts_path() -> Result<PathBuf, String> {
    Ok(aureus_data_directory()?.join("accounts.json"))
}

fn read_account_summaries() -> Result<Vec<StoredAccountSummary>, String> {
    let path = accounts_path()?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())
}

fn write_account_summaries(accounts: &[StoredAccountSummary]) -> Result<(), String> {
    let path = accounts_path()?;
    let temporary = path.with_extension("json.tmp");
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(accounts).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    replace_file(&temporary, &path)
}

fn account_entry(uuid: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new("Aureus Launcher Account", uuid).map_err(|error| error.to_string())
}

fn refresh_entry(uuid: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new("Aureus Launcher Refresh", uuid).map_err(|error| error.to_string())
}

fn save_refresh_token(uuid: &str, token: &str) -> Result<(), String> {
    refresh_entry(uuid)?
        .set_password(token)
        .map_err(|error| error.to_string())
}

fn load_refresh_token(uuid: &str) -> Option<String> {
    refresh_entry(uuid).ok()?.get_password().ok()
}

fn stored_account_session(uuid: &str) -> Option<StoredSession> {
    let secret = account_entry(uuid).ok()?.get_password().ok()?;
    serde_json::from_str(&secret).ok()
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Un token se renueva si le quedan menos de cinco minutos.
fn session_is_fresh(stored: &StoredSession, now: u64) -> bool {
    stored.expires_at > now + 300
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountView {
    username: String,
    uuid: String,
    active: bool,
    /// Se puede abrir sin pedir la contraseña: token vigente o renovable.
    ready: bool,
}

#[tauri::command]
fn list_minecraft_accounts() -> Result<Vec<AccountView>, String> {
    let now = unix_now();
    Ok(read_account_summaries()?
        .into_iter()
        .map(|account| {
            let fresh = stored_account_session(&account.uuid)
                .map(|stored| session_is_fresh(&stored, now))
                .unwrap_or(false);
            AccountView {
                ready: fresh || load_refresh_token(&account.uuid).is_some(),
                username: account.username,
                uuid: account.uuid,
                active: account.active,
            }
        })
        .collect())
}

async fn refresh_microsoft_token(refresh_token: &str) -> Result<TokenResponse, String> {
    let response = reqwest::Client::new()
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("client_id", CLIENT_ID),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err("Microsoft no renovó la sesión; vuelve a iniciar con Microsoft".into());
    }
    response.json().await.map_err(|error| error.to_string())
}

/// Devuelve una sesión vigente para la cuenta, renovándola con el refresh
/// token guardado si el token de Minecraft expiró o está por expirar.
async fn fresh_account_session(uuid: &str) -> Result<MinecraftSession, String> {
    let now = unix_now();
    if let Some(stored) = stored_account_session(uuid) {
        if session_is_fresh(&stored, now) {
            let session = MinecraftSession {
                username: stored.username,
                uuid: stored.uuid,
                _access_token: stored.access_token,
            };
            save_stored_session(&session, stored.expires_at.saturating_sub(now))?;
            return Ok(session);
        }
    }
    let refresh_token = load_refresh_token(uuid)
        .ok_or("La sesión de esta cuenta expiró; vuelve a iniciar con Microsoft")?;
    let token = refresh_microsoft_token(&refresh_token).await?;
    let (session, expires_in) = minecraft_session_from_microsoft(&token.access_token).await?;
    if session.uuid != uuid {
        return Err("Microsoft devolvió otra cuenta; vuelve a iniciar sesión".into());
    }
    save_stored_session(&session, expires_in)?;
    if let Some(rotated) = token.refresh_token {
        save_refresh_token(uuid, &rotated)?;
    }
    Ok(session)
}

#[tauri::command]
async fn switch_minecraft_account(
    uuid: String,
    auth: State<'_, AuthState>,
) -> Result<MinecraftSession, String> {
    let session = fresh_account_session(&uuid).await?;
    *auth
        .minecraft_session
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")? = Some(session.clone());
    Ok(session)
}

/// Llamado antes de jugar: renueva la cuenta activa si hace falta.
#[tauri::command]
async fn ensure_active_session(
    auth: State<'_, AuthState>,
) -> Result<Option<MinecraftSession>, String> {
    let Some(active) = read_account_summaries()?
        .into_iter()
        .find(|account| account.active)
    else {
        return Ok(auth
            .minecraft_session
            .lock()
            .map_err(|_| "Estado de autenticación bloqueado")?
            .clone());
    };
    let session = fresh_account_session(&active.uuid).await?;
    *auth
        .minecraft_session
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")? = Some(session.clone());
    Ok(Some(session))
}

#[tauri::command]
fn remove_minecraft_account(uuid: String, auth: State<'_, AuthState>) -> Result<String, String> {
    let mut accounts = read_account_summaries()?;
    let removed = accounts
        .iter()
        .find(|account| account.uuid == uuid)
        .cloned()
        .ok_or("Esa cuenta no está guardada")?;
    accounts.retain(|account| account.uuid != uuid);
    write_account_summaries(&accounts)?;
    let _ = account_entry(&uuid)?.delete_credential();
    let _ = refresh_entry(&uuid)?.delete_credential();
    if removed.active {
        let _ = session_keyring()?.delete_credential();
        *auth
            .minecraft_session
            .lock()
            .map_err(|_| "Estado de autenticación bloqueado")? = None;
    }
    Ok(format!("{} se quitó de este equipo", removed.username))
}

/// Lee ancho y alto de la cabecera IHDR de un PNG.
fn png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || !png.starts_with(b"\x89PNG\r\n\x1a\n") || &png[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((width, height))
}

/// Sube la skin a la cuenta activa de Minecraft Java. El cuerpo multipart se
/// arma a mano para no añadir dependencias.
#[tauri::command]
async fn upload_minecraft_skin(
    auth: State<'_, AuthState>,
    png: Vec<u8>,
    slim: bool,
) -> Result<String, String> {
    if png.len() > 1_048_576 {
        return Err("La skin no puede superar 1 MB".into());
    }
    match png_dimensions(&png) {
        Some((64, 64)) | Some((64, 32)) => {}
        Some((width, height)) => {
            return Err(format!(
                "La skin mide {width}×{height}; Minecraft solo acepta 64×64 o 64×32"
            ))
        }
        None => return Err("El archivo no es un PNG válido".into()),
    }
    let active_uuid = read_account_summaries()?
        .into_iter()
        .find(|account| account.active)
        .map(|account| account.uuid);
    let session = if let Some(uuid) = active_uuid {
        Some(fresh_account_session(&uuid).await?)
    } else {
        let stored = auth
            .minecraft_session
            .lock()
            .map_err(|_| "Estado de autenticación bloqueado")?
            .clone();
        stored
    }
    .ok_or("Inicia sesión con Microsoft para subir tu skin")?;
    let boundary: String = rand::rng()
        .sample_iter(&Alphanumeric)
        .take(24)
        .map(char::from)
        .collect();
    let mut body = Vec::with_capacity(png.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n",
            if slim { "slim" } else { "classic" }
        )
        .as_bytes(),
    );
    body.extend_from_slice(&png);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?
        .post("https://api.minecraftservices.com/minecraft/profile/skins")
        .bearer_auth(&session._access_token)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|error| format!("No se pudo conectar con Minecraft: {error}"))?;
    match response.status().as_u16() {
        200..=299 => Ok(format!("Skin aplicada a {}", session.username)),
        400 => Err("Minecraft rechazó la imagen; revisa que sea una skin válida".into()),
        401 | 403 => Err("Tu sesión de Minecraft caducó; vuelve a iniciar sesión".into()),
        429 => Err(
            "Minecraft limita los cambios de skin; espera un minuto y vuelve a intentarlo".into(),
        ),
        status => Err(format!("Minecraft respondió con el error {status}")),
    }
}

/// Descarga la skin que la cuenta tiene puesta en Minecraft (la del perfil
/// de Mojang), para dibujar su cabeza en el avatar. No necesita sesión: el
/// servidor de sesiones de Mojang publica la textura de cualquier perfil.
#[tauri::command]
async fn minecraft_skin_texture(uuid: String) -> Result<Vec<u8>, String> {
    let id: String = uuid.chars().filter(|c| *c != '-').collect();
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("UUID de cuenta no válido".into());
    }
    let client = reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    let profile: serde_json::Value = client
        .get(format!(
            "https://sessionserver.mojang.com/session/minecraft/profile/{id}"
        ))
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .json()
        .await
        .map_err(|error| error.to_string())?;
    let encoded = profile["properties"]
        .as_array()
        .and_then(|properties| {
            properties
                .iter()
                .find(|property| property["name"] == "textures")
        })
        .and_then(|property| property["value"].as_str())
        .ok_or("El perfil no trae texturas")?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| error.to_string())?;
    let textures: serde_json::Value =
        serde_json::from_slice(&decoded).map_err(|error| error.to_string())?;
    let url = textures["textures"]["SKIN"]["url"]
        .as_str()
        .ok_or("La cuenta usa la skin por defecto")?;
    // Solo se acepta el servidor oficial de texturas de Minecraft.
    let path = url
        .strip_prefix("http://textures.minecraft.net/texture/")
        .or_else(|| url.strip_prefix("https://textures.minecraft.net/texture/"))
        .filter(|hash| !hash.is_empty() && hash.chars().all(|c| c.is_ascii_alphanumeric()))
        .ok_or("La skin viene de un servidor no oficial")?;
    let png = client
        .get(format!("https://textures.minecraft.net/texture/{path}"))
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())?;
    if png.len() > 1_048_576 {
        return Err("La skin descargada es demasiado grande".into());
    }
    match png_dimensions(&png) {
        Some((64, 64)) | Some((64, 32)) => Ok(png.to_vec()),
        _ => Err("La skin descargada no es un PNG válido de 64×64 o 64×32".into()),
    }
}

#[tauri::command]
fn logout_minecraft_account(auth: State<'_, AuthState>) -> Result<String, String> {
    *auth
        .minecraft_session
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")? = None;
    let _ = session_keyring()?.delete_credential();
    let path = aureus_data_directory()?.join("accounts.json");
    if let Ok(bytes) = fs::read(&path) {
        if let Ok(mut accounts) = serde_json::from_slice::<Vec<StoredAccountSummary>>(&bytes) {
            for account in &mut accounts {
                account.active = false;
            }
            fs::write(
                path,
                serde_json::to_vec_pretty(&accounts).map_err(|error| error.to_string())?,
            )
            .map_err(|error| error.to_string())?;
        }
    }
    Ok("Sesión cerrada; las otras cuentas permanecen guardadas de forma segura".into())
}

impl Default for AuthState {
    fn default() -> Self {
        Self {
            pending: Mutex::new(None),
            access_token: Mutex::new(None),
            refresh_token: Mutex::new(None),
            minecraft_session: Mutex::new(load_stored_session()),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftSession {
    username: String,
    uuid: String,
    #[serde(skip_serializing)]
    _access_token: String,
}

#[derive(Deserialize)]
struct MinecraftTokenResponse {
    access_token: String,
    #[serde(default = "default_minecraft_token_lifetime")]
    expires_in: u64,
}

fn default_minecraft_token_lifetime() -> u64 {
    86_400
}

#[derive(Deserialize)]
struct MinecraftProfileResponse {
    id: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginStart {
    authorization_url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginResult {
    authenticated: bool,
    expires_in: u64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LauncherStatus {
    client_id: &'static str,
    minecraft_version: String,
    minecraft_directory: Option<String>,
    mod_installed: bool,
    java_available: bool,
    fabric_installed: bool,
    fabric_api_installed: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameInstance {
    id: String,
    name: String,
    minecraft_version: String,
    loader_version: String,
    memory_mb: u32,
    jvm_args: Vec<String>,
    game_directory: String,
    performance_profile: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticsReport {
    operating_system: String,
    architecture: String,
    java_version: String,
    minecraft_directory: String,
    fabric_installed: bool,
    fabric_api_installed: bool,
    aureus_installed: bool,
    latest_log_tail: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchProgress {
    percent: u8,
    stage: &'static str,
    detail: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateStatus {
    current_version: String,
    latest_version: String,
    available: bool,
    release_url: String,
    signed_install_required: bool,
}

#[tauri::command]
async fn check_launcher_update() -> Result<UpdateStatus, String> {
    let response: serde_json::Value = reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?
        .get("https://api.github.com/repos/jjfrancoms/aureus-client/releases/latest")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let latest = response
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("0.3.0")
        .trim_start_matches('v')
        .to_string();
    let current = env!("CARGO_PKG_VERSION").to_string();
    Ok(UpdateStatus {
        available: latest != current,
        current_version: current,
        latest_version: latest,
        release_url: response
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://github.com/jjfrancoms/aureus-client/releases")
            .into(),
        signed_install_required: true,
    })
}

fn emit_launch(
    app: &tauri::AppHandle,
    percent: u8,
    stage: &'static str,
    detail: impl Into<String>,
) {
    let _ = app.emit(
        "launch-progress",
        LaunchProgress {
            percent,
            stage,
            detail: detail.into(),
        },
    );
}

fn ensure_not_cancelled(runtime: &RuntimeState) -> Result<(), String> {
    if runtime.cancel_requested.load(Ordering::SeqCst) {
        Err("Inicio cancelado por el usuario".into())
    } else {
        Ok(())
    }
}

fn aureus_data_directory() -> Result<PathBuf, String> {
    let base = dirs::config_dir().ok_or("No se pudo localizar la carpeta de configuración")?;
    let path = base.join("Aureus Launcher");
    fs::create_dir_all(&path).map_err(|error| error.to_string())?;
    Ok(path)
}

fn instances_path() -> Result<PathBuf, String> {
    Ok(aureus_data_directory()?.join("instances.json"))
}

fn selected_version_path() -> Result<PathBuf, String> {
    Ok(aureus_data_directory()?.join("selected-version.txt"))
}
fn selected_instance_path() -> Result<PathBuf, String> {
    Ok(aureus_data_directory()?.join("selected-instance.txt"))
}

fn valid_local_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && !value.starts_with('.')
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_')
        })
}

fn read_selected_version() -> String {
    selected_version_path()
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| valid_local_identifier(value))
        .unwrap_or_else(|| MINECRAFT_VERSION.into())
}
fn read_selected_instance() -> String {
    selected_instance_path()
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| valid_local_identifier(value))
        .unwrap_or_else(read_selected_version)
}

#[tauri::command]
async fn version_catalog() -> Result<Vec<MinecraftVersionEntry>, String> {
    let manifest: MojangManifest = reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| error.to_string())?
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .json()
        .await
        .map_err(|error| error.to_string())?;
    let minecraft = minecraft_directory();
    Ok(manifest
        .versions
        .into_iter()
        .map(|version| {
            let installed = minecraft
                .as_ref()
                .map(|root| {
                    root.join("versions")
                        .join(&version.id)
                        .join(format!("{}.json", version.id))
                        .exists()
                })
                .unwrap_or(false);
            MinecraftVersionEntry {
                id: version.id,
                version_type: version.version_type,
                release_time: version.release_time,
                installed,
            }
        })
        .collect())
}

#[tauri::command]
fn selected_version() -> String {
    read_selected_version()
}

#[tauri::command]
fn selected_version_status() -> Result<SelectedVersionStatus, String> {
    let version = read_selected_version();
    let path = aureus_data_directory()?
        .join("instances-data")
        .join(read_selected_instance())
        .join("aureus-instance.json");
    if !path.exists() {
        return Ok(SelectedVersionStatus {
            version,
            prepared: false,
            mode: "pending".into(),
            mod_count: 0,
        });
    }
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
    Ok(SelectedVersionStatus {
        version,
        prepared: true,
        mode: if value["state"] == "fabric-ready" {
            "fabric"
        } else {
            "vanilla"
        }
        .into(),
        mod_count: value["modCount"].as_u64().unwrap_or(0) as usize,
    })
}

#[tauri::command]
fn select_version(version: String) -> Result<String, String> {
    if !valid_local_identifier(&version) {
        return Err("Versión de Minecraft no válida".into());
    }
    fs::write(selected_version_path()?, &version).map_err(|error| error.to_string())?;
    fs::write(selected_instance_path()?, &version).map_err(|error| error.to_string())?;
    Ok(version)
}

#[tauri::command]
fn select_managed_instance(id: String) -> Result<String, String> {
    let instance = professional::managed_instances()?
        .into_iter()
        .find(|item| item.id == id)
        .ok_or("No existe esa instancia")?;
    fs::write(selected_instance_path()?, &instance.id).map_err(|error| error.to_string())?;
    fs::write(selected_version_path()?, &instance.minecraft_version)
        .map_err(|error| error.to_string())?;
    Ok(instance.minecraft_version)
}

#[tauri::command]
async fn install_selected_version(
    app: tauri::AppHandle,
    runtime: State<'_, RuntimeState>,
) -> Result<String, String> {
    version_manager::reset_download_metrics();
    runtime.cancel_requested.store(false, Ordering::SeqCst);
    let version = read_selected_version();
    emit_launch(
        &app,
        4,
        "Catálogo",
        format!("Verificando Minecraft {version}"),
    );
    let minecraft =
        minecraft_directory().ok_or("No se pudo localizar la carpeta compartida de Minecraft")?;
    let client = reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?;
    emit_launch(
        &app,
        12,
        "Minecraft",
        "Descargando cliente, librerías y recursos oficiales",
    );
    let installed =
        version_manager::install_official_version(&version, &minecraft, &client).await?;
    ensure_not_cancelled(&runtime)?;
    let instance_dir = aureus_data_directory()?
        .join("instances-data")
        .join(&version);
    if instance_dir.join("aureus-instance.json").exists() {
        emit_launch(
            &app,
            58,
            "Respaldo",
            "Guardando la instalación actual antes de reparar",
        );
        professional::create_instance_backup(version.clone())?;
    }
    fs::write(selected_instance_path()?, &version).map_err(|error| error.to_string())?;
    fs::create_dir_all(instance_dir.join("mods")).map_err(|error| error.to_string())?;
    fs::create_dir_all(instance_dir.join("resourcepacks")).map_err(|error| error.to_string())?;
    emit_launch(
        &app,
        55,
        "Minecraft",
        format!(
            "{} archivos descargados y verificados",
            installed.downloaded_files
        ),
    );
    emit_launch(
        &app,
        62,
        "Instancia",
        "Minecraft Vanilla está listo; comprobando compatibilidad con Fabric",
    );
    let loader = version_manager::compatible_fabric_loader(&version, &client).await?;
    let launch_meta = version_manager::read_launch_metadata(&installed.version_json)?;
    emit_launch(
        &app,
        66,
        "Java",
        format!("Preparando Java {}", launch_meta.java_major),
    );
    let java_path = version_manager::ensure_java_runtime(
        launch_meta.java_major,
        &aureus_data_directory()?.join("runtimes"),
        &client,
    )
    .await?;
    ensure_not_cancelled(&runtime)?;
    let mut state = "vanilla-ready";
    let mut mod_count = 0;
    let mut unavailable: Vec<String> = Vec::new();
    if let Some(loader_version) = &loader {
        emit_launch(
            &app,
            70,
            "Fabric",
            format!("Instalando Fabric Loader {loader_version}"),
        );
        let output = run_fabric_installer(&java_path, &minecraft, &version, loader_version)?;
        if output.status.success() {
            ensure_not_cancelled(&runtime)?;
            emit_launch(
                &app,
                78,
                "Mods",
                "Buscando versiones compatibles y dependencias",
            );
            let resolved = version_manager::resolve_modrinth_mods(
                &version,
                &instance_dir.join("mods"),
                &client,
            )
            .await?;
            mod_count = resolved.0;
            unavailable = resolved.1;
            state = "fabric-ready";
            if version == MINECRAFT_VERSION {
                fs::write(instance_dir.join("mods").join(MOD_FILE_NAME), MOD_BYTES)
                    .map_err(|error| error.to_string())?;
                mod_count += 1;
                ensure_default_resource_pack(&instance_dir)?;
            }
        }
    }
    let descriptor = serde_json::json!({
        "version": version, "versionJson": installed.version_json, "clientJar": installed.client_jar,
        "assetIndex": installed.asset_index_id, "gameDirectory": instance_dir,
        "state": state, "loaderVersion": loader, "javaPath": java_path, "modCount": mod_count, "unavailableMods": unavailable
    });
    fs::write(
        instance_dir.join("aureus-instance.json"),
        serde_json::to_vec_pretty(&descriptor).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    professional::register_prepared_instance(
        &version,
        &version,
        Some(java_path.display().to_string()),
    )?;
    emit_launch(
        &app,
        100,
        "Lista",
        if state == "fabric-ready" {
            format!("Minecraft {version} · Fabric · {mod_count} mods")
        } else {
            format!("Minecraft {version} · Vanilla")
        },
    );
    Ok(if state == "fabric-ready" {
        format!("Minecraft {version} preparado con Fabric y {mod_count} mods compatibles")
    } else {
        format!("Minecraft {version} preparado en modo Vanilla; Fabric no está disponible")
    })
}

fn run_fabric_installer(
    java_path: &Path,
    minecraft: &Path,
    version: &str,
    loader_version: &str,
) -> Result<std::process::Output, String> {
    let installer = std::env::temp_dir().join(format!(
        "aureus-fabric-installer-{}.jar",
        std::process::id()
    ));
    fs::write(&installer, FABRIC_INSTALLER_BYTES).map_err(|error| error.to_string())?;
    let mut command = std::process::Command::new(java_path);
    #[cfg(target_os = "windows")]
    command.creation_flags(0x08000000);
    let output = command
        .arg("-jar")
        .arg(&installer)
        .arg("client")
        .arg("-dir")
        .arg(minecraft)
        .arg("-mcversion")
        .arg(version)
        .arg("-loader")
        .arg(loader_version)
        .output()
        .map_err(|error| format!("No se pudo ejecutar Fabric Installer: {error}"));
    let _ = fs::remove_file(installer);
    output
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NetworkSyncResult {
    instance_id: String,
    name: String,
    address: String,
    minecraft: String,
    downloaded: usize,
    unchanged: usize,
    removed: usize,
    disabled: Vec<String>,
    memory_mb: u32,
    memory_warning: Option<String>,
}

/// Solo una sincronización a la vez: la de segundo plano y la de Jugar
/// escriben en la misma carpeta.
static NETWORK_SYNC_BUSY: AtomicBool = AtomicBool::new(false);

struct NetworkSyncGuard;

impl NetworkSyncGuard {
    fn acquire() -> Result<Self, String> {
        NETWORK_SYNC_BUSY
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| Self)
            .map_err(|_| "Ya se está actualizando un servidor; espera a que termine".to_string())
    }
}

impl Drop for NetworkSyncGuard {
    fn drop(&mut self) {
        NETWORK_SYNC_BUSY.store(false, Ordering::SeqCst);
    }
}

fn emit_sync(
    app: &tauri::AppHandle,
    quiet: bool,
    percent: u8,
    stage: &'static str,
    detail: impl Into<String>,
) {
    let event = if quiet { "network-prefetch" } else { "launch-progress" };
    let _ = app.emit(
        event,
        LaunchProgress {
            percent,
            stage,
            detail: detail.into(),
        },
    );
}

/// Prepara (si hace falta) Minecraft, Java y Fabric para un servidor de la red
/// y deja la carpeta de mods exactamente como la publicó el owner.
#[tauri::command]
async fn sync_network_server(
    app: tauri::AppHandle,
    runtime: State<'_, RuntimeState>,
    id: String,
    quiet: Option<bool>,
) -> Result<NetworkSyncResult, String> {
    // quiet: preparación en segundo plano al abrir el launcher. No muestra
    // el progreso de inicio ni cambia la instancia seleccionada.
    let quiet = quiet.unwrap_or(false);
    let _guard = NetworkSyncGuard::acquire()?;
    runtime.cancel_requested.store(false, Ordering::SeqCst);
    if !quiet {
        version_manager::reset_download_metrics();
    }
    let config = network::NetworkConfig::embedded()?;
    let client = network::http_client(&config)?;
    emit_sync(&app, quiet, 4, "Red", "Comprobando la lista firmada de servidores");
    let loaded = network::load_index(&config, &client).await?;
    let entry = loaded
        .index
        .servers
        .iter()
        .find(|server| server.id == id)
        .cloned()
        .ok_or("Ese servidor ya no está en la red")?;
    let address = servers::ServerAddress::parse(&entry.address)?;
    let manifest = network::load_manifest(&config, &client, &entry).await?;
    let instance_id = network::server_instance_id(&entry.id);
    let instance_dir = professional::instance_root(&instance_id)?;
    fs::create_dir_all(instance_dir.join("mods")).map_err(|error| error.to_string())?;
    let version = manifest.minecraft.clone();
    let loader = manifest.loader.version.clone();
    let descriptor_path = instance_dir.join("aureus-instance.json");
    let current: Option<serde_json::Value> = fs::read(&descriptor_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let base_ready = current.as_ref().is_some_and(|value| {
        value["version"] == version.as_str()
            && value["loaderVersion"] == loader.as_str()
            && value["state"] == "fabric-ready"
            && ["versionJson", "clientJar", "javaPath"].iter().all(|key| {
                value[*key]
                    .as_str()
                    .is_some_and(|path| Path::new(path).exists())
            })
    });
    let mut descriptor = if base_ready {
        current.unwrap_or_default()
    } else {
        if loaded.from_cache {
            return Err("Sin conexión: no se puede preparar este servidor por primera vez".into());
        }
        let minecraft = minecraft_directory()
            .ok_or("No se pudo localizar la carpeta compartida de Minecraft")?;
        let official = reqwest::Client::builder()
            .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| error.to_string())?;
        emit_sync(&app, quiet, 10, "Minecraft", format!("Preparando Minecraft {version}"));
        let installed =
            version_manager::install_official_version(&version, &minecraft, &official).await?;
        ensure_not_cancelled(&runtime)?;
        let launch_meta = version_manager::read_launch_metadata(&installed.version_json)?;
        emit_sync(&app, quiet, 22, "Java", format!("Preparando Java {}", launch_meta.java_major));
        let java_path = version_manager::ensure_java_runtime(
            launch_meta.java_major,
            &aureus_data_directory()?.join("runtimes"),
            &official,
        )
        .await?;
        ensure_not_cancelled(&runtime)?;
        emit_sync(&app, quiet, 28, "Fabric", format!("Instalando Fabric Loader {loader}"));
        let output = run_fabric_installer(&java_path, &minecraft, &version, &loader)?;
        if !output.status.success() {
            return Err(format!(
                "Fabric Loader {loader} no se pudo instalar para Minecraft {version}"
            ));
        }
        serde_json::json!({
            "version": version, "versionJson": installed.version_json, "clientJar": installed.client_jar,
            "assetIndex": installed.asset_index_id, "gameDirectory": instance_dir,
            "state": "fabric-ready", "loaderVersion": loader, "javaPath": java_path
        })
    };
    ensure_not_cancelled(&runtime)?;
    let include_aureus = manifest.include_aureus_mod && version == MINECRAFT_VERSION;
    let aureus_path = instance_dir.join("mods").join(MOD_FILE_NAME);
    if include_aureus {
        fs::write(&aureus_path, MOD_BYTES).map_err(|error| error.to_string())?;
    } else if aureus_path.exists() {
        fs::remove_file(&aureus_path).map_err(|error| error.to_string())?;
    }
    let extra: Vec<&str> = if include_aureus { vec![MOD_FILE_NAME] } else { Vec::new() };
    let previous = network::read_state(&instance_dir);
    let plan = network::plan_sync(&instance_dir, &manifest, &previous, &extra)?;
    let progress_app = app.clone();
    let server_name = entry.name.clone();
    let progress = move |done: usize, total: usize, path: &str| {
        let percent = if total == 0 { 90 } else { 35 + (done * 55 / total) as u8 };
        let detail = if total == 0 {
            format!("{server_name}: archivos verificados")
        } else if path.is_empty() {
            format!("{server_name}: descargando {total} archivos")
        } else {
            format!("{server_name}: {done} de {total} · {path}")
        };
        emit_sync(&progress_app, quiet, percent, "Mods", detail);
    };
    let outcome = network::apply_plan(
        &client,
        &instance_dir,
        &manifest,
        &entry.manifest.sha512,
        plan,
        &runtime.cancel_requested,
        &progress,
    )
    .await?;
    descriptor["modCount"] = serde_json::json!(manifest
        .files
        .iter()
        .filter(|file| file.path.starts_with("mods/"))
        .count()
        + usize::from(include_aureus));
    descriptor["networkServer"] = serde_json::json!(entry.id);
    fs::write(
        &descriptor_path,
        serde_json::to_vec_pretty(&descriptor).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let java_path = descriptor["javaPath"].as_str().map(str::to_string);
    let (memory_mb, memory_warning) = professional::register_named_instance(
        &instance_id,
        &entry.name,
        &version,
        java_path,
        manifest.memory.as_ref(),
    )?;
    if !quiet {
        fs::write(selected_instance_path()?, &instance_id).map_err(|error| error.to_string())?;
        fs::write(selected_version_path()?, &version).map_err(|error| error.to_string())?;
    }
    emit_sync(&app, quiet, 95, "Listo", format!("{} está al día", entry.name));
    Ok(NetworkSyncResult {
        instance_id,
        name: entry.name,
        address: address.display(),
        minecraft: version,
        downloaded: outcome.downloaded,
        unchanged: outcome.unchanged,
        removed: outcome.removed,
        disabled: outcome.disabled,
        memory_mb,
        memory_warning,
    })
}

fn default_instance() -> Result<GameInstance, String> {
    let game_directory = minecraft_directory().ok_or("No se pudo localizar Minecraft")?;
    Ok(GameInstance {
        id: "aureus-1-21-11".into(),
        name: "Aureus 1.21.11".into(),
        minecraft_version: MINECRAFT_VERSION.into(),
        loader_version: "0.19.3".into(),
        memory_mb: 5120,
        jvm_args: vec!["-XX:+UseG1GC".into(), "-XX:+ParallelRefProcEnabled".into()],
        game_directory: game_directory.display().to_string(),
        performance_profile: "CUSTOM".into(),
    })
}

fn read_instances() -> Result<Vec<GameInstance>, String> {
    let path = instances_path()?;
    if !path.exists() {
        let instances = vec![default_instance()?];
        write_instances(&instances)?;
        return Ok(instances);
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let instances: Vec<GameInstance> =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if instances.is_empty() {
        Ok(vec![default_instance()?])
    } else {
        Ok(instances)
    }
}

fn write_instances(instances: &[GameInstance]) -> Result<(), String> {
    let path = instances_path()?;
    let temporary = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(instances).map_err(|error| error.to_string())?;
    fs::write(&temporary, bytes).map_err(|error| error.to_string())?;
    replace_file(&temporary, &path)
}

fn replace_file(source: &Path, destination: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if destination.exists() {
        fs::remove_file(destination).map_err(|error| error.to_string())?;
    }
    fs::rename(source, destination).map_err(|error| error.to_string())
}

#[tauri::command]
fn list_instances() -> Result<Vec<GameInstance>, String> {
    read_instances()
}

#[tauri::command]
fn save_instance(instance: GameInstance) -> Result<GameInstance, String> {
    if instance.name.trim().is_empty() {
        return Err("La instancia necesita un nombre".into());
    }
    if !(2048..=16384).contains(&instance.memory_mb) {
        return Err("La memoria debe estar entre 2 y 16 GB".into());
    }
    if instance.minecraft_version != MINECRAFT_VERSION {
        return Err("Esta versión de Aureus solo admite Minecraft 1.21.11".into());
    }
    let mut instances = read_instances()?;
    if let Some(existing) = instances.iter_mut().find(|item| item.id == instance.id) {
        *existing = instance.clone();
    } else {
        instances.push(instance.clone());
    }
    write_instances(&instances)?;
    Ok(instance)
}

#[tauri::command]
fn collect_diagnostics() -> Result<DiagnosticsReport, String> {
    let minecraft = minecraft_directory().ok_or("No se pudo localizar Minecraft")?;
    let managed_java = version_manager::find_java(&aureus_data_directory()?.join("runtimes"));
    let java_program = managed_java.unwrap_or_else(|| PathBuf::from("java"));
    let java_version = std::process::Command::new(java_program)
        .arg("-version")
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stderr)
                .lines()
                .next()
                .unwrap_or("Java detectado")
                .to_string()
        })
        .unwrap_or_else(|_| "Java no detectado".into());
    let managed_log = aureus_data_directory()?
        .join("logs")
        .join(logs::launcher_log_name(&read_selected_instance()));
    let latest_log = if managed_log.exists() {
        managed_log
    } else {
        minecraft.join("logs").join("latest.log")
    };
    let latest_log_tail = fs::read_to_string(latest_log)
        .ok()
        .map(|text| {
            let lines: Vec<_> = text.lines().rev().take(120).collect();
            lines.into_iter().rev().collect::<Vec<_>>().join("\n")
        })
        .unwrap_or_else(|| "No existe un registro reciente".into());
    Ok(DiagnosticsReport {
        operating_system: std::env::consts::OS.into(),
        architecture: std::env::consts::ARCH.into(),
        java_version,
        minecraft_directory: minecraft.display().to_string(),
        fabric_installed: minecraft
            .join("versions")
            .join(FABRIC_PROFILE)
            .join(format!("{FABRIC_PROFILE}.json"))
            .exists(),
        fabric_api_installed: minecraft.join("mods").join(FABRIC_API_FILE_NAME).exists(),
        aureus_installed: minecraft.join("mods").join(MOD_FILE_NAME).exists(),
        latest_log_tail,
    })
}

fn minecraft_directory() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    #[cfg(target_os = "macos")]
    return Some(home.join("Library/Application Support/minecraft"));
    #[cfg(target_os = "windows")]
    return Some(
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Roaming"))
            .join(".minecraft"),
    );
    #[cfg(target_os = "linux")]
    return Some(home.join(".minecraft"));
}

#[tauri::command]
fn launcher_status() -> LauncherStatus {
    let minecraft = minecraft_directory();
    let version = read_selected_version();
    let instance_root = aureus_data_directory()
        .unwrap_or_else(|_| PathBuf::new())
        .join("instances-data")
        .join(read_selected_instance());
    let descriptor = fs::read(instance_root.join("aureus-instance.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    let fabric_installed = descriptor
        .as_ref()
        .and_then(|value| value["state"].as_str())
        == Some("fabric-ready");
    let mod_installed = fabric_installed
        && fs::read_dir(instance_root.join("mods"))
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .any(|entry| entry.path().extension().and_then(|value| value.to_str()) == Some("jar"));
    let java_available = version_manager::find_java(
        &aureus_data_directory()
            .unwrap_or_else(|_| PathBuf::new())
            .join("runtimes"),
    )
    .is_some()
        || std::process::Command::new("java")
            .arg("-version")
            .output()
            .is_ok();
    let fabric_api_installed = fs::read_dir(instance_root.join("mods"))
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("fabric-api-")
        });

    LauncherStatus {
        client_id: CLIENT_ID,
        minecraft_version: version,
        minecraft_directory: descriptor
            .as_ref()
            .and_then(|value| value["gameDirectory"].as_str())
            .map(str::to_owned)
            .or_else(|| minecraft.map(|path| path.display().to_string())),
        mod_installed,
        java_available,
        fabric_installed,
        fabric_api_installed,
    }
}

fn library_path_from_name(root: &std::path::Path, name: &str) -> Option<PathBuf> {
    let parts: Vec<_> = name.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts
        .get(3)
        .map(|value| format!("-{value}"))
        .unwrap_or_default();
    Some(
        root.join(group)
            .join(artifact)
            .join(version)
            .join(format!("{artifact}-{version}{classifier}.jar")),
    )
}

fn ensure_default_resource_pack(minecraft: &std::path::Path) -> Result<(), String> {
    let resourcepacks = minecraft.join("resourcepacks");
    fs::create_dir_all(&resourcepacks).map_err(|error| error.to_string())?;
    let pack = resourcepacks.join(DEFAULT_RESOURCE_PACK_NAME);
    if pack.exists() || resourcepacks.join(format!("{DEFAULT_RESOURCE_PACK_NAME}.disabled")).exists() {
        // Ya se instaló antes: respeta si el usuario lo desactivó.
        return Ok(());
    }
    fs::write(&pack, DEFAULT_RESOURCE_PACK_BYTES).map_err(|error| error.to_string())?;
    let options_path = minecraft.join("options.txt");
    let contents = fs::read_to_string(&options_path).unwrap_or_default();
    let pack_id = format!("file/{DEFAULT_RESOURCE_PACK_NAME}");
    let mut found = false;
    let mut lines: Vec<String> = contents
        .lines()
        .map(|line| {
            if line.starts_with("resourcePacks:") {
                found = true;
                let mut packs: Vec<String> =
                    serde_json::from_str(line.strip_prefix("resourcePacks:").unwrap_or("[]"))
                        .unwrap_or_default();
                packs.retain(|value| value != &pack_id);
                packs.insert(0, pack_id.clone());
                format!(
                    "resourcePacks:{}",
                    serde_json::to_string(&packs).unwrap_or_else(|_| "[]".into())
                )
            } else {
                line.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(format!(
            "resourcePacks:{}",
            serde_json::to_string(&vec![pack_id]).map_err(|error| error.to_string())?
        ));
    }
    fs::write(options_path, format!("{}\n", lines.join("\n"))).map_err(|error| error.to_string())
}

fn replace_launch_tokens(
    value: &str,
    descriptor: &InstanceDescriptor,
    minecraft: &std::path::Path,
    session: &MinecraftSession,
) -> String {
    let replacements = vec![
        ("${auth_player_name}", session.username.clone()),
        ("${version_name}", descriptor.version.clone()),
        (
            "${game_directory}",
            descriptor.game_directory.to_string_lossy().into_owned(),
        ),
        (
            "${assets_root}",
            minecraft.join("assets").to_string_lossy().into_owned(),
        ),
        ("${assets_index_name}", descriptor.asset_index.clone()),
        ("${auth_uuid}", session.uuid.clone()),
        ("${auth_access_token}", session._access_token.clone()),
        ("${user_type}", "msa".into()),
        ("${version_type}", "release".into()),
        ("${user_properties}", "{}".into()),
        (
            "${auth_session}",
            format!("token:{}:{}", session._access_token, session.uuid),
        ),
        (
            "${game_assets}",
            minecraft
                .join("assets/virtual")
                .join(&descriptor.asset_index)
                .to_string_lossy()
                .into_owned(),
        ),
        ("${clientid}", CLIENT_ID.into()),
        ("${auth_xuid}", String::new()),
        ("${launcher_name}", "Aureus".into()),
        ("${launcher_version}", env!("CARGO_PKG_VERSION").into()),
        (
            "${library_directory}",
            minecraft.join("libraries").to_string_lossy().into_owned(),
        ),
        (
            "${classpath_separator}",
            if cfg!(target_os = "windows") {
                ";".into()
            } else {
                ":".into()
            },
        ),
    ];
    replacements
        .into_iter()
        .fold(value.to_string(), |text, (from, to)| {
            text.replace(from, &to)
        })
}

/// Argumentos para entrar directo a un servidor. Desde 1.20 Minecraft usa
/// `--quickPlayMultiplayer`; las versiones anteriores aceptan `--server`.
fn server_join_arguments(version_json_text: &str, server: &servers::ServerAddress) -> Vec<String> {
    if version_json_text.contains("quickPlayMultiplayer") {
        vec!["--quickPlayMultiplayer".into(), server.display()]
    } else {
        vec![
            "--server".into(),
            server.host.clone(),
            "--port".into(),
            server.port.to_string(),
        ]
    }
}

#[tauri::command]
fn launch_selected_minecraft(
    app: tauri::AppHandle,
    auth: State<'_, AuthState>,
    runtime: State<'_, RuntimeState>,
    server: Option<String>,
) -> Result<String, String> {
    let server = server
        .filter(|value| !value.trim().is_empty())
        .map(|value| servers::ServerAddress::parse(&value))
        .transpose()?;
    let version = read_selected_version();
    let instance_id = read_selected_instance();
    if runtime
        .game_pid
        .lock()
        .map_err(|_| "Estado del proceso bloqueado")?
        .is_some()
    {
        return Err("Minecraft ya está ejecutándose".into());
    }
    let session = auth
        .minecraft_session
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")?
        .clone()
        .ok_or("Inicia sesión con Microsoft desde Cuenta antes de jugar")?;
    let instance_dir = aureus_data_directory()?
        .join("instances-data")
        .join(&instance_id);
    // En los servidores de la red los packs los decide el owner.
    if version == MINECRAFT_VERSION && !network::is_server_instance(&instance_id) {
        ensure_default_resource_pack(&instance_dir)?;
    }
    let descriptor: InstanceDescriptor = serde_json::from_slice(
        &fs::read(instance_dir.join("aureus-instance.json"))
            .map_err(|_| "Prepara esta versión antes de jugar")?,
    )
    .map_err(|error| error.to_string())?;
    let minecraft = minecraft_directory().ok_or("No se pudo localizar Minecraft")?;
    emit_launch(
        &app,
        18,
        "Instancia",
        format!("Cargando {} ({})", version, descriptor.state),
    );
    let base_meta = version_manager::read_launch_metadata(&descriptor.version_json)?;
    let natives = instance_dir.join("natives");
    version_manager::extract_natives(&descriptor.version_json, &minecraft, &natives)?;
    let mut classpath =
        version_manager::classpath(&descriptor.version_json, &minecraft, &descriptor.client_jar)?;
    let mut main_class = base_meta.main_class;
    if descriptor.state == "fabric-ready" {
        if let Some(loader) = &descriptor.loader_version {
            let profile = format!("fabric-loader-{loader}-{version}");
            let profile_json = minecraft
                .join("versions")
                .join(&profile)
                .join(format!("{profile}.json"));
            let value: serde_json::Value = serde_json::from_slice(
                &fs::read(&profile_json).map_err(|_| "El perfil de Fabric está incompleto")?,
            )
            .map_err(|error| error.to_string())?;
            main_class = value
                .get("mainClass")
                .and_then(|item| item.as_str())
                .unwrap_or("net.fabricmc.loader.impl.launch.knot.KnotClient")
                .into();
            for library in value
                .get("libraries")
                .and_then(|item| item.as_array())
                .into_iter()
                .flatten()
            {
                if let Some(name) = library.get("name").and_then(|item| item.as_str()) {
                    if let Some(path) = library_path_from_name(&minecraft.join("libraries"), name) {
                        if path.exists() {
                            classpath.push(path);
                        }
                    }
                }
            }
            let profile_jar = minecraft
                .join("versions")
                .join(&profile)
                .join(format!("{profile}.jar"));
            if profile_jar.exists() {
                classpath.pop();
                classpath.push(profile_jar);
            }
        }
    }
    let java = descriptor
        .java_path
        .clone()
        .ok_or("La instancia no tiene un runtime Java preparado")?;
    let separator = if cfg!(target_os = "windows") {
        ";"
    } else {
        ":"
    };
    let cp = classpath
        .iter()
        .map(|path| path.to_string_lossy())
        .collect::<Vec<_>>()
        .join(separator);
    fs::create_dir_all(&descriptor.game_directory).map_err(|error| error.to_string())?;
    let log_dir = aureus_data_directory()?.join("logs");
    fs::create_dir_all(&log_dir).map_err(|error| error.to_string())?;
    let stdout = File::create(log_dir.join(logs::launcher_log_name(&instance_id)))
        .map_err(|error| error.to_string())?;
    let stderr = stdout.try_clone().map_err(|error| error.to_string())?;
    emit_launch(
        &app,
        70,
        "Java",
        format!("Java {} · preparando proceso", base_meta.java_major),
    );
    let mut command = std::process::Command::new(java);
    #[cfg(target_os = "windows")]
    command.creation_flags(0x08000000);
    let has_version_jvm_args = !base_meta.jvm_args.is_empty();
    let (memory_mb, width, height, custom_jvm) =
        professional::launch_preferences(&instance_id).unwrap_or((5120, 1280, 720, Vec::new()));
    command
        .current_dir(&descriptor.game_directory)
        .arg("-Xms512M")
        .arg(format!("-Xmx{memory_mb}M"));
    for argument in custom_jvm {
        command.arg(argument);
    }
    if cfg!(target_os = "macos") && !has_version_jvm_args {
        command.arg("-XstartOnFirstThread");
    }
    for argument in base_meta.jvm_args {
        if argument == "-cp"
            || argument.contains("${classpath}")
            || argument.contains("${natives_directory}")
            || argument.starts_with("-Djava.library.path")
        {
            continue;
        }
        command.arg(replace_launch_tokens(
            &argument,
            &descriptor,
            &minecraft,
            &session,
        ));
    }
    let supports_resolution =
        main_class.contains("KnotClient") || main_class.contains("client.main.Main");
    command
        .arg(format!("-Djava.library.path={}", natives.display()))
        .arg("-cp")
        .arg(cp)
        .arg(main_class);
    for argument in base_meta.game_args {
        command.arg(replace_launch_tokens(
            &argument,
            &descriptor,
            &minecraft,
            &session,
        ));
    }
    if supports_resolution {
        command.args([
            "--width",
            &width.to_string(),
            "--height",
            &height.to_string(),
        ]);
    }
    if let Some(server) = &server {
        let version_text = fs::read_to_string(&descriptor.version_json).unwrap_or_default();
        command.args(server_join_arguments(&version_text, server));
        emit_launch(&app, 80, "Servidor", format!("Entrando a {}", server.display()));
    }
    let mut child = command
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(|error| format!("No se pudo iniciar Minecraft {version}: {error}"))?;
    let pid = child.id();
    *runtime
        .game_pid
        .lock()
        .map_err(|_| "Estado del proceso bloqueado")? = Some(pid);
    *runtime
        .started_at
        .lock()
        .map_err(|_| "Estado del proceso bloqueado")? = Some(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_secs(),
    );
    emit_launch(
        &app,
        100,
        "Jugando",
        format!("Minecraft {version} iniciado"),
    );
    let presence_info = discord::PresenceInfo {
        version: version.clone(),
        mode: modes::active_mode_label(&instance_id),
        server: server.as_ref().map(|value| value.display()),
        started_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
    };
    let monitor = app.clone();
    let monitored_version = version.clone();
    std::thread::spawn(move || {
        let presence = discord::start(presence_info);
        let message = child
            .wait()
            .map(|status| {
                if status.success() {
                    format!("Minecraft {monitored_version} se cerró correctamente")
                } else {
                    format!("Minecraft {monitored_version} se cerró con error")
                }
            })
            .unwrap_or_else(|error| error.to_string());
        drop(presence);
        if let Ok(mut value) = monitor.state::<RuntimeState>().game_pid.lock() {
            *value = None;
        }
        if let Ok(mut value) = monitor.state::<RuntimeState>().started_at.lock() {
            *value = None;
        }
        let _ = monitor.emit("game-state", message);
    });
    Ok(format!("Minecraft {version} iniciado (PID {pid})"))
}

#[tauri::command]
fn cancel_launch(
    app: tauri::AppHandle,
    runtime: State<'_, RuntimeState>,
) -> Result<String, String> {
    runtime.cancel_requested.store(true, Ordering::SeqCst);
    emit_launch(&app, 0, "Cancelado", "El inicio fue cancelado");
    Ok("Inicio cancelado".into())
}

#[tauri::command]
fn kill_minecraft(runtime: State<'_, RuntimeState>) -> Result<String, String> {
    let pid = runtime
        .game_pid
        .lock()
        .map_err(|_| "Estado del proceso bloqueado")?
        .ok_or("No hay una instancia de Minecraft ejecutándose")?;
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .status();
    #[cfg(not(target_os = "windows"))]
    let status = std::process::Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status();
    match status {
        Ok(value) if value.success() => Ok(format!("Se solicitó cerrar Minecraft (PID {pid})")),
        Ok(value) => Err(format!("El sistema no pudo cerrar Minecraft: {value}")),
        Err(error) => Err(format!("No se pudo cerrar Minecraft: {error}")),
    }
}

#[tauri::command]
fn runtime_status(runtime: State<'_, RuntimeState>) -> Result<RuntimeStatus, String> {
    let stored_pid = runtime
        .game_pid
        .lock()
        .map_err(|_| "Estado del proceso bloqueado")?;
    let pid = *stored_pid;
    let started_at = *runtime
        .started_at
        .lock()
        .map_err(|_| "Estado del proceso bloqueado")?;
    Ok(RuntimeStatus {
        running: pid.is_some(),
        pid,
        started_at,
    })
}

#[tauri::command]
fn begin_microsoft_login(auth: State<'_, AuthState>) -> Result<LoginStart, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let redirect_uri = format!("http://localhost:{port}");
    let verifier: String = rand::rng()
        .sample_iter(&Alphanumeric)
        .take(64)
        .map(char::from)
        .collect();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let request_state: String = rand::rng()
        .sample_iter(&Alphanumeric)
        .take(32)
        .map(char::from)
        .collect();
    let (sender, receiver) = mpsc::channel();
    let expected_state = request_state.clone();

    std::thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
            stream
                .set_read_timeout(Some(Duration::from_secs(180)))
                .map_err(|error| error.to_string())?;
            let mut buffer = [0_u8; 8192];
            let count = stream
                .read(&mut buffer)
                .map_err(|error| error.to_string())?;
            let request = String::from_utf8_lossy(&buffer[..count]);
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .ok_or("Respuesta OAuth no válida")?;
            let callback = url::Url::parse(&format!("http://localhost{path}"))
                .map_err(|error| error.to_string())?;
            let params: std::collections::HashMap<_, _> =
                callback.query_pairs().into_owned().collect();
            if params.get("state") != Some(&expected_state) {
                return Err("El estado OAuth no coincide".into());
            }
            let code = params.get("code").cloned().ok_or_else(|| {
                params
                    .get("error_description")
                    .cloned()
                    .unwrap_or_else(|| "Microsoft no devolvió un código".into())
            })?;
            let body = "<html><body style='font-family:system-ui;background:#0b0e0b;color:#eef5df;padding:48px'><h1>Aureus Launcher</h1><p>Inicio de sesión recibido. Ya puedes cerrar esta pestaña.</p></body></html>";
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
            stream
                .write_all(response.as_bytes())
                .map_err(|error| error.to_string())?;
            Ok(code)
        })();
        let _ = sender.send(result);
    });

    *auth
        .pending
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")? = Some(PendingLogin {
        receiver,
        verifier,
        redirect_uri: redirect_uri.clone(),
    });

    let mut authorize =
        url::Url::parse("https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize")
            .map_err(|error| error.to_string())?;
    authorize
        .query_pairs_mut()
        .append_pair("client_id", CLIENT_ID)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_mode", "query")
        .append_pair("scope", "XboxLive.signin offline_access")
        .append_pair("state", &request_state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(LoginStart {
        authorization_url: authorize.into(),
    })
}

#[tauri::command]
async fn complete_microsoft_login(auth: State<'_, AuthState>) -> Result<LoginResult, String> {
    let pending = auth
        .pending
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")?
        .take()
        .ok_or("No hay un inicio de sesión pendiente")?;
    let PendingLogin {
        receiver,
        verifier,
        redirect_uri,
    } = pending;
    let code = tauri::async_runtime::spawn_blocking(move || {
        receiver.recv_timeout(Duration::from_secs(180))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|_| "Se agotó el tiempo de inicio de sesión")??;
    let response = reqwest::Client::new()
        .post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token")
        .form(&[
            ("client_id", CLIENT_ID),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
        ])
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "Microsoft rechazó el token: {}",
            response.text().await.unwrap_or_default()
        ));
    }
    let token: TokenResponse = response.json().await.map_err(|error| error.to_string())?;
    *auth
        .refresh_token
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")? = token.refresh_token.clone();
    *auth
        .access_token
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")? = Some(token.access_token);
    Ok(LoginResult {
        authenticated: true,
        expires_in: token.expires_in,
    })
}

#[tauri::command]
async fn connect_minecraft(auth: State<'_, AuthState>) -> Result<MinecraftSession, String> {
    let microsoft_token = auth
        .access_token
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")?
        .clone()
        .ok_or("Primero inicia sesión con Microsoft")?;
    let refresh_token = auth
        .refresh_token
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")?
        .take();
    let (session, expires_in) = minecraft_session_from_microsoft(&microsoft_token).await?;
    save_stored_session(&session, expires_in)?;
    if let Some(refresh_token) = refresh_token {
        // Sin el refresh token la cuenta sigue guardada, pero habrá que
        // volver a iniciar sesión cuando expire el token de Minecraft.
        let _ = save_refresh_token(&session.uuid, &refresh_token);
    }
    *auth
        .minecraft_session
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")? = Some(session.clone());
    Ok(session)
}

/// Cadena oficial Microsoft → Xbox Live → XSTS → Minecraft Services.
async fn minecraft_session_from_microsoft(
    microsoft_token: &str,
) -> Result<(MinecraftSession, u64), String> {
    let client = reqwest::Client::new();

    let xbox_response = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={microsoft_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !xbox_response.status().is_success() {
        return Err(format!(
            "Xbox Live rechazó la sesión: {}",
            xbox_response.text().await.unwrap_or_default()
        ));
    }
    let xbox: serde_json::Value = xbox_response
        .json()
        .await
        .map_err(|error| error.to_string())?;
    let xbox_token = xbox["Token"]
        .as_str()
        .ok_or("Xbox Live no devolvió un token")?;
    let user_hash = xbox["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .ok_or("Xbox Live no devolvió el usuario")?;

    let xsts_response = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&serde_json::json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [xbox_token]},
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !xsts_response.status().is_success() {
        return Err(format!(
            "XSTS rechazó la cuenta: {}",
            xsts_response.text().await.unwrap_or_default()
        ));
    }
    let xsts: serde_json::Value = xsts_response
        .json()
        .await
        .map_err(|error| error.to_string())?;
    let xsts_token = xsts["Token"].as_str().ok_or("XSTS no devolvió un token")?;

    let minecraft_response = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&serde_json::json!({"identityToken": format!("XBL3.0 x={user_hash};{xsts_token}")}))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !minecraft_response.status().is_success() {
        return Err(format!(
            "Minecraft rechazó la sesión: {}",
            minecraft_response.text().await.unwrap_or_default()
        ));
    }
    let minecraft_token: MinecraftTokenResponse = minecraft_response
        .json()
        .await
        .map_err(|error| error.to_string())?;

    let entitlements = client
        .get("https://api.minecraftservices.com/entitlements/mcstore")
        .bearer_auth(&minecraft_token.access_token)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !entitlements.status().is_success() {
        return Err("No se pudo verificar la propiedad de Minecraft".into());
    }
    let ownership: serde_json::Value = entitlements
        .json()
        .await
        .map_err(|error| error.to_string())?;
    if ownership["items"]
        .as_array()
        .map(|items| items.is_empty())
        .unwrap_or(true)
    {
        return Err("Esta cuenta no posee Minecraft Java Edition".into());
    }

    let profile_response = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&minecraft_token.access_token)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !profile_response.status().is_success() {
        return Err("La cuenta no tiene un perfil de Minecraft Java".into());
    }
    let profile: MinecraftProfileResponse = profile_response
        .json()
        .await
        .map_err(|error| error.to_string())?;
    let session = MinecraftSession {
        username: profile.name,
        uuid: profile.id,
        _access_token: minecraft_token.access_token,
    };
    Ok((session, minecraft_token.expires_in))
}

#[tauri::command]
fn read_game_log(
    instance_id: String,
    log_id: String,
    auth: State<'_, AuthState>,
) -> Result<logs::LogContent, String> {
    let secrets: Vec<String> = auth
        .minecraft_session
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")?
        .iter()
        .map(|session| session._access_token.clone())
        .collect();
    logs::read_game_log(&instance_id, &log_id, &secrets)
}

#[tauri::command]
fn current_minecraft_session(
    auth: State<'_, AuthState>,
) -> Result<Option<MinecraftSession>, String> {
    Ok(auth
        .minecraft_session
        .lock()
        .map_err(|_| "Estado de autenticación bloqueado")?
        .clone())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AuthState::default())
        .manage(RuntimeState::default())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            launcher_status,
            version_catalog,
            selected_version,
            selected_version_status,
            select_version,
            install_selected_version,
            list_instances,
            save_instance,
            collect_diagnostics,
            launch_selected_minecraft,
            cancel_launch,
            kill_minecraft,
            runtime_status,
            begin_microsoft_login,
            complete_microsoft_login,
            connect_minecraft,
            current_minecraft_session,
            logs::list_game_logs,
            read_game_log,
            servers::list_servers,
            servers::save_server,
            servers::remove_server,
            servers::ping_server,
            discord::discord_status,
            discord::save_discord_settings,
            benchmarks::list_benchmarks,
            benchmarks::record_benchmark,
            benchmarks::compare_benchmarks,
            benchmarks::delete_benchmark,
            modes::list_game_modes,
            modes::save_game_mode,
            modes::apply_game_mode,
            professional::managed_instances,
            professional::upsert_managed_instance,
            professional::duplicate_managed_instance,
            professional::delete_managed_instance,
            professional::list_instance_content,
            professional::verify_instance_integrity,
            professional::toggle_instance_content,
            professional::create_instance_backup,
            professional::list_instance_backups,
            professional::restore_instance_backup,
            professional::export_instance,
            professional::import_instance,
            professional::export_profile,
            professional::import_profile,
            professional::recommend_hardware_profile,
            professional::java_presets,
            professional::apply_java_preset,
            professional::save_java_settings,
            professional::system_telemetry,
            professional::clean_safe_caches,
            professional::apply_profile_content_policy,
            professional::analyze_mod_impact,
            professional::sync_client_config,
            professional::analyze_latest_crash,
            professional::search_modrinth,
            professional::install_modrinth,
            professional::enable_safe_mode,
            professional::read_benchmark,
            version_manager::download_metrics,
            list_minecraft_accounts,
            switch_minecraft_account,
            ensure_active_session,
            remove_minecraft_account,
            logout_minecraft_account,
            upload_minecraft_skin,
            minecraft_skin_texture,
            check_launcher_update,
            select_managed_instance,
            network::network_overview,
            owner::owner_status,
            owner::owner_connect,
            owner::owner_disconnect,
            owner::owner_load,
            owner::owner_publish,
            owner::owner_publish_status,
            owner::owner_mod_versions,
            sync_network_server
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Aureus Launcher");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_are_renewed_five_minutes_before_expiry() {
        let stored = StoredSession {
            username: "Steve".into(),
            uuid: "uuid".into(),
            access_token: "token".into(),
            expires_at: 10_000,
        };
        assert!(session_is_fresh(&stored, 9_000));
        assert!(!session_is_fresh(&stored, 9_700));
        assert!(!session_is_fresh(&stored, 10_001));
    }

    #[test]
    fn server_join_uses_quick_play_when_the_version_supports_it() {
        let server = servers::ServerAddress::parse("play.example.org:25570").unwrap();
        assert_eq!(
            server_join_arguments(r#"{"arguments":{"game":["--quickPlayMultiplayer"]}}"#, &server),
            vec!["--quickPlayMultiplayer", "play.example.org:25570"]
        );
        assert_eq!(
            server_join_arguments(r#"{"minecraftArguments":"--username x"}"#, &server),
            vec!["--server", "play.example.org", "--port", "25570"]
        );
    }
}
