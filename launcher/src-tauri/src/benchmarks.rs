//! Historial de mediciones de FPS y comparación antes/después.
//!
//! El mod escribe `aureus-benchmark.json` cada 20 s mientras se juega. Aquí
//! se guarda una copia con el contexto de la instancia (memoria, argumentos,
//! mods activos, modo) para comparar dos mediciones y decir qué cambió.

use crate::professional::instance_root;
use serde::{Deserialize, Serialize};
use std::fs;

const MAX_ENTRIES: usize = 50;
/// El mod toma una muestra cada 250 ms: 120 muestras son 30 s de juego.
const MIN_SAMPLES: u64 = 120;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkEntry {
    pub id: String,
    pub label: String,
    pub measured_at: u64,
    pub average_fps: u64,
    pub one_percent_low: u64,
    pub memory_used_mb: u64,
    pub samples: u64,
    pub memory_mb: u32,
    pub jvm_args: Vec<String>,
    pub enabled_mods: usize,
    pub mode: Option<String>,
    pub profile: String,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkComparison {
    pub fps_delta: i64,
    pub fps_percent: f64,
    pub low_delta: i64,
    pub low_percent: f64,
    pub memory_delta: i64,
    pub verdict: String,
    pub warnings: Vec<String>,
    pub changes: Vec<String>,
}

fn history_path(instance_id: &str) -> Result<std::path::PathBuf, String> {
    Ok(instance_root(instance_id)?.join("aureus-benchmarks.json"))
}

fn read_history(instance_id: &str) -> Result<Vec<BenchmarkEntry>, String> {
    let path = history_path(instance_id)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn write_history(instance_id: &str, entries: &[BenchmarkEntry]) -> Result<(), String> {
    crate::content::update_text_file(&history_path(instance_id)?, |_| {
        serde_json::to_string_pretty(entries).unwrap_or_else(|_| "[]".into())
    })
}

fn percent(before: u64, after: u64) -> f64 {
    if before == 0 {
        return 0.0;
    }
    ((after as f64 - before as f64) / before as f64 * 1000.0).round() / 10.0
}

/// Compara dos mediciones. Diferencias menores al 5 % (o a 3 FPS) se tratan
/// como ruido: dos partidas nunca renderizan exactamente la misma escena.
pub fn compare(before: &BenchmarkEntry, after: &BenchmarkEntry) -> BenchmarkComparison {
    let fps_delta = after.average_fps as i64 - before.average_fps as i64;
    let low_delta = after.one_percent_low as i64 - before.one_percent_low as i64;
    let fps_percent = percent(before.average_fps, after.average_fps);
    let low_percent = percent(before.one_percent_low, after.one_percent_low);
    let significant = |delta: i64, pct: f64| delta.abs() >= 3 && pct.abs() >= 5.0;
    let verdict = match (
        significant(fps_delta, fps_percent),
        significant(low_delta, low_percent),
    ) {
        (false, false) => "Sin diferencia clara: el cambio está dentro del ruido normal",
        _ if fps_delta >= 0 && low_delta >= 0 => "Mejora",
        _ if fps_delta <= 0 && low_delta <= 0 => "Empeora",
        _ => "Mixto: cambia el promedio y el 1% low en sentidos opuestos",
    }
    .to_string();
    let mut warnings = Vec::new();
    if before.samples < MIN_SAMPLES || after.samples < MIN_SAMPLES {
        warnings.push("Alguna medición dura menos de 30 s; juega más tiempo antes de guardarla".into());
    }
    if before.measured_at == after.measured_at {
        warnings.push("Las dos mediciones son la misma partida".into());
    }
    warnings.push("Compara en el mismo mundo o servidor y con la misma escena para que sea justo".into());
    let mut changes = Vec::new();
    if before.memory_mb != after.memory_mb {
        changes.push(format!("RAM {} → {} MB", before.memory_mb, after.memory_mb));
    }
    if before.jvm_args != after.jvm_args {
        changes.push("Argumentos JVM distintos".into());
    }
    if before.enabled_mods != after.enabled_mods {
        changes.push(format!("Mods activos {} → {}", before.enabled_mods, after.enabled_mods));
    }
    if before.mode != after.mode {
        changes.push(format!(
            "Modo {} → {}",
            before.mode.as_deref().unwrap_or("ninguno"),
            after.mode.as_deref().unwrap_or("ninguno")
        ));
    }
    if before.profile != after.profile {
        changes.push(format!("Perfil {} → {}", before.profile, after.profile));
    }
    BenchmarkComparison {
        fps_delta,
        fps_percent,
        low_delta,
        low_percent,
        memory_delta: after.memory_used_mb as i64 - before.memory_used_mb as i64,
        verdict,
        warnings,
        changes,
    }
}

fn enabled_mods(instance_id: &str) -> usize {
    instance_root(instance_id)
        .ok()
        .and_then(|root| fs::read_dir(root.join("mods")).ok())
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().and_then(|v| v.to_str()) == Some("jar"))
                .count()
        })
        .unwrap_or(0)
}

#[tauri::command]
pub fn list_benchmarks(instance_id: String) -> Result<Vec<BenchmarkEntry>, String> {
    read_history(&instance_id)
}

/// Guarda la última medición del mod con el contexto actual de la instancia.
#[tauri::command]
pub fn record_benchmark(instance_id: String, label: String) -> Result<BenchmarkEntry, String> {
    let root = instance_root(&instance_id)?;
    let value: serde_json::Value = serde_json::from_slice(
        &fs::read(root.join("aureus-benchmark.json"))
            .map_err(|_| "Juega al menos 20 segundos con esta instancia para tener una medición")?,
    )
    .map_err(|e| e.to_string())?;
    let measured_at = value["timestamp"].as_u64().unwrap_or(0);
    let mut history = read_history(&instance_id)?;
    if history.iter().any(|entry| entry.measured_at == measured_at) {
        return Err("Esa medición ya está guardada; juega otra partida para medir de nuevo".into());
    }
    let instance = crate::professional::managed_instances()?
        .into_iter()
        .find(|item| item.id == instance_id);
    let label = label.trim().chars().take(48).collect::<String>();
    let entry = BenchmarkEntry {
        id: format!("{measured_at}"),
        label: if label.is_empty() {
            format!("Medición {}", history.len() + 1)
        } else {
            label
        },
        measured_at,
        average_fps: value["averageFps"].as_u64().unwrap_or(0),
        one_percent_low: value["onePercentLow"].as_u64().unwrap_or(0),
        memory_used_mb: value["memoryUsedMb"].as_u64().unwrap_or(0),
        samples: value["samples"].as_u64().unwrap_or(0),
        memory_mb: instance.as_ref().map(|item| item.memory_mb).unwrap_or(0),
        jvm_args: instance
            .as_ref()
            .map(|item| item.jvm_args.clone())
            .unwrap_or_default(),
        enabled_mods: enabled_mods(&instance_id),
        mode: crate::modes::active_mode_label(&instance_id),
        profile: instance
            .as_ref()
            .map(|item| item.profile.clone())
            .unwrap_or_default(),
    };
    history.push(entry.clone());
    if history.len() > MAX_ENTRIES {
        history.remove(0);
    }
    write_history(&instance_id, &history)?;
    Ok(entry)
}

#[tauri::command]
pub fn compare_benchmarks(
    instance_id: String,
    before_id: String,
    after_id: String,
) -> Result<BenchmarkComparison, String> {
    let history = read_history(&instance_id)?;
    let find = |id: &str| {
        history
            .iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| "No existe esa medición".to_string())
    };
    Ok(compare(find(&before_id)?, find(&after_id)?))
}

#[tauri::command]
pub fn delete_benchmark(instance_id: String, id: String) -> Result<(), String> {
    let mut history = read_history(&instance_id)?;
    history.retain(|entry| entry.id != id);
    write_history(&instance_id, &history)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(fps: u64, low: u64, samples: u64, at: u64) -> BenchmarkEntry {
        BenchmarkEntry {
            id: at.to_string(),
            label: "x".into(),
            measured_at: at,
            average_fps: fps,
            one_percent_low: low,
            memory_used_mb: 2000,
            samples,
            memory_mb: 4096,
            jvm_args: vec!["-XX:+UseG1GC".into()],
            enabled_mods: 20,
            mode: None,
            profile: "CUSTOM".into(),
        }
    }

    #[test]
    fn small_differences_are_reported_as_noise() {
        let result = compare(&entry(200, 120, 600, 1), &entry(204, 118, 600, 2));
        assert!(result.verdict.starts_with("Sin diferencia clara"));
        assert_eq!(result.fps_delta, 4);
        assert_eq!(result.fps_percent, 2.0);
    }

    #[test]
    fn clear_changes_and_their_causes_are_reported() {
        let before = entry(150, 60, 600, 1);
        let mut after = entry(190, 95, 600, 2);
        after.memory_mb = 6144;
        after.enabled_mods = 18;
        after.mode = Some("Bedwars".into());
        let result = compare(&before, &after);
        assert_eq!(result.verdict, "Mejora");
        assert_eq!(result.low_percent, 58.3);
        assert!(result.changes.iter().any(|change| change.contains("RAM 4096 → 6144")));
        assert!(result.changes.iter().any(|change| change.contains("Mods activos 20 → 18")));
        assert!(result.changes.iter().any(|change| change.contains("Bedwars")));
        assert_eq!(compare(&after, &before).verdict, "Empeora");
    }

    #[test]
    fn short_or_repeated_measurements_are_flagged() {
        let result = compare(&entry(100, 50, 40, 7), &entry(150, 90, 600, 7));
        assert!(result.warnings.iter().any(|w| w.contains("30 s")));
        assert!(result.warnings.iter().any(|w| w.contains("misma partida")));
        let mixed = compare(&entry(100, 80, 600, 1), &entry(130, 50, 600, 2));
        assert!(mixed.verdict.starts_with("Mixto"));
    }
}
