//! Panel de owner: edita la carpeta `network/` del repositorio desde el
//! launcher y la publica con un solo commit. La firma la sigue haciendo la
//! Action "Publish server network" con el secreto de GitHub; el launcher nunca
//! ve la clave privada.
//!
//! El acceso a GitHub es un token de grano fino que el owner pega una vez y se
//! guarda en el llavero del sistema. Solo se acepta si puede escribir en el
//! repositorio de la red, así que en el launcher de un jugador no sirve.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

use crate::network::NetworkConfig;

const API: &str = "https://api.github.com";
const KEYRING_SERVICE: &str = "Aureus Launcher Owner";
const KEYRING_ACCOUNT: &str = "github-token";
const NETWORK_DIR: &str = "network";
const WORKFLOW_FILE: &str = "network.yml";
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
/// Un fondo en video (MP4 o WebM) puede pesar más que una imagen.
const MAX_VIDEO_BYTES: usize = 10 * 1024 * 1024;
const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;
const MAX_UPLOAD_BYTES: usize = 95 * 1024 * 1024;
const MANAGED_ROOTS: [&str; 4] = ["mods", "config", "resourcepacks", "shaderpacks"];

fn keyring_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT).map_err(|error| error.to_string())
}

fn stored_token() -> Option<String> {
    keyring_entry()
        .ok()?
        .get_password()
        .ok()
        .filter(|token| !token.trim().is_empty())
}

fn repository() -> Result<String, String> {
    let config = NetworkConfig::embedded()?;
    let repo = config.repository.unwrap_or_default().trim().to_string();
    if !valid_repository(&repo) {
        return Err("Este launcher no tiene configurado el repositorio de la red".into());
    }
    Ok(repo)
}

pub fn valid_repository(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let ok = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    ok(owner) && ok(name)
}

fn client(token: &str) -> Result<reqwest::Client, String> {
    let mut headers = HeaderMap::new();
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    headers.insert(
        "X-GitHub-Api-Version",
        HeaderValue::from_static("2022-11-28"),
    );
    let mut auth = HeaderValue::from_str(&format!("Bearer {}", token.trim()))
        .map_err(|_| "El acceso de GitHub tiene caracteres no válidos".to_string())?;
    auth.set_sensitive(true);
    headers.insert(AUTHORIZATION, auth);
    reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .default_headers(headers)
        .https_only(true)
        .build()
        .map_err(|error| error.to_string())
}

async fn github(
    client: &reqwest::Client,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let mut request = client.request(method, format!("{API}{path}"));
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("No se pudo conectar con GitHub: {error}"))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        let message = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|value| value["message"].as_str().map(str::to_string))
            .unwrap_or_default();
        return Err(match status.as_u16() {
            401 => "GitHub no aceptó el acceso: puede haber vencido o estar revocado".into(),
            403 | 404 => format!(
                "El acceso de GitHub no tiene permiso para esto ({}). {message}",
                status.as_u16()
            ),
            409 | 422 => format!("GitHub rechazó el cambio: {message}"),
            _ => format!("GitHub respondió {}: {message}", status.as_u16()),
        });
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|error| format!("Respuesta de GitHub no válida: {error}"))
}

async fn get(client: &reqwest::Client, path: &str) -> Result<Value, String> {
    github(client, reqwest::Method::GET, path, None).await
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OwnerStatus {
    connected: bool,
    login: Option<String>,
    repository: Option<String>,
    error: Option<String>,
}

async fn check_access(client: &reqwest::Client, repo: &str) -> Result<String, String> {
    let user = get(client, "/user").await?;
    let login = user["login"].as_str().unwrap_or_default().to_string();
    let info = get(client, &format!("/repos/{repo}")).await?;
    if info["permissions"]["push"].as_bool() != Some(true) {
        return Err(format!(
            "Ese acceso de GitHub no puede escribir en {repo}. Dale permiso de contenido (lectura y escritura) a ese repositorio."
        ));
    }
    Ok(login)
}

#[tauri::command]
pub async fn owner_status() -> OwnerStatus {
    let repo = repository().ok();
    let Some(token) = stored_token() else {
        return OwnerStatus {
            repository: repo,
            ..OwnerStatus::default()
        };
    };
    let Some(repo) = repo else {
        return OwnerStatus::default();
    };
    let result = match client(&token) {
        Ok(client) => check_access(&client, &repo).await,
        Err(error) => Err(error),
    };
    match result {
        Ok(login) => OwnerStatus {
            connected: true,
            login: Some(login),
            repository: Some(repo),
            error: None,
        },
        Err(error) => OwnerStatus {
            connected: false,
            login: None,
            repository: Some(repo),
            error: Some(error),
        },
    }
}

#[tauri::command]
pub async fn owner_connect(token: String) -> Result<OwnerStatus, String> {
    let token = token.trim().to_string();
    if token.is_empty() || token.len() > 512 || token.chars().any(char::is_whitespace) {
        return Err("Pega el token de GitHub completo, sin espacios".into());
    }
    let repo = repository()?;
    let login = check_access(&client(&token)?, &repo).await?;
    keyring_entry()?
        .set_password(&token)
        .map_err(|error| format!("No se pudo guardar el acceso en el llavero: {error}"))?;
    Ok(OwnerStatus {
        connected: true,
        login: Some(login),
        repository: Some(repo),
        error: None,
    })
}

#[tauri::command]
pub fn owner_disconnect() -> Result<(), String> {
    match keyring_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

fn connected_client() -> Result<(reqwest::Client, String), String> {
    let token = stored_token().ok_or("Conecta tu GitHub en Ajustes para usar el panel de owner")?;
    Ok((client(&token)?, repository()?))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerFile {
    path: String,
    size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerServer {
    id: String,
    config: Value,
    files: Vec<OwnerFile>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerRun {
    status: String,
    conclusion: Option<String>,
    created_at: Option<String>,
    url: Option<String>,
    head_sha: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerNetwork {
    branch: String,
    base_sha: String,
    network: Value,
    servers: Vec<OwnerServer>,
    branding_files: Vec<OwnerFile>,
    last_run: Option<OwnerRun>,
}

fn run_from(value: &Value) -> OwnerRun {
    let text = |key: &str| value[key].as_str().map(str::to_string);
    OwnerRun {
        status: text("status").unwrap_or_else(|| "queued".into()),
        conclusion: text("conclusion"),
        created_at: text("created_at"),
        url: text("html_url"),
        head_sha: text("head_sha"),
    }
}

async fn read_json_file(
    client: &reqwest::Client,
    repo: &str,
    sha: &str,
    path: &str,
) -> Result<Value, String> {
    let blob = get(client, &format!("/repos/{repo}/git/blobs/{sha}")).await?;
    let content = blob["content"]
        .as_str()
        .unwrap_or_default()
        .replace('\n', "");
    let bytes = STANDARD
        .decode(content)
        .map_err(|_| format!("{path} no se pudo leer"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("{path} no es JSON válido: {error}"))
}

#[tauri::command]
pub async fn owner_load() -> Result<OwnerNetwork, String> {
    let (client, repo) = connected_client()?;
    let info = get(&client, &format!("/repos/{repo}")).await?;
    let branch = info["default_branch"]
        .as_str()
        .unwrap_or("main")
        .to_string();
    let reference = get(&client, &format!("/repos/{repo}/git/ref/heads/{branch}")).await?;
    let base_sha = reference["object"]["sha"]
        .as_str()
        .ok_or("GitHub no devolvió la rama principal")?
        .to_string();
    let tree = get(
        &client,
        &format!("/repos/{repo}/git/trees/{base_sha}?recursive=1"),
    )
    .await?;
    if tree["truncated"].as_bool() == Some(true) {
        return Err("El repositorio es demasiado grande para leerlo de una vez".into());
    }
    let prefix = format!("{NETWORK_DIR}/");
    let mut network_sha = None;
    let mut server_json: BTreeMap<String, String> = BTreeMap::new();
    let mut server_files: BTreeMap<String, Vec<OwnerFile>> = BTreeMap::new();
    let mut branding_files = Vec::new();
    for entry in tree["tree"].as_array().cloned().unwrap_or_default() {
        if entry["type"].as_str() != Some("blob") {
            continue;
        }
        let Some(path) = entry["path"].as_str().and_then(|p| p.strip_prefix(&prefix)) else {
            continue;
        };
        let sha = entry["sha"].as_str().unwrap_or_default().to_string();
        let size = entry["size"].as_u64().unwrap_or(0);
        if path == "network.json" {
            network_sha = Some(sha);
        } else if let Some(name) = path.strip_prefix("branding/") {
            if is_image(name) {
                branding_files.push(OwnerFile {
                    path: path.to_string(),
                    size,
                });
            }
        } else if let Some(rest) = path.strip_prefix("servers/") {
            let Some((id, inner)) = rest.split_once('/') else {
                continue;
            };
            if id.starts_with('_') {
                continue;
            }
            if inner == "server.json" {
                server_json.insert(id.to_string(), sha);
            } else if !is_placeholder(inner) {
                server_files
                    .entry(id.to_string())
                    .or_default()
                    .push(OwnerFile {
                        path: inner.to_string(),
                        size,
                    });
            }
        }
    }
    let network = match network_sha {
        Some(sha) => read_json_file(&client, &repo, &sha, "network/network.json").await?,
        None => json!({ "name": "Mi Red", "branding": {}, "news": [] }),
    };
    let mut servers = Vec::new();
    for (id, sha) in server_json {
        let config = read_json_file(
            &client,
            &repo,
            &sha,
            &format!("network/servers/{id}/server.json"),
        )
        .await?;
        let files = server_files.remove(&id).unwrap_or_default();
        servers.push(OwnerServer { id, config, files });
    }
    let last_run = get(
        &client,
        &format!("/repos/{repo}/actions/workflows/{WORKFLOW_FILE}/runs?branch={branch}&per_page=1"),
    )
    .await
    .ok()
    .and_then(|runs| runs["workflow_runs"].get(0).map(run_from));
    Ok(OwnerNetwork {
        branch,
        base_sha,
        network,
        servers,
        branding_files,
        last_run,
    })
}

/// Logo y fondo: imágenes (también GIF y WebP animado) o video para el fondo.
fn is_image(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif"]
        .iter()
        .any(|ext| lower.ends_with(ext))
        || is_video(name)
}

fn is_video(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".mp4") || lower.ends_with(".webm")
}

fn is_placeholder(inner: &str) -> bool {
    let name = inner
        .rsplit('/')
        .next()
        .unwrap_or(inner)
        .to_ascii_lowercase();
    name.starts_with("leeme") || name.starts_with("readme") || name == ".gitkeep"
}

pub fn valid_server_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Comprueba una ruta relativa a `network/` que el panel quiere escribir o
/// borrar. Solo acepta las carpetas que el generador publica.
pub fn validate_upload_path(path: &str) -> Result<(), String> {
    let bad = || format!("Ruta no permitida: {path}");
    if path.is_empty()
        || path.len() > 240
        || path.contains('\\')
        || path.starts_with('/')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(bad());
    }
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["branding", name] if is_image(name) => Ok(()),
        ["servers", id, "branding", name] if valid_server_id(id) && is_image(name) => Ok(()),
        ["servers", id, kind, root, _, ..]
            if valid_server_id(id)
                && matches!(*kind, "files" | "defaults")
                && MANAGED_ROOTS.contains(root) =>
        {
            Ok(())
        }
        _ => Err(bad()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerUpload {
    path: String,
    content_base64: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerServerChange {
    id: String,
    config: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerPublishRequest {
    base_sha: String,
    network: Value,
    servers: Vec<OwnerServerChange>,
    #[serde(default)]
    deleted_servers: Vec<String>,
    #[serde(default)]
    uploads: Vec<OwnerUpload>,
    #[serde(default)]
    removed_files: Vec<String>,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerPublishResult {
    commit_sha: String,
    commit_url: Option<String>,
}

fn non_empty(value: &Value, key: &str, max: usize) -> bool {
    value[key]
        .as_str()
        .map(|text| !text.trim().is_empty() && text.trim().chars().count() <= max)
        .unwrap_or(false)
}

/// Validación básica antes de subir; la completa la hace el generador en la
/// Action, que falla sin publicar nada si algo no cuadra.
pub fn validate_request(request: &OwnerPublishRequest) -> Result<(), String> {
    if !request.network.is_object() || !non_empty(&request.network, "name", 48) {
        return Err("La red necesita un nombre de hasta 48 caracteres".into());
    }
    let mut ids = BTreeSet::new();
    for server in &request.servers {
        if !valid_server_id(&server.id) {
            return Err(format!(
                "Identificador no válido: {}. Usa minúsculas, números y guiones",
                server.id
            ));
        }
        if !ids.insert(server.id.clone()) {
            return Err(format!("El servidor {} está repetido", server.id));
        }
        let config = &server.config;
        if !config.is_object() || !non_empty(config, "name", 48) {
            return Err(format!(
                "{}: falta el nombre (máx. 48 caracteres)",
                server.id
            ));
        }
        let address = config["address"].as_str().unwrap_or_default().trim();
        if address.is_empty() || address.chars().any(char::is_whitespace) {
            return Err(format!("{}: falta la dirección del servidor", server.id));
        }
        if !non_empty(config, "minecraft", 32) {
            return Err(format!("{}: falta la versión de Minecraft", server.id));
        }
    }
    if ids.is_empty() {
        return Err("La red necesita al menos un servidor".into());
    }
    for id in &request.deleted_servers {
        if !valid_server_id(id) || ids.contains(id) {
            return Err(format!("No se puede borrar el servidor {id}"));
        }
    }
    let mut total = 0usize;
    for upload in &request.uploads {
        validate_upload_path(&upload.path)?;
        let size = upload.content_base64.len() / 4 * 3;
        let limit = if upload.path.contains("/branding/") || upload.path.starts_with("branding/") {
            if is_video(&upload.path) {
                MAX_VIDEO_BYTES
            } else {
                MAX_IMAGE_BYTES
            }
        } else {
            MAX_FILE_BYTES
        };
        if size > limit + 3 {
            return Err(format!("{} es demasiado grande", upload.path));
        }
        total += size;
    }
    if total > MAX_UPLOAD_BYTES {
        return Err("Sube como máximo 95 MB por publicación".into());
    }
    for path in &request.removed_files {
        validate_upload_path(path)?;
    }
    let message = request.message.trim();
    if message.is_empty() || message.len() > 200 {
        return Err("Falta la descripción del cambio".into());
    }
    Ok(())
}

fn pretty(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(value)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn owner_publish(request: OwnerPublishRequest) -> Result<OwnerPublishResult, String> {
    validate_request(&request)?;
    let (client, repo) = connected_client()?;
    let info = get(&client, &format!("/repos/{repo}")).await?;
    let branch = info["default_branch"]
        .as_str()
        .unwrap_or("main")
        .to_string();
    let reference = get(&client, &format!("/repos/{repo}/git/ref/heads/{branch}")).await?;
    let head = reference["object"]["sha"].as_str().unwrap_or_default();
    if head != request.base_sha {
        return Err(
            "La red cambió en GitHub desde que abriste el panel. Vuelve a cargarla y repite tus cambios."
                .into(),
        );
    }
    let commit = get(&client, &format!("/repos/{repo}/git/commits/{head}")).await?;
    let base_tree = commit["tree"]["sha"]
        .as_str()
        .unwrap_or_default()
        .to_string();

    let mut entries: Vec<Value> = Vec::new();
    let mut touched = BTreeSet::new();
    let mut file = |path: String, extra: Value, entries: &mut Vec<Value>| {
        touched.insert(path.clone());
        let mut entry = json!({ "path": path, "mode": "100644", "type": "blob" });
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            entry[key] = value;
        }
        entries.push(entry);
    };
    file(
        format!("{NETWORK_DIR}/network.json"),
        json!({ "content": pretty(&request.network)? }),
        &mut entries,
    );
    for server in &request.servers {
        file(
            format!("{NETWORK_DIR}/servers/{}/server.json", server.id),
            json!({ "content": pretty(&server.config)? }),
            &mut entries,
        );
    }
    for upload in &request.uploads {
        let blob = github(
            &client,
            reqwest::Method::POST,
            &format!("/repos/{repo}/git/blobs"),
            Some(json!({ "content": upload.content_base64, "encoding": "base64" })),
        )
        .await?;
        let sha = blob["sha"].as_str().ok_or("GitHub no guardó un archivo")?;
        file(
            format!("{NETWORK_DIR}/{}", upload.path),
            json!({ "sha": sha }),
            &mut entries,
        );
    }
    let mut removals: Vec<String> = request
        .removed_files
        .iter()
        .map(|path| format!("{NETWORK_DIR}/{path}"))
        .collect();
    if !request.deleted_servers.is_empty() {
        let tree = get(
            &client,
            &format!("/repos/{repo}/git/trees/{head}?recursive=1"),
        )
        .await?;
        for entry in tree["tree"].as_array().cloned().unwrap_or_default() {
            let Some(path) = entry["path"].as_str() else {
                continue;
            };
            if entry["type"].as_str() != Some("blob") {
                continue;
            }
            for id in &request.deleted_servers {
                if path.starts_with(&format!("{NETWORK_DIR}/servers/{id}/")) {
                    removals.push(path.to_string());
                }
            }
        }
    }
    for path in removals {
        if !touched.contains(&path) {
            entries.push(
                json!({ "path": path, "mode": "100644", "type": "blob", "sha": Value::Null }),
            );
        }
    }
    let new_tree = github(
        &client,
        reqwest::Method::POST,
        &format!("/repos/{repo}/git/trees"),
        Some(json!({ "base_tree": base_tree, "tree": entries })),
    )
    .await?;
    let tree_sha = new_tree["sha"].as_str().ok_or("GitHub no creó el árbol")?;
    let new_commit = github(
        &client,
        reqwest::Method::POST,
        &format!("/repos/{repo}/git/commits"),
        Some(json!({
            "message": format!("Red: {}", request.message.trim()),
            "tree": tree_sha,
            "parents": [head],
        })),
    )
    .await?;
    let commit_sha = new_commit["sha"]
        .as_str()
        .ok_or("GitHub no creó el commit")?
        .to_string();
    github(
        &client,
        reqwest::Method::PATCH,
        &format!("/repos/{repo}/git/refs/heads/{branch}"),
        Some(json!({ "sha": commit_sha, "force": false })),
    )
    .await?;
    Ok(OwnerPublishResult {
        commit_url: new_commit["html_url"].as_str().map(str::to_string),
        commit_sha,
    })
}

#[tauri::command]
pub async fn owner_publish_status(commit_sha: String) -> Result<Option<OwnerRun>, String> {
    if commit_sha.len() != 40 || !commit_sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Commit no válido".into());
    }
    let (client, repo) = connected_client()?;
    let runs = get(
        &client,
        &format!(
            "/repos/{repo}/actions/workflows/{WORKFLOW_FILE}/runs?head_sha={commit_sha}&per_page=1"
        ),
    )
    .await?;
    Ok(runs["workflow_runs"].get(0).map(run_from))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModVersion {
    id: String,
    version_number: String,
    version_type: String,
    date_published: String,
}

/// Versiones de un mod de Modrinth para Fabric y la versión de Minecraft del
/// servidor, para fijar una en vez de "latest".
#[tauri::command]
pub async fn owner_mod_versions(
    project: String,
    minecraft: String,
) -> Result<Vec<ModVersion>, String> {
    let project = project.trim();
    if project.is_empty()
        || project.len() > 64
        || !project
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err("Proyecto de Modrinth no válido".into());
    }
    let loaders = serde_json::to_string(&["fabric"]).map_err(|e| e.to_string())?;
    let games = serde_json::to_string(&[minecraft.trim()]).map_err(|e| e.to_string())?;
    let versions: Vec<Value> = reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .build()
        .map_err(|e| e.to_string())?
        .get(format!(
            "https://api.modrinth.com/v2/project/{project}/version"
        ))
        .query(&[("loaders", loaders), ("game_versions", games)])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let mut list: Vec<ModVersion> = versions
        .iter()
        .map(|v| ModVersion {
            id: v["id"].as_str().unwrap_or_default().into(),
            version_number: v["version_number"].as_str().unwrap_or_default().into(),
            version_type: v["version_type"].as_str().unwrap_or_default().into(),
            date_published: v["date_published"].as_str().unwrap_or_default().into(),
        })
        .collect();
    list.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    list.truncate(30);
    Ok(list)
}

fn public_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("Aureus-Launcher/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

fn valid_project(project: &str) -> bool {
    !project.is_empty()
        && project.len() <= 64
        && project
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn valid_game_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 32
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderVersion {
    version: String,
    stable: bool,
}

/// Versiones de Fabric Loader que existen para una versión de Minecraft, de la
/// más nueva a la más vieja, para elegirla de una lista en el editor.
#[tauri::command]
pub async fn owner_loader_versions(minecraft: String) -> Result<Vec<LoaderVersion>, String> {
    let minecraft = minecraft.trim();
    if !valid_game_version(minecraft) {
        return Err("Versión de Minecraft no válida".into());
    }
    let list: Vec<Value> = public_client()?
        .get(format!(
            "https://meta.fabricmc.net/v2/versions/loader/{minecraft}"
        ))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(loader_versions(&list))
}

fn loader_versions(list: &[Value]) -> Vec<LoaderVersion> {
    list.iter()
        .filter_map(|item| {
            Some(LoaderVersion {
                version: item["loader"]["version"].as_str()?.to_string(),
                stable: item["loader"]["stable"].as_bool().unwrap_or(false),
            })
        })
        .take(40)
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModProject {
    slug: String,
    title: String,
    icon_url: Option<String>,
}

/// Nombre e icono de los mods de la lista, que en la configuración solo se
/// guardan por su identificador.
#[tauri::command]
pub async fn owner_mod_projects(projects: Vec<String>) -> Result<Vec<ModProject>, String> {
    let projects: Vec<&str> = projects
        .iter()
        .map(|p| p.trim())
        .filter(|p| valid_project(p))
        .take(100)
        .collect();
    if projects.is_empty() {
        return Ok(Vec::new());
    }
    let ids = serde_json::to_string(&projects).map_err(|e| e.to_string())?;
    let list: Vec<Value> = public_client()?
        .get("https://api.modrinth.com/v2/projects")
        .query(&[("ids", ids)])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(mod_projects(&list))
}

fn mod_projects(list: &[Value]) -> Vec<ModProject> {
    list.iter()
        .filter_map(|item| {
            Some(ModProject {
                slug: item["slug"].as_str()?.to_string(),
                title: item["title"].as_str()?.to_string(),
                // Solo iconos del CDN de Modrinth, que es lo que permite la CSP.
                icon_url: item["icon_url"]
                    .as_str()
                    .filter(|url| url.starts_with("https://cdn.modrinth.com/"))
                    .map(str::to_string),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(servers: Vec<(&str, Value)>) -> OwnerPublishRequest {
        OwnerPublishRequest {
            base_sha: "0".repeat(40),
            network: json!({ "name": "Mi Red" }),
            servers: servers
                .into_iter()
                .map(|(id, config)| OwnerServerChange {
                    id: id.into(),
                    config,
                })
                .collect(),
            deleted_servers: vec![],
            uploads: vec![],
            removed_files: vec![],
            message: "Cambios".into(),
        }
    }

    fn server() -> Value {
        json!({ "name": "Survival", "address": "play.example.net", "minecraft": "1.21.11" })
    }

    #[test]
    fn repository_format() {
        assert!(valid_repository("jjfrancoms/aureus-client"));
        assert!(!valid_repository("jjfrancoms"));
        assert!(!valid_repository("a/b/c"));
        assert!(!valid_repository("../x"));
        assert!(!valid_repository("a b/c"));
    }

    #[test]
    fn upload_paths_stay_inside_managed_folders() {
        assert!(validate_upload_path("branding/logo.png").is_ok());
        assert!(validate_upload_path("servers/survival/branding/bg.webp").is_ok());
        assert!(validate_upload_path("servers/survival/files/mods/x.jar").is_ok());
        assert!(validate_upload_path("servers/survival/defaults/config/a/b.toml").is_ok());
        for bad in [
            "network.json",
            "servers/survival/server.json",
            "servers/survival/files/saves/x",
            "servers/survival/files/mods",
            "servers/../files/mods/x.jar",
            "servers/Survival/files/mods/x.jar",
            "branding/logo.exe",
            "/branding/logo.png",
            "servers/s/files/mods//x.jar",
            "servers/s\\files/mods/x.jar",
        ] {
            assert!(validate_upload_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn request_validation() {
        assert!(validate_request(&request(vec![("survival", server())])).is_ok());
        assert!(validate_request(&request(vec![])).is_err());
        assert!(validate_request(&request(vec![("Bad Id", server())])).is_err());
        assert!(validate_request(&request(vec![("a", server()), ("a", server())])).is_err());
        let mut no_address = server();
        no_address["address"] = json!("");
        assert!(validate_request(&request(vec![("survival", no_address)])).is_err());
        let mut deleting_kept = request(vec![("survival", server())]);
        deleting_kept.deleted_servers = vec!["survival".into()];
        assert!(validate_request(&deleting_kept).is_err());
        let mut big = request(vec![("survival", server())]);
        big.uploads = vec![OwnerUpload {
            path: "branding/logo.png".into(),
            content_base64: "A".repeat(4 * 1024 * 1024),
        }];
        assert!(validate_request(&big).is_err());
    }

    #[test]
    fn loader_and_project_lists_are_read() {
        let loaders = loader_versions(&[
            json!({ "loader": { "version": "0.19.3", "stable": true } }),
            json!({ "loader": { "version": "0.19.4-beta", "stable": false } }),
            json!({ "nothing": true }),
        ]);
        assert_eq!(loaders.len(), 2);
        assert!(loaders[0].stable && !loaders[1].stable);
        let projects = mod_projects(&[
            json!({ "slug": "sodium", "title": "Sodium", "icon_url": "https://cdn.modrinth.com/data/a/icon.png" }),
            json!({ "slug": "x", "title": "X", "icon_url": "http://evil.example/icon.png" }),
        ]);
        assert_eq!(projects[0].icon_url.as_deref(), Some("https://cdn.modrinth.com/data/a/icon.png"));
        assert!(projects[1].icon_url.is_none());
        assert!(valid_game_version("1.21.11") && !valid_game_version("1.21/../x"));
        assert!(valid_project("fabric-api") && !valid_project("a b"));
    }
}
