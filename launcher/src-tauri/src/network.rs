//! Red de servidores del owner.
//!
//! El owner publica un índice firmado (`network.json` + `network.json.sig`) con
//! sus servidores. Cada servidor apunta a un manifiesto por URL, tamaño y
//! SHA-512, y el manifiesto lista cada archivo (mods, config, packs, shaders)
//! con su URL, tamaño y SHA-512. La firma Ed25519 se comprueba con la clave
//! pública integrada en el launcher, así que solo la clave privada del owner
//! puede cambiar lo que instalan los jugadores: ni un mirror, ni un enlace
//! cambiado, ni alguien con acceso a otra cuenta.

use crate::servers::ServerAddress;
use crate::version_manager::{self, ExpectedHash};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use ed25519_dalek::{Signature, VerifyingKey};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

pub const SCHEMA: u32 = 1;
pub const SERVER_INSTANCE_PREFIX: &str = "server-";
pub const MANAGED_ROOTS: [&str; 4] = ["mods", "config", "resourcepacks", "shaderpacks"];
pub const DISABLED_MODS_DIR: &str = "mods-desactivados";
pub const NOT_CONFIGURED: &str =
    "La red de servidores todavía no está configurada en este launcher";
const CONFIG_JSON: &str = include_str!("../network.config.json");
const STATE_FILE: &str = "aureus-network-state.json";
const MAX_INDEX_BYTES: u64 = 1024 * 1024;
const MAX_SIGNATURE_BYTES: u64 = 512;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 2 * 1024 * 1024;
/// El fondo de Inicio puede ser un video corto en bucle.
const MAX_BACKGROUND_BYTES: u64 = 10 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_FILES: usize = 2000;
const MAX_SERVERS: usize = 50;
const MAX_NEWS: usize = 20;
const PARALLEL_DOWNLOADS: usize = 6;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkConfig {
    pub index_url: String,
    pub public_key: String,
    pub allowed_hosts: Vec<String>,
    /// Repositorio de GitHub (dueño/nombre) donde vive la carpeta network/.
    /// Solo lo usa el panel de owner.
    #[serde(default)]
    pub repository: Option<String>,
}

impl NetworkConfig {
    pub fn embedded() -> Result<Self, String> {
        serde_json::from_str(CONFIG_JSON)
            .map_err(|error| format!("network.config.json no es válido: {error}"))
    }

    pub fn verifying_key(&self) -> Result<Option<VerifyingKey>, String> {
        let text = self.public_key.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(text)
            .map_err(|_| "La clave pública de la red no es válida".to_string())?;
        let bytes: [u8; 32] = bytes
            .try_into()
            .map_err(|_| "La clave pública de la red debe tener 32 bytes".to_string())?;
        VerifyingKey::from_bytes(&bytes)
            .map(Some)
            .map_err(|_| "La clave pública de la red no es válida".to_string())
    }

    pub fn url_allowed(&self, value: &str) -> bool {
        url::Url::parse(value).is_ok_and(|url| self.parsed_url_allowed(&url))
    }

    fn parsed_url_allowed(&self, url: &url::Url) -> bool {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url
                .host_str()
                .is_some_and(|host| self.allowed_hosts.iter().any(|allowed| allowed == host))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileRef {
    pub url: String,
    pub size: u64,
    pub sha512: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Branding {
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub logo: Option<FileRef>,
    #[serde(default)]
    pub background: Option<FileRef>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsItem {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub date: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub address: String,
    pub minecraft: String,
    pub manifest: FileRef,
    #[serde(default)]
    pub branding: Branding,
    #[serde(default)]
    pub news: Vec<NewsItem>,
    #[serde(default)]
    pub file_count: usize,
    /// Página del mapa en vivo (squaremap, BlueMap, Dynmap…), si el owner la puso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkIndex {
    pub schema: u32,
    pub sequence: u64,
    #[serde(default)]
    pub generated_at: String,
    pub name: String,
    #[serde(default)]
    pub branding: Branding,
    #[serde(default)]
    pub news: Vec<NewsItem>,
    pub servers: Vec<ServerEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Loader {
    #[serde(rename = "type")]
    pub kind: String,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileMode {
    /// Siempre igual al del owner: se reemplaza si cambia.
    Always,
    /// Valor inicial: se copia solo si el jugador no tiene ese archivo.
    Once,
}

fn default_mode() -> FileMode {
    FileMode::Always
}
fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestFile {
    pub path: String,
    pub url: String,
    pub size: u64,
    pub sha512: String,
    #[serde(default = "default_mode")]
    pub mode: FileMode,
    #[serde(default)]
    pub source: String,
}

/// Memoria que el owner recomienda para su modpack.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryHint {
    pub recommended_mb: u32,
    pub minimum_mb: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerManifest {
    pub schema: u32,
    pub id: String,
    pub minecraft: String,
    pub loader: Loader,
    #[serde(default = "default_true")]
    pub include_aureus_mod: bool,
    #[serde(default = "default_true")]
    pub exclusive_mods: bool,
    #[serde(default)]
    pub memory: Option<MemoryHint>,
    pub files: Vec<ManifestFile>,
}

/// Lo que Aureus instaló la última vez en una instancia de servidor. Solo
/// estos archivos se pueden borrar cuando el owner los retira.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedState {
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub manifest_sha512: String,
    #[serde(default)]
    pub files: BTreeMap<String, ManagedFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManagedFile {
    pub sha512: String,
    pub mode: FileMode,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub modified: u64,
}

#[derive(Debug, Default)]
pub struct SyncPlan {
    pub download: Vec<ManifestFile>,
    pub unchanged: Vec<String>,
    pub retire: Vec<String>,
    pub disable: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutcome {
    pub downloaded: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub disabled: Vec<String>,
}

pub fn server_instance_id(server_id: &str) -> String {
    format!("{SERVER_INSTANCE_PREFIX}{server_id}")
}

pub fn is_server_instance(instance_id: &str) -> bool {
    instance_id.starts_with(SERVER_INSTANCE_PREFIX)
}

/// Bloquea los cambios manuales de mods en instancias que administra el owner.
pub fn ensure_user_managed(instance_id: &str) -> Result<(), String> {
    if is_server_instance(instance_id) {
        Err(
            "Esta instancia la administra el servidor: sus mods se actualizan solos al jugar"
                .into(),
        )
    } else {
        Ok(())
    }
}

/// Solo páginas http(s) con host, sin usuario ni contraseña en la dirección.
pub fn valid_map_url(value: &str) -> Option<tauri::Url> {
    let value = value.trim();
    if value.is_empty() || value.len() > 300 {
        return None;
    }
    let url = tauri::Url::parse(value).ok()?;
    let web = matches!(url.scheme(), "http" | "https");
    (web && url.host_str().is_some() && url.username().is_empty() && url.password().is_none())
        .then_some(url)
}

/// Abre el mapa en vivo de un servidor en una ventana de Aureus. La página es
/// externa: esa ventana no tiene ningún permiso del launcher.
#[tauri::command]
pub async fn open_server_map(app: tauri::AppHandle, url: String, title: String) -> Result<(), String> {
    use tauri::Manager;
    let url = valid_map_url(&url).ok_or("La dirección del mapa no es válida")?;
    let title: String = format!("Mapa · {}", title.trim()).chars().take(64).collect();
    if let Some(window) = app.get_webview_window("server-map") {
        window.navigate(url).map_err(|e| e.to_string())?;
        let _ = window.set_title(&title);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(&app, "server-map", tauri::WebviewUrl::External(url))
        .title(title)
        .inner_size(1100.0, 740.0)
        .min_inner_size(520.0, 360.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn valid_server_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn valid_version_text(value: &str, extra: &[char]) -> bool {
    !value.is_empty()
        && value.len() <= 40
        && !value.starts_with('.')
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') || extra.contains(&c)
        })
}

fn valid_sha512(value: &str) -> bool {
    value.len() == 128 && value.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

pub fn valid_accent(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn check_ref(
    config: &NetworkConfig,
    file: &FileRef,
    limit: u64,
    label: &str,
) -> Result<(), String> {
    if !config.url_allowed(&file.url) {
        return Err(format!("{label}: el origen no está permitido"));
    }
    if !valid_sha512(&file.sha512) {
        return Err(format!("{label}: falta un SHA-512 válido"));
    }
    if file.size == 0 || file.size > limit {
        return Err(format!("{label}: tamaño fuera de rango"));
    }
    Ok(())
}

fn check_branding(config: &NetworkConfig, branding: &Branding, label: &str) -> Result<(), String> {
    if let Some(accent) = &branding.accent {
        if !valid_accent(accent) {
            return Err(format!("{label}: color no válido"));
        }
    }
    if let Some(logo) = &branding.logo {
        check_ref(config, logo, MAX_IMAGE_BYTES, label)?;
    }
    if let Some(background) = &branding.background {
        check_ref(config, background, MAX_BACKGROUND_BYTES, label)?;
    }
    Ok(())
}

fn check_news(news: &[NewsItem], label: &str) -> Result<(), String> {
    if news.len() > MAX_NEWS
        || news.iter().any(|item| {
            item.title.trim().is_empty()
                || item.title.chars().count() > 120
                || item.body.chars().count() > 2000
                || item.date.chars().count() > 32
        })
    {
        return Err(format!("{label}: noticias no válidas"));
    }
    Ok(())
}

/// Ruta relativa segura dentro de una de las carpetas gestionadas.
pub fn managed_path(path: &str) -> Result<PathBuf, String> {
    let invalid = || format!("Ruta no permitida en el manifiesto: {path}");
    if path.is_empty() || path.len() > 200 || path.contains('\\') || path.contains(':') {
        return Err(invalid());
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() < 2
        || parts.len() > 8
        || !MANAGED_ROOTS.contains(&parts[0])
        || parts
            .iter()
            .any(|part| part.is_empty() || part.starts_with('.') || part.ends_with(".download"))
    {
        return Err(invalid());
    }
    let relative: PathBuf = parts.iter().collect();
    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(invalid());
    }
    Ok(relative)
}

pub fn validate_index(config: &NetworkConfig, index: &NetworkIndex) -> Result<(), String> {
    if index.schema != SCHEMA {
        return Err(
            "Esta versión de Aureus no entiende el formato de la red; actualiza el launcher".into(),
        );
    }
    if index.name.trim().is_empty() || index.name.chars().count() > 48 {
        return Err("La red no tiene un nombre válido".into());
    }
    if index.servers.is_empty() || index.servers.len() > MAX_SERVERS {
        return Err("La red no tiene servidores válidos".into());
    }
    check_branding(config, &index.branding, "Marca de la red")?;
    check_news(&index.news, "Red")?;
    let mut ids = HashSet::new();
    for server in &index.servers {
        if !valid_server_id(&server.id) || !ids.insert(server.id.as_str()) {
            return Err(format!(
                "Identificador de servidor no válido: {}",
                server.id
            ));
        }
        if server.name.trim().is_empty() || server.name.chars().count() > 48 {
            return Err(format!("{}: nombre no válido", server.id));
        }
        if server.description.chars().count() > 240 {
            return Err(format!("{}: descripción demasiado larga", server.id));
        }
        ServerAddress::parse(&server.address)?;
        if !valid_version_text(&server.minecraft, &[]) {
            return Err(format!("{}: versión de Minecraft no válida", server.id));
        }
        check_ref(config, &server.manifest, MAX_MANIFEST_BYTES, &server.id)?;
        check_branding(config, &server.branding, &server.id)?;
        check_news(&server.news, &server.id)?;
        if let Some(map) = &server.map_url {
            if valid_map_url(map).is_none() {
                return Err(format!("{}: la dirección del mapa no es válida", server.id));
            }
        }
    }
    Ok(())
}

pub fn validate_manifest(
    config: &NetworkConfig,
    entry: &ServerEntry,
    manifest: &ServerManifest,
) -> Result<(), String> {
    if manifest.schema != SCHEMA {
        return Err(
            "Esta versión de Aureus no entiende el manifiesto; actualiza el launcher".into(),
        );
    }
    if manifest.id != entry.id || manifest.minecraft != entry.minecraft {
        return Err(format!("El manifiesto no corresponde a {}", entry.name));
    }
    if manifest.loader.kind != "fabric" || !valid_version_text(&manifest.loader.version, &['+']) {
        return Err(format!("{}: loader no admitido", entry.name));
    }
    if let Some(memory) = &manifest.memory {
        let valid = |value: u32| (1024..=32768).contains(&value);
        if !valid(memory.recommended_mb)
            || !valid(memory.minimum_mb)
            || memory.minimum_mb > memory.recommended_mb
        {
            return Err(format!("{}: memoria recomendada no válida", entry.name));
        }
    }
    if manifest.files.len() > MAX_FILES {
        return Err(format!("{}: demasiados archivos", entry.name));
    }
    let mut paths = HashSet::new();
    for file in &manifest.files {
        managed_path(&file.path)?;
        if !paths.insert(file.path.to_ascii_lowercase()) {
            return Err(format!("Archivo repetido en el manifiesto: {}", file.path));
        }
        check_ref(
            config,
            &FileRef {
                url: file.url.clone(),
                size: file.size,
                sha512: file.sha512.clone(),
            },
            MAX_FILE_BYTES,
            &file.path,
        )?;
    }
    Ok(())
}

pub fn verify_index(
    config: &NetworkConfig,
    key: &VerifyingKey,
    index_bytes: &[u8],
    signature_text: &str,
) -> Result<NetworkIndex, String> {
    let signature = STANDARD
        .decode(signature_text.trim())
        .map_err(|_| "La firma de la red no es válida".to_string())?;
    let signature = Signature::from_slice(&signature)
        .map_err(|_| "La firma de la red no es válida".to_string())?;
    key.verify_strict(index_bytes, &signature).map_err(|_| {
        "La lista de servidores no está firmada por el owner; Aureus no la usará".to_string()
    })?;
    let index: NetworkIndex = serde_json::from_slice(index_bytes)
        .map_err(|error| format!("La lista de servidores no es válida: {error}"))?;
    validate_index(config, &index)?;
    Ok(index)
}

pub fn parse_manifest(
    config: &NetworkConfig,
    entry: &ServerEntry,
    bytes: &[u8],
) -> Result<ServerManifest, String> {
    if bytes.len() as u64 != entry.manifest.size
        || format!("{:x}", Sha512::digest(bytes)) != entry.manifest.sha512
    {
        return Err(format!(
            "El manifiesto de {} no coincide con la lista firmada",
            entry.name
        ));
    }
    let manifest: ServerManifest = serde_json::from_slice(bytes)
        .map_err(|error| format!("El manifiesto de {} no es válido: {error}", entry.name))?;
    validate_manifest(config, entry, &manifest)?;
    Ok(manifest)
}

/// Rechaza un índice más antiguo que el último aceptado: impide que alguien
/// sirva una lista vieja (firmada) para volver a instalar un mod retirado.
pub fn accept_sequence(last_seen: Option<u64>, sequence: u64) -> Result<(), String> {
    match last_seen {
        Some(last) if sequence < last => Err(
            "La lista de servidores es más antigua que la que ya tenías; Aureus no la usará".into(),
        ),
        _ => Ok(()),
    }
}

fn sha512_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut hasher = Sha512::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let metadata = fs::metadata(path).ok()?;
    let modified = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((metadata.len(), modified))
}

fn matches_expected(path: &Path, expected: &str, previous: Option<&ManagedFile>) -> bool {
    let Some((size, modified)) = file_stamp(path) else {
        return false;
    };
    // Si el archivo no cambió desde la última sincronización, no hace falta
    // volver a calcular su hash en cada inicio.
    if let Some(previous) = previous {
        if previous.sha512 == expected && previous.size == size && previous.modified == modified {
            return true;
        }
    }
    sha512_file(path).is_ok_and(|actual| actual == expected)
}

/// Elige la RAM de la instancia: la recomendada por el owner para una
/// instancia nueva, o sube al mínimo si el jugador tenía menos. Nunca pasa de
/// la mitad de la memoria del equipo, igual que los presets de Java.
pub fn choose_memory(
    current: Option<u32>,
    hint: &MemoryHint,
    system_mb: u64,
) -> (u32, Option<String>) {
    let cap = ((system_mb / 2).min(u64::from(u32::MAX)) as u32).max(2048);
    let target = match current {
        None => hint.recommended_mb.min(cap),
        Some(value) if value < hint.minimum_mb => hint.minimum_mb.min(cap),
        Some(value) => value,
    };
    let warning = (cap < hint.minimum_mb).then(|| {
        format!(
            "Este servidor pide al menos {:.1} GB de RAM para Minecraft y tu equipo solo permite {:.1} GB; puede cerrarse o ir lento",
            f64::from(hint.minimum_mb) / 1024.0,
            f64::from(cap) / 1024.0
        )
    });
    (target, warning)
}

pub fn plan_sync(
    root: &Path,
    manifest: &ServerManifest,
    previous: &ManagedState,
    extra_mods: &[&str],
) -> Result<SyncPlan, String> {
    let mut plan = SyncPlan::default();
    let mut wanted = HashSet::new();
    for file in &manifest.files {
        let relative = managed_path(&file.path)?;
        wanted.insert(file.path.clone());
        let destination = root.join(&relative);
        let keep = match file.mode {
            FileMode::Once => destination.exists(),
            FileMode::Always => {
                matches_expected(&destination, &file.sha512, previous.files.get(&file.path))
            }
        };
        if keep {
            plan.unchanged.push(file.path.clone());
        } else {
            plan.download.push(file.clone());
        }
    }
    for (path, record) in &previous.files {
        if wanted.contains(path) || record.mode == FileMode::Once {
            continue;
        }
        if managed_path(path).is_ok_and(|relative| root.join(relative).is_file()) {
            plan.retire.push(path.clone());
        }
    }
    if manifest.exclusive_mods {
        let mods = root.join("mods");
        if let Ok(entries) = fs::read_dir(&mods) {
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = format!("mods/{name}");
                let is_jar = name.to_ascii_lowercase().ends_with(".jar");
                if entry.path().is_file()
                    && is_jar
                    && !wanted.contains(&path)
                    && !previous.files.contains_key(&path)
                    && !extra_mods.contains(&name.as_str())
                {
                    plan.disable.push(name);
                }
            }
        }
        plan.disable.sort();
    }
    Ok(plan)
}

fn move_aside(from: &Path, directory: &Path) -> Result<(), String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let name = from
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut target = directory.join(&name);
    let mut counter = 1;
    while target.exists() {
        target = directory.join(format!("{counter}-{name}"));
        counter += 1;
    }
    fs::rename(from, target).map_err(|error| error.to_string())
}

pub fn read_state(root: &Path) -> ManagedState {
    fs::read(root.join(STATE_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Resultado de comparar una instancia de servidor con lo que Aureus instaló
/// en su última sincronización.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ServerFilesCheck {
    pub verified: usize,
    pub missing: Vec<String>,
    pub modified: Vec<String>,
    pub unmanaged_mods: Vec<String>,
}

/// Revisa los archivos de una instancia de servidor contra su estado
/// registrado. Devuelve None si nunca se sincronizó. Los archivos "Siempre
/// igual" deben existir y conservar su hash; los "Solo la primera vez" solo
/// deben existir, porque el jugador puede cambiarlos.
pub fn verify_server_files(root: &Path) -> Result<Option<ServerFilesCheck>, String> {
    if !root.join(STATE_FILE).exists() {
        return Ok(None);
    }
    let state = read_state(root);
    if state.files.is_empty() && state.server_id.is_empty() {
        return Err(
            "El registro de la última sincronización está dañado; pulsa Jugar para rehacerlo"
                .into(),
        );
    }
    let mut check = ServerFilesCheck::default();
    for (path, record) in &state.files {
        let target = root.join(managed_path(path)?);
        if !target.is_file() {
            check.missing.push(path.clone());
            continue;
        }
        // Sin atajo por fecha: Verificar siempre calcula el hash real.
        if record.mode == FileMode::Always && !matches_expected(&target, &record.sha512, None) {
            check.modified.push(path.clone());
            continue;
        }
        check.verified += 1;
    }
    let mods = root.join("mods");
    if let Ok(entries) = fs::read_dir(&mods) {
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".jar") && !state.files.contains_key(&format!("mods/{name}")) {
                check.unmanaged_mods.push(name);
            }
        }
    }
    check.unmanaged_mods.sort();
    Ok(Some(check))
}

fn write_state(root: &Path, state: &ManagedState) -> Result<(), String> {
    let path = root.join(STATE_FILE);
    let temporary = path.with_extension("json.tmp");
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(state).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    #[cfg(target_os = "windows")]
    if path.exists() {
        fs::remove_file(&path).map_err(|error| error.to_string())?;
    }
    fs::rename(temporary, path).map_err(|error| error.to_string())
}

async fn download_one(
    client: &reqwest::Client,
    root: &Path,
    file: &ManifestFile,
    cancel: &AtomicBool,
    done: &AtomicUsize,
    total: usize,
    progress: &(dyn Fn(usize, usize, &str) + Send + Sync),
) -> Result<(), String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("Sincronización cancelada; se reanudará en el próximo intento".into());
    }
    let destination = root.join(managed_path(&file.path)?);
    let expected = ExpectedHash::sha512(&file.sha512)?;
    // Una descarga parcial de una versión anterior falla el hash y se
    // descarta; el segundo intento empieza desde cero.
    if version_manager::verified_download(client, &file.url, &expected, &destination)
        .await
        .is_err()
    {
        version_manager::verified_download(client, &file.url, &expected, &destination).await?;
    }
    let finished = done.fetch_add(1, Ordering::SeqCst) + 1;
    progress(finished, total, &file.path);
    Ok(())
}

/// Aplica un plan ya calculado. Descarga primero (con reanudación y hash
/// obligatorio) y solo cuando todo llegó bien retira lo que el owner quitó, así
/// un corte de red nunca deja la instancia a medias sin poder volver a entrar.
pub async fn apply_plan(
    client: &reqwest::Client,
    root: &Path,
    manifest: &ServerManifest,
    manifest_sha512: &str,
    plan: SyncPlan,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize, usize, &str) + Send + Sync),
) -> Result<SyncOutcome, String> {
    let total = plan.download.len();
    progress(0, total, "");
    let done = AtomicUsize::new(0);
    // Varias descargas a la vez: la primera instalación de un modpack grande
    // tarda mucho menos que bajando los archivos de uno en uno.
    let downloads: Vec<_> = plan
        .download
        .iter()
        .map(|file| download_one(client, root, file, cancel, &done, total, progress))
        .collect();
    let results: Vec<Result<(), String>> = futures_util::stream::iter(downloads)
        .buffer_unordered(PARALLEL_DOWNLOADS)
        .collect()
        .await;
    if let Some(error) = results.into_iter().find_map(Result::err) {
        return Err(error);
    }
    let previous = read_state(root);
    let mut removed = 0;
    for path in &plan.retire {
        let target = root.join(managed_path(path)?);
        let recorded = previous
            .files
            .get(path)
            .map(|record| record.sha512.as_str());
        if recorded.is_some_and(|hash| sha512_file(&target).is_ok_and(|actual| actual == hash)) {
            fs::remove_file(&target).map_err(|error| error.to_string())?;
        } else {
            // El jugador lo cambió: se aparta en vez de borrarlo.
            move_aside(&target, &root.join("aureus-retirados"))?;
        }
        removed += 1;
    }
    for name in &plan.disable {
        move_aside(&root.join("mods").join(name), &root.join(DISABLED_MODS_DIR))?;
    }
    let mut state = ManagedState {
        server_id: manifest.id.clone(),
        manifest_sha512: manifest_sha512.into(),
        files: BTreeMap::new(),
    };
    for file in &manifest.files {
        let destination = root.join(managed_path(&file.path)?);
        let (size, modified) = file_stamp(&destination).unwrap_or((0, 0));
        // Un archivo "once" que el jugador ya tenía se registra con su hash
        // real, pero nunca se retira ni se sobrescribe.
        state.files.insert(
            file.path.clone(),
            ManagedFile {
                sha512: file.sha512.clone(),
                mode: file.mode.clone(),
                size,
                modified,
            },
        );
    }
    write_state(root, &state)?;
    Ok(SyncOutcome {
        downloaded: total,
        unchanged: plan.unchanged.len(),
        removed,
        disabled: plan.disable,
    })
}

pub fn http_client(config: &NetworkConfig) -> Result<reqwest::Client, String> {
    let redirect_config = config.clone();
    reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 8 {
                attempt.error("demasiadas redirecciones")
            } else if redirect_config.parsed_url_allowed(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("redirección a un origen no permitido")
            }
        }))
        .build()
        .map_err(|error| error.to_string())
}

async fn fetch_limited(client: &reqwest::Client, url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("No se pudo conectar con la red: {error}"))?
        .error_for_status()
        .map_err(|error| format!("La red respondió con error: {error}"))?;
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err("La respuesta de la red es demasiado grande".into());
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| error.to_string())?;
        if bytes.len() as u64 + chunk.len() as u64 > limit {
            return Err("La respuesta de la red es demasiado grande".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn network_dir() -> Result<PathBuf, String> {
    let path = crate::professional::data_root()?.join("network");
    fs::create_dir_all(&path).map_err(|error| error.to_string())?;
    Ok(path)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NetworkSeen {
    last_sequence: Option<u64>,
}

pub struct LoadedIndex {
    pub index: NetworkIndex,
    pub from_cache: bool,
}

/// Descarga y verifica la lista firmada. Sin conexión usa la última lista
/// verificada para que el jugador vea sus servidores igualmente.
pub async fn load_index(
    config: &NetworkConfig,
    client: &reqwest::Client,
) -> Result<LoadedIndex, String> {
    let key = config.verifying_key()?.ok_or(NOT_CONFIGURED)?;
    if !config.url_allowed(&config.index_url) {
        return Err("La dirección de la red no está permitida".into());
    }
    let directory = network_dir()?;
    let seen_path = directory.join("seen.json");
    let seen: NetworkSeen = fs::read(&seen_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let signature_url = format!("{}.sig", config.index_url);
    let fetched = async {
        let bytes = fetch_limited(client, &config.index_url, MAX_INDEX_BYTES).await?;
        let signature = fetch_limited(client, &signature_url, MAX_SIGNATURE_BYTES).await?;
        Ok::<_, String>((bytes, String::from_utf8_lossy(&signature).into_owned()))
    }
    .await;
    let (bytes, signature, from_cache) = match fetched {
        Ok((bytes, signature)) => (bytes, signature, false),
        Err(error) => {
            let bytes = fs::read(directory.join("network.json")).map_err(|_| error.clone())?;
            let signature =
                fs::read_to_string(directory.join("network.json.sig")).map_err(|_| error)?;
            (bytes, signature, true)
        }
    };
    let index = verify_index(config, &key, &bytes, &signature)?;
    accept_sequence(seen.last_sequence, index.sequence)?;
    if !from_cache {
        fs::write(directory.join("network.json"), &bytes).map_err(|error| error.to_string())?;
        fs::write(directory.join("network.json.sig"), &signature)
            .map_err(|error| error.to_string())?;
        let seen = NetworkSeen {
            last_sequence: Some(index.sequence.max(seen.last_sequence.unwrap_or(0))),
        };
        fs::write(
            &seen_path,
            serde_json::to_vec(&seen).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(LoadedIndex { index, from_cache })
}

pub async fn load_manifest(
    config: &NetworkConfig,
    client: &reqwest::Client,
    entry: &ServerEntry,
) -> Result<ServerManifest, String> {
    let bytes = fetch_limited(client, &entry.manifest.url, entry.manifest.size).await?;
    parse_manifest(config, entry, &bytes)
}

/// Tipo real del archivo según sus primeros bytes, no su extensión.
fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() > 12 && &bytes[4..8] == b"ftyp" {
        Some("video/mp4")
    } else if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        Some("video/webm")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BrandingKind {
    /// Imagen fija: PNG, JPG o WebP.
    Logo,
    /// También GIF, WebP animado y video MP4/WebM.
    Background,
}

fn allowed_mime(kind: BrandingKind, mime: &str) -> bool {
    match kind {
        BrandingKind::Logo => matches!(mime, "image/png" | "image/jpeg" | "image/webp"),
        BrandingKind::Background => true,
    }
}

/// Imagen o video de marca verificado por hash, como data URL para la interfaz.
async fn branding_image(
    client: &reqwest::Client,
    image: &Option<FileRef>,
    kind: BrandingKind,
) -> Option<String> {
    let image = image.as_ref()?;
    let cache = network_dir().ok()?.join("images").join(&image.sha512);
    let bytes = match fs::read(&cache) {
        Ok(bytes) if format!("{:x}", Sha512::digest(&bytes)) == image.sha512 => bytes,
        _ => {
            let bytes = fetch_limited(client, &image.url, image.size).await.ok()?;
            if format!("{:x}", Sha512::digest(&bytes)) != image.sha512 {
                return None;
            }
            if let Some(parent) = cache.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&cache, &bytes);
            bytes
        }
    };
    let mime = image_mime(&bytes).filter(|mime| allowed_mime(kind, mime))?;
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCard {
    id: String,
    instance_id: String,
    name: String,
    description: String,
    address: String,
    minecraft: String,
    accent: Option<String>,
    logo: Option<String>,
    background: Option<String>,
    news: Vec<NewsItem>,
    file_count: usize,
    synced: bool,
    map_url: Option<String>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetworkOverview {
    configured: bool,
    from_cache: bool,
    error: Option<String>,
    name: String,
    accent: Option<String>,
    logo: Option<String>,
    background: Option<String>,
    news: Vec<NewsItem>,
    servers: Vec<ServerCard>,
}

#[tauri::command]
pub async fn network_overview() -> Result<NetworkOverview, String> {
    let config = NetworkConfig::embedded()?;
    if config.verifying_key()?.is_none() {
        return Ok(NetworkOverview::default());
    }
    let client = http_client(&config)?;
    let loaded = match load_index(&config, &client).await {
        Ok(loaded) => loaded,
        Err(error) => {
            return Ok(NetworkOverview {
                configured: true,
                error: Some(error),
                ..NetworkOverview::default()
            })
        }
    };
    let index = loaded.index;
    let mut servers = Vec::new();
    for server in &index.servers {
        let instance_id = server_instance_id(&server.id);
        let synced = crate::professional::instance_root(&instance_id)
            .map(|root| read_state(&root).server_id == server.id)
            .unwrap_or(false);
        servers.push(ServerCard {
            id: server.id.clone(),
            instance_id,
            name: server.name.clone(),
            description: server.description.clone(),
            address: server.address.clone(),
            minecraft: server.minecraft.clone(),
            accent: server
                .branding
                .accent
                .clone()
                .or(index.branding.accent.clone()),
            logo: branding_image(&client, &server.branding.logo, BrandingKind::Logo).await,
            background: branding_image(
                &client,
                &server.branding.background,
                BrandingKind::Background,
            )
            .await,
            news: server.news.clone(),
            file_count: server.file_count,
            synced,
            map_url: server.map_url.clone().filter(|url| valid_map_url(url).is_some()),
        });
    }
    Ok(NetworkOverview {
        configured: true,
        from_cache: loaded.from_cache,
        error: None,
        name: index.name.clone(),
        accent: index.branding.accent.clone(),
        logo: branding_image(&client, &index.branding.logo, BrandingKind::Logo).await,
        background: branding_image(
            &client,
            &index.branding.background,
            BrandingKind::Background,
        )
        .await,
        news: index.news.clone(),
        servers,
    })
}

#[cfg(test)]
mod tests {
    use super::valid_map_url;

    #[test]
    fn map_urls_must_be_plain_web_pages() {
        assert!(valid_map_url("http://Vanilland2.aternos.me:8080").is_some());
        assert!(valid_map_url("https://mapa.miservidor.net/").is_some());
        for bad in ["", "javascript:alert(1)", "file:///C:/x", "ftp://a.b", "http://user:pass@a.b", "https://"] {
            assert!(valid_map_url(bad).is_none(), "{bad} debía rechazarse");
        }
    }

    #[test]
    fn branding_media_is_detected_by_its_bytes() {
        assert_eq!(image_mime(b"GIF89a....."), Some("image/gif"));
        assert_eq!(
            image_mime(b"\x00\x00\x00\x18ftypisom...."),
            Some("video/mp4")
        );
        assert_eq!(
            image_mime(&[0x1A, 0x45, 0xDF, 0xA3, 0x01]),
            Some("video/webm")
        );
        assert_eq!(image_mime(b"<svg>"), None);
        assert!(allowed_mime(BrandingKind::Background, "video/mp4"));
        assert!(allowed_mime(BrandingKind::Background, "image/gif"));
        assert!(!allowed_mime(BrandingKind::Logo, "image/gif"));
        assert!(!allowed_mime(BrandingKind::Logo, "video/webm"));
        assert!(allowed_mime(BrandingKind::Logo, "image/webp"));
    }
    use super::*;

    // Muestra generada por scripts/network.test.mjs con su clave de PRUEBA.
    const TEST_PUBLIC_KEY: &str = "bhz--evVlmDIqGtjCrJJgOTFtLwr98yacejT_ulidok";
    const FIXTURE_INDEX: &[u8] = include_bytes!("../tests-data/network/network.json");
    const FIXTURE_SIGNATURE: &str = include_str!("../tests-data/network/network.json.sig");
    const FIXTURE_MANIFEST: &[u8] =
        include_bytes!("../tests-data/network/assets/server-lobby-ca15ddb0cb56.json");

    fn test_config() -> NetworkConfig {
        NetworkConfig {
            index_url:
                "https://github.com/jjfrancoms/aureus-client/releases/download/network/network.json"
                    .into(),
            public_key: TEST_PUBLIC_KEY.into(),
            allowed_hosts: vec!["github.com".into(), "cdn.modrinth.com".into()],
            repository: None,
        }
    }

    fn temp_root(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("aureus-network-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("mods")).unwrap();
        root
    }

    #[test]
    fn embedded_config_is_valid_and_points_to_https() {
        let config = NetworkConfig::embedded().unwrap();
        assert!(config.url_allowed(&config.index_url));
        config.verifying_key().unwrap();
    }

    #[test]
    fn accepts_the_index_signed_by_the_node_generator() {
        let config = test_config();
        let key = config.verifying_key().unwrap().unwrap();
        let index = verify_index(&config, &key, FIXTURE_INDEX, FIXTURE_SIGNATURE).unwrap();
        assert_eq!(index.name, "Red de prueba");
        assert_eq!(index.servers[0].address, "lobby.example.net:25570");
        let manifest = parse_manifest(&config, &index.servers[0], FIXTURE_MANIFEST).unwrap();
        assert_eq!(manifest.files.len(), 4);
        assert_eq!(
            manifest.memory,
            Some(MemoryHint {
                recommended_mb: 6144,
                minimum_mb: 4096
            })
        );
        assert!(manifest
            .files
            .iter()
            .any(|file| file.path == "config/opciones.properties" && file.mode == FileMode::Once));
    }

    #[test]
    fn rejects_changed_index_wrong_key_and_tampered_manifest() {
        let config = test_config();
        let key = config.verifying_key().unwrap().unwrap();
        let tampered = String::from_utf8_lossy(FIXTURE_INDEX).replace("25570", "25571");
        assert!(verify_index(&config, &key, tampered.as_bytes(), FIXTURE_SIGNATURE).is_err());
        let other = VerifyingKey::from_bytes(&[
            0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9, 0x64,
            0x07, 0x3a, 0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02, 0x1a, 0x68,
            0xf7, 0x07, 0x51, 0x1a,
        ])
        .unwrap();
        assert!(verify_index(&config, &other, FIXTURE_INDEX, FIXTURE_SIGNATURE).is_err());
        let index = verify_index(&config, &key, FIXTURE_INDEX, FIXTURE_SIGNATURE).unwrap();
        let changed = String::from_utf8_lossy(FIXTURE_MANIFEST).replace("propio.jar", "otros.jar");
        assert!(parse_manifest(&config, &index.servers[0], changed.as_bytes()).is_err());
    }

    #[test]
    fn rejects_origins_outside_the_allow_list() {
        let config = test_config();
        assert!(config.url_allowed("https://cdn.modrinth.com/data/x.jar"));
        for url in [
            "http://cdn.modrinth.com/data/x.jar",
            "https://evil.example/x.jar",
            "https://cdn.modrinth.com.evil.example/x.jar",
            "https://user@cdn.modrinth.com/x.jar",
            "https://cdn.modrinth.com:8443/x.jar",
        ] {
            assert!(!config.url_allowed(url), "{url}");
        }
    }

    #[test]
    fn memory_follows_the_owner_without_taking_more_than_half_the_ram() {
        let hint = MemoryHint {
            recommended_mb: 6144,
            minimum_mb: 4096,
        };
        assert_eq!(choose_memory(None, &hint, 32768), (6144, None));
        assert_eq!(choose_memory(None, &hint, 8192).0, 4096);
        assert_eq!(choose_memory(Some(3072), &hint, 32768).0, 4096);
        assert_eq!(choose_memory(Some(8192), &hint, 32768).0, 8192);
        let (memory, warning) = choose_memory(None, &hint, 4096);
        assert_eq!(memory, 2048);
        assert!(warning.is_some());
    }

    #[test]
    fn older_index_is_refused() {
        assert!(accept_sequence(None, 5).is_ok());
        assert!(accept_sequence(Some(5), 5).is_ok());
        assert!(accept_sequence(Some(5), 6).is_ok());
        assert!(accept_sequence(Some(6), 5).is_err());
    }

    #[test]
    fn manifest_paths_stay_inside_managed_folders() {
        for bad in [
            "../mods/a.jar",
            "mods/../../a.jar",
            "saves/mundo/level.dat",
            "options.txt",
            "mods",
            "mods/.oculto.jar",
            "mods\\a.jar",
            "/mods/a.jar",
            "C:/mods/a.jar",
            "mods/a.jar.download",
        ] {
            assert!(managed_path(bad).is_err(), "{bad}");
        }
        assert!(managed_path("config/sodium/opciones.json").is_ok());
    }

    fn manifest_with(files: Vec<ManifestFile>) -> ServerManifest {
        ServerManifest {
            schema: 1,
            id: "lobby".into(),
            minecraft: "1.21.11".into(),
            loader: Loader {
                kind: "fabric".into(),
                version: "0.19.3".into(),
            },
            include_aureus_mod: true,
            exclusive_mods: true,
            memory: None,
            files,
        }
    }

    fn file(path: &str, bytes: &[u8], mode: FileMode) -> ManifestFile {
        ManifestFile {
            path: path.into(),
            url: format!("https://cdn.modrinth.com/{path}"),
            size: bytes.len() as u64,
            sha512: format!("{:x}", Sha512::digest(bytes)),
            mode,
            source: String::new(),
        }
    }

    #[test]
    fn plan_downloads_changes_retires_removed_and_sets_aside_foreign_mods() {
        let root = temp_root("plan");
        fs::write(root.join("mods/igual.jar"), b"igual").unwrap();
        fs::write(root.join("mods/viejo.jar"), b"viejo").unwrap();
        fs::write(root.join("mods/retirado.jar"), b"retirado").unwrap();
        fs::write(root.join("mods/del-jugador.jar"), b"jugador").unwrap();
        fs::write(
            root.join("mods/aureus-client-minecraft-1.21.11.jar"),
            b"aureus",
        )
        .unwrap();
        fs::write(root.join("mods/apagado.jar.disabled"), b"x").unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("config/teclas.txt"), b"mis teclas").unwrap();
        let mut previous = ManagedState::default();
        for (path, bytes) in [
            ("mods/retirado.jar", b"retirado".as_slice()),
            ("mods/viejo.jar", b"viejo"),
        ] {
            previous.files.insert(
                path.into(),
                ManagedFile {
                    sha512: format!("{:x}", Sha512::digest(bytes)),
                    mode: FileMode::Always,
                    size: 0,
                    modified: 0,
                },
            );
        }
        let manifest = manifest_with(vec![
            file("mods/igual.jar", b"igual", FileMode::Always),
            file("mods/viejo.jar", b"nuevo", FileMode::Always),
            file("mods/nuevo.jar", b"nuevo", FileMode::Always),
            file("config/teclas.txt", b"teclas del owner", FileMode::Once),
            file("config/server.toml", b"x", FileMode::Always),
        ]);
        let plan = plan_sync(
            &root,
            &manifest,
            &previous,
            &["aureus-client-minecraft-1.21.11.jar"],
        )
        .unwrap();
        let downloads: Vec<_> = plan
            .download
            .iter()
            .map(|item| item.path.as_str())
            .collect();
        assert_eq!(
            downloads,
            ["mods/viejo.jar", "mods/nuevo.jar", "config/server.toml"]
        );
        assert_eq!(plan.unchanged, ["mods/igual.jar", "config/teclas.txt"]);
        assert_eq!(plan.retire, ["mods/retirado.jar"]);
        assert_eq!(plan.disable, ["del-jugador.jar"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn non_exclusive_servers_leave_player_mods_alone() {
        let root = temp_root("shared");
        fs::write(root.join("mods/del-jugador.jar"), b"jugador").unwrap();
        let mut manifest = manifest_with(Vec::new());
        manifest.exclusive_mods = false;
        let plan = plan_sync(&root, &manifest, &ManagedState::default(), &[]).unwrap();
        assert!(plan.disable.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn applying_a_plan_without_downloads_retires_and_moves_aside() {
        let root = temp_root("apply");
        fs::write(root.join("mods/retirado.jar"), b"retirado").unwrap();
        fs::write(root.join("mods/editado.jar"), b"cambiado por el jugador").unwrap();
        fs::write(root.join("mods/del-jugador.jar"), b"jugador").unwrap();
        let mut previous = ManagedState::default();
        for (path, bytes) in [
            ("mods/retirado.jar", b"retirado".as_slice()),
            ("mods/editado.jar", b"original"),
        ] {
            previous.files.insert(
                path.into(),
                ManagedFile {
                    sha512: format!("{:x}", Sha512::digest(bytes)),
                    mode: FileMode::Always,
                    size: 0,
                    modified: 0,
                },
            );
        }
        write_state(&root, &previous).unwrap();
        let manifest = manifest_with(Vec::new());
        let plan = plan_sync(&root, &manifest, &previous, &[]).unwrap();
        let client = reqwest::Client::new();
        let cancel = AtomicBool::new(false);
        let outcome = tauri::async_runtime::block_on(apply_plan(
            &client,
            &root,
            &manifest,
            "x",
            plan,
            &cancel,
            &|_, _, _| {},
        ))
        .unwrap();
        assert_eq!(outcome.removed, 2);
        assert_eq!(outcome.disabled, ["del-jugador.jar"]);
        assert!(!root.join("mods/retirado.jar").exists());
        assert!(root.join("aureus-retirados/editado.jar").exists());
        assert!(root
            .join(DISABLED_MODS_DIR)
            .join("del-jugador.jar")
            .exists());
        assert!(read_state(&root).files.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn verifies_server_files_against_the_last_sync() {
        let root = temp_root("verify");
        assert_eq!(verify_server_files(&root).unwrap(), None);
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("mods/bien.jar"), b"bien").unwrap();
        fs::write(root.join("mods/cambiado.jar"), b"otro contenido").unwrap();
        fs::write(root.join("config/inicial.txt"), b"editado por el jugador").unwrap();
        fs::write(root.join("mods/del-jugador.jar"), b"propio").unwrap();
        let mut state = ManagedState {
            server_id: "lobby".into(),
            ..ManagedState::default()
        };
        for (path, bytes, mode) in [
            ("mods/bien.jar", b"bien".as_slice(), FileMode::Always),
            ("mods/cambiado.jar", b"original", FileMode::Always),
            ("mods/falta.jar", b"falta", FileMode::Always),
            ("config/inicial.txt", b"valor inicial", FileMode::Once),
        ] {
            state.files.insert(
                path.into(),
                ManagedFile {
                    sha512: format!("{:x}", Sha512::digest(bytes)),
                    mode,
                    size: 0,
                    modified: 0,
                },
            );
        }
        write_state(&root, &state).unwrap();
        let check = verify_server_files(&root).unwrap().unwrap();
        assert_eq!(check.verified, 2);
        assert_eq!(check.missing, ["mods/falta.jar"]);
        assert_eq!(check.modified, ["mods/cambiado.jar"]);
        assert_eq!(check.unmanaged_mods, ["del-jugador.jar"]);
        let _ = fs::remove_dir_all(root);
    }
}
