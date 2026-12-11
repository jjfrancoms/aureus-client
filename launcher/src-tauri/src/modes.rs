//! Perfiles por modo de juego (Bedwars, UHC, práctica).
//!
//! Cada modo guarda su propio HUD (campos de `config/aureus-client.json`) y
//! sus keybinds (líneas `key_*` de `options.txt`). Aplicar un modo solo
//! reemplaza esas partes y conserva el resto de la configuración.

use crate::content::update_text_file;
use crate::professional::instance_root;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, fs, path::PathBuf};

const MAX_KEYBINDS: usize = 300;

struct BuiltInMode {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    hud: &'static [(&'static str, bool)],
}

const MODES: &[BuiltInMode] = &[
    BuiltInMode {
        id: "bedwars",
        label: "Bedwars",
        description: "Contadores de recursos, armadura y efectos; sin coordenadas.",
        hud: &[
            ("showItemCounters", true),
            ("showArmor", true),
            ("showEffects", true),
            ("showPing", true),
            ("showCps", true),
            ("showCoordinates", false),
            ("showBiome", false),
            ("showDirection", false),
            ("showKeystrokes", false),
        ],
    },
    BuiltInMode {
        id: "uhc",
        label: "UHC",
        description: "Coordenadas, dirección y bioma para moverte; armadura y efectos.",
        hud: &[
            ("showCoordinates", true),
            ("showDirection", true),
            ("showBiome", true),
            ("showArmor", true),
            ("showEffects", true),
            ("showItemCounters", true),
            ("showCps", false),
            ("showKeystrokes", false),
        ],
    },
    BuiltInMode {
        id: "practica",
        label: "Práctica",
        description: "CPS, teclas y cooldown de ataque para entrenar combate.",
        hud: &[
            ("showCps", true),
            ("showKeystrokes", true),
            ("showAttackCooldown", true),
            ("showArmor", true),
            ("showCoordinates", false),
            ("showItemCounters", false),
            ("showBiome", false),
            ("showDirection", false),
        ],
    },
];

/// Campos del HUD que pertenecen a un modo (no rendimiento ni perfiles).
const HUD_KEYS: &[&str] = &[
    "showFps",
    "showFrameTime",
    "showSessionMetrics",
    "showCps",
    "showKeystrokes",
    "showPing",
    "showCoordinates",
    "showAttackCooldown",
    "showArmor",
    "showEffects",
    "showMemory",
    "showItemCounters",
    "showBiome",
    "showDirection",
    "compactHud",
    "hudX",
    "hudY",
    "keysXPercent",
    "keysY",
    "combatX",
    "combatY",
    "itemsX",
    "itemsYPercent",
    "hudOpacity",
    "hudScalePercent",
    "hudElementStyles",
];

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct SavedMode {
    schema_version: u32,
    hud: Map<String, Value>,
    keybinds: BTreeMap<String, String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameMode {
    pub id: String,
    pub label: String,
    pub description: String,
    pub customized: bool,
    pub keybind_count: usize,
    pub active: bool,
}

fn built_in(id: &str) -> Result<&'static BuiltInMode, String> {
    MODES
        .iter()
        .find(|mode| mode.id == id)
        .ok_or_else(|| "Modo de juego desconocido".to_string())
}

fn modes_dir(instance_id: &str) -> Result<PathBuf, String> {
    Ok(instance_root(instance_id)?.join("aureus-modes"))
}

fn config_path(instance_id: &str) -> Result<PathBuf, String> {
    Ok(instance_root(instance_id)?.join("config").join("aureus-client.json"))
}

fn read_saved(instance_id: &str, id: &str) -> Option<SavedMode> {
    let path = modes_dir(instance_id).ok()?.join(format!("{id}.json"));
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn active_mode(instance_id: &str) -> Option<String> {
    fs::read_to_string(modes_dir(instance_id).ok()?.join("active.txt"))
        .ok()
        .map(|value| value.trim().to_string())
}

/// Nombre del modo activo de la instancia, para mostrarlo (p. ej. en Discord).
pub fn active_mode_label(instance_id: &str) -> Option<String> {
    let active = active_mode(instance_id)?;
    built_in(&active).ok().map(|mode| mode.label.to_string())
}

fn valid_keybind(key: &str, value: &str) -> bool {
    let key_ok = key.starts_with("key_")
        && key.len() <= 120
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    let value_ok = value.len() <= 80
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':'));
    key_ok && value_ok
}

pub fn keybinds_from_options(options: &str) -> BTreeMap<String, String> {
    options
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(key, value)| valid_keybind(key, value))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .take(MAX_KEYBINDS)
        .collect()
}

pub fn apply_keybinds(options: &str, keybinds: &BTreeMap<String, String>) -> String {
    let mut pending = keybinds.clone();
    let mut lines: Vec<String> = options
        .lines()
        .map(|line| match line.split_once(':') {
            Some((key, _)) if pending.contains_key(key) => {
                let value = pending.remove(key).unwrap_or_default();
                format!("{key}:{value}")
            }
            _ => line.to_string(),
        })
        .collect();
    lines.extend(pending.into_iter().map(|(key, value)| format!("{key}:{value}")));
    format!("{}\n", lines.join("\n"))
}

pub fn hud_subset(config: &Value) -> Map<String, Value> {
    HUD_KEYS
        .iter()
        .filter_map(|key| config.get(*key).map(|value| (key.to_string(), value.clone())))
        .collect()
}

/// Fusiona el HUD del modo sobre la configuración existente del mod.
pub fn merge_hud(config: &Value, hud: &Map<String, Value>) -> Value {
    let mut merged = config.as_object().cloned().unwrap_or_default();
    for (key, value) in hud {
        if HUD_KEYS.contains(&key.as_str()) {
            merged.insert(key.clone(), value.clone());
        }
    }
    Value::Object(merged)
}

fn default_hud(mode: &BuiltInMode) -> Map<String, Value> {
    mode.hud
        .iter()
        .map(|(key, value)| (key.to_string(), Value::Bool(*value)))
        .collect()
}

#[tauri::command]
pub fn list_game_modes(instance_id: String) -> Result<Vec<GameMode>, String> {
    instance_root(&instance_id)?;
    let active = active_mode(&instance_id);
    Ok(MODES
        .iter()
        .map(|mode| {
            let saved = read_saved(&instance_id, mode.id);
            GameMode {
                id: mode.id.into(),
                label: mode.label.into(),
                description: mode.description.into(),
                customized: saved.is_some(),
                keybind_count: saved.map(|item| item.keybinds.len()).unwrap_or(0),
                active: active.as_deref() == Some(mode.id),
            }
        })
        .collect())
}

/// Guarda el HUD y los keybinds actuales de la instancia en el modo.
#[tauri::command]
pub fn save_game_mode(instance_id: String, mode: String) -> Result<String, String> {
    let definition = built_in(&mode)?;
    let root = instance_root(&instance_id)?;
    let config: Value = fs::read(config_path(&instance_id)?)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null);
    let saved = SavedMode {
        schema_version: 1,
        hud: hud_subset(&config),
        keybinds: keybinds_from_options(
            &fs::read_to_string(root.join("options.txt")).unwrap_or_default(),
        ),
    };
    if saved.hud.is_empty() && saved.keybinds.is_empty() {
        return Err("Abre Minecraft una vez con esta instancia para tener un HUD que guardar".into());
    }
    let directory = modes_dir(&instance_id)?;
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    fs::write(
        directory.join(format!("{}.json", definition.id)),
        serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "{} guardado: HUD y {} keybinds",
        definition.label,
        saved.keybinds.len()
    ))
}

/// Aplica el modo: HUD guardado (o el predeterminado) y sus keybinds.
#[tauri::command]
pub fn apply_game_mode(instance_id: String, mode: String) -> Result<String, String> {
    let definition = built_in(&mode)?;
    let root = instance_root(&instance_id)?;
    let saved = read_saved(&instance_id, definition.id);
    let hud = saved
        .as_ref()
        .map(|item| item.hud.clone())
        .filter(|hud| !hud.is_empty())
        .unwrap_or_else(|| default_hud(definition));
    let path = config_path(&instance_id)?;
    update_text_file(&path, |current| {
        let config: Value = serde_json::from_str(current).unwrap_or(Value::Object(Map::new()));
        serde_json::to_string_pretty(&merge_hud(&config, &hud)).unwrap_or_else(|_| current.into())
    })?;
    let mut keybind_count = 0;
    if let Some(saved) = saved.filter(|item| !item.keybinds.is_empty()) {
        let keybinds: BTreeMap<String, String> = saved
            .keybinds
            .into_iter()
            .filter(|(key, value)| valid_keybind(key, value))
            .take(MAX_KEYBINDS)
            .collect();
        keybind_count = keybinds.len();
        update_text_file(&root.join("options.txt"), |options| {
            apply_keybinds(options, &keybinds)
        })?;
    }
    let directory = modes_dir(&instance_id)?;
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    fs::write(directory.join("active.txt"), definition.id).map_err(|e| e.to_string())?;
    Ok(if keybind_count > 0 {
        format!("Modo {} aplicado con {keybind_count} keybinds", definition.label)
    } else {
        format!("Modo {} aplicado; tus keybinds no cambiaron", definition.label)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keybinds_are_read_and_replaced_without_touching_other_options() {
        let options = "fov:0.25\nkey_key.attack:key.mouse.left\nkey_key.drop:key.keyboard.q\nlang:es_es\nkey_bad key:x\n";
        let keybinds = keybinds_from_options(options);
        assert_eq!(keybinds.len(), 2);
        let mut changed = keybinds.clone();
        changed.insert("key_key.drop".into(), "key.keyboard.g".into());
        changed.insert("key_key.sprint".into(), "key.keyboard.left.control".into());
        let result = apply_keybinds(options, &changed);
        assert!(result.contains("fov:0.25\n"));
        assert!(result.contains("lang:es_es\n"));
        assert!(result.contains("key_key.drop:key.keyboard.g\n"));
        assert!(result.contains("key_key.sprint:key.keyboard.left.control\n"));
        assert_eq!(result.matches("key_key.drop").count(), 1);
    }

    #[test]
    fn hud_merge_only_touches_hud_fields() {
        let config = serde_json::json!({"showCoordinates": false, "targetFps": 144, "serverProfiles": {"a": "b"}});
        let mut hud = Map::new();
        hud.insert("showCoordinates".into(), Value::Bool(true));
        hud.insert("targetFps".into(), Value::from(30));
        let merged = merge_hud(&config, &hud);
        assert_eq!(merged["showCoordinates"], true);
        assert_eq!(merged["targetFps"], 144);
        assert_eq!(merged["serverProfiles"]["a"], "b");
        assert_eq!(hud_subset(&merged).len(), 1);
    }

    #[test]
    fn built_in_modes_only_use_known_hud_fields() {
        for mode in MODES {
            for (key, _) in mode.hud {
                assert!(HUD_KEYS.contains(key), "{key}");
            }
        }
        assert!(built_in("../evil").is_err());
        assert!(!valid_keybind("key_key.attack", "key.mouse.left\nx"));
    }
}
