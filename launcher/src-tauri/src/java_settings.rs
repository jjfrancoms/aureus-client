//! Ajustes de Java por instancia: validación de argumentos JVM y presets.
//!
//! Los argumentos JVM llegan desde la interfaz y también desde perfiles
//! portátiles importados. Un argumento como `-javaagent:` o
//! `-XX:OnOutOfMemoryError=` permite ejecutar programas arbitrarios, así que
//! solo se aceptan opciones de rendimiento conocidas.

use serde::Serialize;

const MAX_ARGS: usize = 32;
const MAX_ARG_LENGTH: usize = 200;

/// Opciones `-XX:` que ejecutan comandos, cargan archivos de opciones o
/// cambian qué código se carga.
const DENIED_XX: &[&str] = &[
    "OnError",
    "OnOutOfMemoryError",
    "Flags",
    "VMOptionsFile",
    "CompileCommandFile",
    "CompileCommand",
    "SharedArchiveFile",
    "ArchiveClassesAtExit",
    "SharedClassListFile",
];

const GARBAGE_COLLECTORS: &[&str] = &[
    "UseG1GC",
    "UseZGC",
    "UseShenandoahGC",
    "UseParallelGC",
    "UseSerialGC",
    "UseEpsilonGC",
];

const ALLOWED_SYSTEM_PROPERTIES: &[&str] = &["file.encoding", "java.net.preferIPv4Stack"];

fn valid_size(value: &str) -> bool {
    let digits = value.trim_end_matches(['k', 'K', 'm', 'M', 'g', 'G']);
    !digits.is_empty()
        && digits.len() <= 6
        && digits.chars().all(|c| c.is_ascii_digit())
        && value.len() - digits.len() <= 1
}

fn check_argument(argument: &str) -> Result<(), String> {
    if argument.len() > MAX_ARG_LENGTH || argument.chars().any(char::is_control) {
        return Err(format!("Argumento JVM demasiado largo o con caracteres no válidos: {argument}"));
    }
    if argument.to_ascii_lowercase().contains("agent") {
        return Err(format!("Argumento JVM no permitido: {argument}"));
    }
    if let Some(option) = argument.strip_prefix("-XX:") {
        let name = option
            .trim_start_matches(['+', '-'])
            .split('=')
            .next()
            .unwrap_or("");
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(format!("Argumento JVM no válido: {argument}"));
        }
        if DENIED_XX.contains(&name) {
            return Err(format!("Argumento JVM no permitido por seguridad: {argument}"));
        }
        return Ok(());
    }
    if argument.starts_with("-Xmx") || argument.starts_with("-Xms") {
        return Err("La memoria se ajusta con el control de RAM, no con -Xmx o -Xms".into());
    }
    for prefix in ["-Xss", "-Xmn"] {
        if let Some(size) = argument.strip_prefix(prefix) {
            return if valid_size(size) {
                Ok(())
            } else {
                Err(format!("Tamaño no válido en {argument}"))
            };
        }
    }
    if let Some(property) = argument.strip_prefix("-D") {
        let (key, value) = property.split_once('=').unwrap_or((property, ""));
        if ALLOWED_SYSTEM_PROPERTIES.contains(&key)
            && !value.is_empty()
            && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Ok(());
        }
    }
    Err(format!("Argumento JVM no permitido: {argument}"))
}

/// Valida una lista completa y devuelve los argumentos normalizados.
pub fn validate_jvm_args(arguments: &[String]) -> Result<Vec<String>, String> {
    let cleaned: Vec<String> = arguments
        .iter()
        .map(|argument| argument.trim().to_string())
        .filter(|argument| !argument.is_empty())
        .collect();
    if cleaned.len() > MAX_ARGS {
        return Err(format!("Máximo {MAX_ARGS} argumentos JVM"));
    }
    for argument in &cleaned {
        check_argument(argument)?;
    }
    let collectors = cleaned
        .iter()
        .filter(|argument| {
            GARBAGE_COLLECTORS
                .iter()
                .any(|gc| argument.as_str() == format!("-XX:+{gc}"))
        })
        .count();
    if collectors > 1 {
        return Err("Elige un solo recolector de basura (G1, ZGC, Shenandoah…)".into());
    }
    Ok(cleaned)
}

/// Para el arranque: conserva solo los argumentos válidos de una lista que
/// pudo guardarse antes de que existiera la validación.
pub fn sanitize_jvm_args(arguments: &[String]) -> Vec<String> {
    let mut accepted: Vec<String> = Vec::new();
    for argument in arguments {
        let mut candidate = accepted.clone();
        candidate.push(argument.clone());
        if validate_jvm_args(&candidate).is_ok() {
            accepted = candidate;
        }
    }
    accepted
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JavaPreset {
    pub id: String,
    pub label: String,
    pub memory_mb: u32,
    pub jvm_args: Vec<String>,
    pub description: String,
}

fn cap_memory(wanted: u32, system_mb: u64) -> u32 {
    if system_mb == 0 {
        return wanted;
    }
    // Nunca más de la mitad de la RAM del equipo, ni menos de 2 GB.
    let half = (system_mb / 2).min(u32::MAX as u64) as u32;
    wanted.min(half - half % 512).max(2048)
}

/// Presets calculados para la memoria de este equipo.
pub fn presets(system_mb: u64) -> Vec<JavaPreset> {
    let g1 = |pause: &str| {
        vec![
            "-XX:+UseG1GC".to_string(),
            "-XX:+ParallelRefProcEnabled".to_string(),
            format!("-XX:MaxGCPauseMillis={pause}"),
            "-XX:+DisableExplicitGC".to_string(),
        ]
    };
    let high_memory = if system_mb >= 24_576 { 8192 } else { 6144 };
    vec![
        JavaPreset {
            id: "baja".into(),
            label: "Baja".into(),
            memory_mb: cap_memory(3072, system_mb),
            jvm_args: g1("50"),
            description: "Equipos con poca RAM o portátiles: deja memoria libre al sistema.".into(),
        },
        JavaPreset {
            id: "media".into(),
            label: "Media".into(),
            memory_mb: cap_memory(if system_mb >= 16_384 { 5120 } else { 4096 }, system_mb),
            jvm_args: g1("40"),
            description: "Equilibrio para la mayoría de equipos con mods de rendimiento.".into(),
        },
        JavaPreset {
            id: "alta".into(),
            label: "Alta".into(),
            memory_mb: cap_memory(high_memory, system_mb),
            jvm_args: vec![
                "-XX:+UseZGC".into(),
                "-XX:+ZGenerational".into(),
                "-XX:+DisableExplicitGC".into(),
            ],
            description: "Equipos con 16 GB o más: ZGC generacional para pausas mínimas (Java 21+).".into(),
        },
    ]
}

pub fn preset(id: &str, system_mb: u64) -> Option<JavaPreset> {
    presets(system_mb).into_iter().find(|preset| preset.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn performance_arguments_are_accepted() {
        let accepted = validate_jvm_args(&args(&[
            " -XX:+UseG1GC ",
            "-XX:MaxGCPauseMillis=40",
            "-XX:-UseAdaptiveSizePolicy",
            "-Xss2M",
            "-Xmn512m",
            "-Dfile.encoding=UTF-8",
            "",
        ]))
        .unwrap();
        assert_eq!(accepted.len(), 6);
        assert_eq!(accepted[0], "-XX:+UseG1GC");
    }

    #[test]
    fn arguments_that_run_code_are_rejected() {
        for bad in [
            "-javaagent:evil.jar",
            "-agentlib:jdwp=transport=dt_socket",
            "-agentpath:/tmp/x.so",
            "-XX:OnOutOfMemoryError=calc.exe",
            "-XX:OnError=sh -c id",
            "-XX:Flags=/tmp/flags",
            "-XX:VMOptionsFile=/tmp/opts",
            "-Xbootclasspath/a:evil.jar",
            "-cp",
            "-Dlog4j.configurationFile=http://x",
            "-Djava.library.path=/tmp",
            "-Xmx64G",
            "-Xss2Mx",
            "--add-opens=java.base/java.lang=ALL-UNNAMED",
        ] {
            assert!(validate_jvm_args(&args(&[bad])).is_err(), "{bad} debía rechazarse");
        }
    }

    #[test]
    fn only_one_garbage_collector_is_allowed() {
        assert!(validate_jvm_args(&args(&["-XX:+UseG1GC", "-XX:+UseZGC"])).is_err());
        assert!(validate_jvm_args(&args(&["-XX:+UseZGC", "-XX:+ZGenerational"])).is_ok());
    }

    #[test]
    fn stored_arguments_are_sanitized_before_launch() {
        let stored = args(&["-XX:+UseG1GC", "-javaagent:x.jar", "-XX:+UseZGC", "-Xss1M"]);
        assert_eq!(sanitize_jvm_args(&stored), args(&["-XX:+UseG1GC", "-Xss1M"]));
    }

    #[test]
    fn presets_never_take_more_than_half_of_the_ram() {
        for preset in presets(8192) {
            assert!(preset.memory_mb <= 4096, "{}", preset.id);
            assert!(preset.memory_mb >= 2048);
            assert!(validate_jvm_args(&preset.jvm_args).is_ok());
        }
        assert_eq!(preset("alta", 32_768).unwrap().memory_mb, 8192);
        assert_eq!(preset("media", 16_384).unwrap().memory_mb, 5120);
        assert_eq!(preset("baja", 0).unwrap().memory_mb, 3072);
        assert!(preset("ultra", 16_384).is_none());
    }
}
