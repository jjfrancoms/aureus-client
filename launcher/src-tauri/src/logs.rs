//! Visor de registros y cierres de una instancia.
//!
//! El frontend nunca envía rutas: pide la lista de registros disponibles y
//! luego lee uno por su identificador, que se vuelve a resolver aquí. Antes de
//! devolver el texto se ocultan tokens de sesión y la carpeta personal del
//! usuario, para que copiar el registro y compartirlo sea seguro.

use crate::professional::{data_root, instance_root, validate_id};
use serde::Serialize;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Bytes máximos que se devuelven de un registro (se toma el final).
const MAX_LOG_BYTES: u64 = 512 * 1024;
const MAX_CRASH_REPORTS: usize = 10;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogFile {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub modified: u64,
    pub size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogContent {
    pub id: String,
    pub label: String,
    pub text: String,
    pub truncated: bool,
    pub size: u64,
}

fn modified_seconds(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn entry(id: String, label: String, kind: &str, path: &Path) -> Option<(LogFile, PathBuf)> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    Some((
        LogFile {
            id,
            label,
            kind: kind.into(),
            modified: modified_seconds(path),
            size: metadata.len(),
        },
        path.to_path_buf(),
    ))
}

/// Nombre de archivo del registro que escribe el launcher para una instancia.
pub fn launcher_log_name(instance_id: &str) -> String {
    format!("minecraft-{instance_id}-latest.log")
}

fn collect(
    instance_id: &str,
    launcher_logs: &Path,
    root: &Path,
) -> Vec<(LogFile, PathBuf)> {
    let mut output = Vec::new();
    if let Some(item) = entry(
        "launcher".into(),
        "Salida del juego (launcher)".into(),
        "launcher",
        &launcher_logs.join(launcher_log_name(instance_id)),
    ) {
        output.push(item);
    }
    if let Some(item) = entry(
        "latest".into(),
        "logs/latest.log".into(),
        "game",
        &root.join("logs").join("latest.log"),
    ) {
        output.push(item);
    }
    let mut crashes: Vec<(LogFile, PathBuf)> = Vec::new();
    for (folder, kind) in [("crash-reports", "crash"), ("", "jvm-crash")] {
        let directory = if folder.is_empty() {
            root.to_path_buf()
        } else {
            root.join(folder)
        };
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for item in entries.filter_map(Result::ok) {
            let name = item.file_name().to_string_lossy().into_owned();
            let accepted = if kind == "crash" {
                name.starts_with("crash-") && name.ends_with(".txt")
            } else {
                name.starts_with("hs_err_pid") && name.ends_with(".log")
            };
            if !accepted {
                continue;
            }
            let id = format!("{kind}:{name}");
            if let Some(found) = entry(id, name, kind, &item.path()) {
                crashes.push(found);
            }
        }
    }
    crashes.sort_by(|a, b| b.0.modified.cmp(&a.0.modified));
    crashes.truncate(MAX_CRASH_REPORTS);
    output.extend(crashes);
    output
}

fn locations(instance_id: &str) -> Result<(PathBuf, PathBuf), String> {
    validate_id(instance_id)?;
    Ok((data_root()?.join("logs"), instance_root(instance_id)?))
}

#[tauri::command]
pub fn list_game_logs(instance_id: String) -> Result<Vec<LogFile>, String> {
    let (launcher_logs, root) = locations(&instance_id)?;
    Ok(collect(&instance_id, &launcher_logs, &root)
        .into_iter()
        .map(|(file, _)| file)
        .collect())
}

fn read_tail(path: &Path) -> Result<(String, bool, u64), String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let truncated = size > MAX_LOG_BYTES;
    if truncated {
        file.seek(SeekFrom::Start(size - MAX_LOG_BYTES))
            .map_err(|e| e.to_string())?;
    }
    let mut bytes = Vec::new();
    file.take(MAX_LOG_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if truncated {
        // Descarta la primera línea, que suele quedar cortada.
        if let Some(index) = text.find('\n') {
            text.drain(..=index);
        }
    }
    Ok((text, truncated, size))
}

/// Reemplaza dentro de una palabra cualquier JWT (`eyJ...x.y.z`), como los
/// tokens de Xbox, Microsoft o Minecraft, aunque venga tras `clave=`.
fn hide_jwt(word: &str) -> String {
    let Some(start) = word.find("eyJ") else {
        return word.to_string();
    };
    let tail = &word[start..];
    let end = tail
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .unwrap_or(tail.len());
    let candidate = &tail[..end];
    if candidate.matches('.').count() >= 2 && candidate.len() > 40 {
        format!("{}[token oculto]{}", &word[..start], hide_jwt(&tail[end..]))
    } else {
        format!("{}{}", &word[..start + 3], hide_jwt(&tail[3..]))
    }
}

/// Oculta secretos y rutas personales en un registro.
pub fn redact(text: &str, secrets: &[String], home: Option<&Path>) -> String {
    let mut output = text.to_string();
    for secret in secrets.iter().filter(|secret| secret.len() >= 16) {
        output = output.replace(secret.as_str(), "[token oculto]");
    }
    if let Some(home) = home {
        let home = home.to_string_lossy();
        if home.len() > 3 {
            output = output.replace(home.as_ref(), "~");
        }
    }
    let mut lines = Vec::new();
    for line in output.lines() {
        let mut words: Vec<String> = Vec::new();
        let mut hide_next = false;
        for word in line.split(' ') {
            if hide_next && !word.is_empty() {
                words.push("[token oculto]".into());
                hide_next = false;
                continue;
            }
            if word == "--accessToken" {
                hide_next = true;
                words.push(word.into());
            } else {
                words.push(hide_jwt(word));
            }
        }
        lines.push(words.join(" "));
    }
    let mut result = lines.join("\n");
    if output.ends_with('\n') {
        result.push('\n');
    }
    result
}

pub fn read_game_log(
    instance_id: &str,
    log_id: &str,
    secrets: &[String],
) -> Result<LogContent, String> {
    let (launcher_logs, root) = locations(instance_id)?;
    let (file, path) = collect(instance_id, &launcher_logs, &root)
        .into_iter()
        .find(|(file, _)| file.id == log_id)
        .ok_or("Ese registro ya no existe; actualiza la lista")?;
    let (text, truncated, size) = read_tail(&path)?;
    Ok(LogContent {
        id: file.id,
        label: file.label,
        text: redact(&text, secrets, dirs::home_dir().as_deref()),
        truncated,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_hides_tokens_and_home_directory() {
        let jwt = format!("eyJhbGciOiJIUzI1NiJ9.{}.signature", "a".repeat(40));
        let text = format!(
            "[main] args --accessToken abcdefghijklmnopqrstu --username Steve\n\
             token={jwt}\n/home/steve/.minecraft/mods/sodium.jar\nsecret-session-value-123456\n"
        );
        let output = redact(
            &text,
            &["secret-session-value-123456".into()],
            Some(Path::new("/home/steve")),
        );
        assert!(!output.contains("abcdefghijklmnopqrstu"));
        assert!(!output.contains(&jwt));
        assert!(!output.contains("secret-session-value-123456"));
        assert!(!output.contains("/home/steve"));
        assert!(output.contains("~/.minecraft/mods/sodium.jar"));
        assert!(output.contains("--username Steve"));
        assert!(output.ends_with('\n'));
    }

    #[test]
    fn log_listing_only_exposes_known_files() {
        let base = std::env::temp_dir().join(format!(
            "aureus-logs-{}-{}",
            std::process::id(),
            modified_seconds(Path::new("."))
        ));
        let launcher_logs = base.join("logs");
        let root = base.join("instance");
        fs::create_dir_all(&launcher_logs).unwrap();
        fs::create_dir_all(root.join("logs")).unwrap();
        fs::create_dir_all(root.join("crash-reports")).unwrap();
        fs::write(launcher_logs.join(launcher_log_name("pvp")), "out").unwrap();
        fs::write(root.join("logs/latest.log"), "game").unwrap();
        fs::write(root.join("crash-reports/crash-2026-12-11_10.00.00-client.txt"), "crash").unwrap();
        fs::write(root.join("crash-reports/notes.txt"), "other").unwrap();
        fs::write(root.join("hs_err_pid42.log"), "jvm").unwrap();
        fs::write(root.join("options.txt"), "x").unwrap();
        let ids: Vec<String> = collect("pvp", &launcher_logs, &root)
            .into_iter()
            .map(|(file, _)| file.id)
            .collect();
        assert!(ids.contains(&"launcher".to_string()));
        assert!(ids.contains(&"latest".to_string()));
        assert!(ids.contains(&"crash:crash-2026-12-11_10.00.00-client.txt".to_string()));
        assert!(ids.contains(&"jvm-crash:hs_err_pid42.log".to_string()));
        assert_eq!(ids.len(), 4);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn long_logs_are_truncated_from_the_start() {
        let path = std::env::temp_dir().join(format!("aureus-tail-{}.log", std::process::id()));
        let line = "x".repeat(99) + "\n";
        fs::write(&path, line.repeat(((MAX_LOG_BYTES / 100) + 50) as usize) + "FIN\n").unwrap();
        let (text, truncated, _) = read_tail(&path).unwrap();
        assert!(truncated);
        assert!(text.ends_with("FIN\n"));
        assert!(text.len() as u64 <= MAX_LOG_BYTES);
        fs::remove_file(path).unwrap();
    }
}
