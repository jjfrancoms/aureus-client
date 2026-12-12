//! Activación de resource packs y shaders sin renombrar archivos.
//!
//! Minecraft decide qué resource packs están activos con la línea
//! `resourcePacks:` de `options.txt`, e Iris decide el shader con
//! `config/iris.properties`. Renombrar esos archivos solo los esconde, así
//! que el launcher edita esas configuraciones conservando el resto.

use std::{fs, path::Path};

pub fn pack_id(file_name: &str) -> String {
    format!("file/{file_name}")
}

fn read_pack_list(options: &str) -> Option<Vec<String>> {
    options
        .lines()
        .find_map(|line| line.strip_prefix("resourcePacks:"))
        .map(|value| serde_json::from_str(value).unwrap_or_default())
}

pub fn active_resource_packs(options: &str) -> Vec<String> {
    read_pack_list(options).unwrap_or_default()
}

/// Devuelve el `options.txt` con el pack activado (al final, prioridad más
/// alta) o desactivado. Mantiene el resto de líneas y el orden de los demás.
pub fn set_resource_pack(options: &str, file_name: &str, enabled: bool) -> String {
    let id = pack_id(file_name);
    let mut packs = read_pack_list(options).unwrap_or_else(|| vec!["vanilla".into()]);
    packs.retain(|pack| pack != &id);
    if enabled {
        packs.push(id.clone());
    }
    let line = format!(
        "resourcePacks:{}",
        serde_json::to_string(&packs).unwrap_or_else(|_| "[]".into())
    );
    let mut found = false;
    let mut lines: Vec<String> = options
        .lines()
        .filter_map(|existing| {
            if existing.starts_with("resourcePacks:") {
                found = true;
                Some(line.clone())
            } else if existing.starts_with("incompatibleResourcePacks:") && !enabled {
                let mut incompatible: Vec<String> = serde_json::from_str(
                    existing.trim_start_matches("incompatibleResourcePacks:"),
                )
                .unwrap_or_default();
                incompatible.retain(|pack| pack != &id);
                Some(format!(
                    "incompatibleResourcePacks:{}",
                    serde_json::to_string(&incompatible).unwrap_or_else(|_| "[]".into())
                ))
            } else {
                Some(existing.to_string())
            }
        })
        .collect();
    if !found {
        lines.push(line);
    }
    format!("{}\n", lines.join("\n"))
}

fn property<'a>(properties: &'a str, key: &str) -> Option<&'a str> {
    properties.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    })
}

pub fn active_shader(properties: &str) -> Option<String> {
    let enabled = property(properties, "enableShaders") != Some("false");
    let pack = property(properties, "shaderPack").filter(|value| !value.is_empty())?;
    enabled.then(|| pack.to_string())
}

/// Activa un shader (solo puede haber uno) o desactiva los shaders.
pub fn set_shader(properties: &str, file_name: &str, enabled: bool) -> String {
    let currently = property(properties, "shaderPack").unwrap_or("").to_string();
    let mut lines: Vec<String> = properties
        .lines()
        .filter(|line| {
            let key = line.split_once('=').map(|(name, _)| name.trim()).unwrap_or("");
            key != "enableShaders" && key != "shaderPack"
        })
        .map(str::to_string)
        .collect();
    if enabled {
        lines.push("enableShaders=true".into());
        lines.push(format!("shaderPack={file_name}"));
    } else {
        lines.push("enableShaders=false".into());
        lines.push(format!("shaderPack={currently}"));
    }
    format!("{}\n", lines.join("\n"))
}

pub fn update_text_file(path: &Path, change: impl FnOnce(&str) -> String) -> Result<(), String> {
    let current = fs::read_to_string(path).unwrap_or_default();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temporary = path.with_extension("aureus-tmp");
    fs::write(&temporary, change(&current)).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    fs::rename(temporary, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_packs_are_enabled_and_disabled_in_options() {
        let options = "fov:0.0\nresourcePacks:[\"vanilla\",\"file/a.zip\"]\nlang:es_es\n";
        let enabled = set_resource_pack(options, "b.zip", true);
        assert_eq!(
            active_resource_packs(&enabled),
            vec!["vanilla", "file/a.zip", "file/b.zip"]
        );
        assert!(enabled.contains("fov:0.0") && enabled.contains("lang:es_es"));
        let disabled = set_resource_pack(&enabled, "a.zip", false);
        assert_eq!(active_resource_packs(&disabled), vec!["vanilla", "file/b.zip"]);
        let created = set_resource_pack("", "c.zip", true);
        assert_eq!(active_resource_packs(&created), vec!["vanilla", "file/c.zip"]);
        let again = set_resource_pack(&created, "c.zip", true);
        assert_eq!(active_resource_packs(&again), vec!["vanilla", "file/c.zip"]);
    }

    #[test]
    fn only_one_shader_is_active() {
        let properties = "colorSpace=SRGB\nenableShaders=true\nshaderPack=Old.zip\n";
        assert_eq!(active_shader(properties).as_deref(), Some("Old.zip"));
        let switched = set_shader(properties, "Complementary.zip", true);
        assert_eq!(active_shader(&switched).as_deref(), Some("Complementary.zip"));
        assert!(switched.contains("colorSpace=SRGB"));
        assert_eq!(switched.matches("shaderPack=").count(), 1);
        let off = set_shader(&switched, "Complementary.zip", false);
        assert_eq!(active_shader(&off), None);
        assert_eq!(active_shader(""), None);
    }
}
