# Aureus Client

Aureus es un mod cliente de código abierto para Minecraft Java 1.21.11 y un launcher de escritorio en desarrollo. Su objetivo es ofrecer rendimiento medible y utilidades PvP de juego limpio sin automatizar el combate ni evadir sistemas anticheat.

## Funciones actuales

- HUD individual para FPS, frame time, 1% low, CPS, teclas, ping, coordenadas, memoria, armadura, efectos, cooldown y contadores PvP.
- Editor HUD arrastrable con escala, opacidad, búsqueda, perfiles por servidor y modo captura.
- Perfiles competitivo, máximo FPS, equilibrado, calidad, RAM mínima y batería.
- Benchmark A/B, telemetría local y recomendaciones por RAM, CPU y GPU.
- Gestor general de versiones, Fabric, dependencias y mods compatibles desde Modrinth.
- Descargas reanudables con hash obligatorio, manifiestos, backups, rollback, reparación y modo seguro.
- Instancias aisladas, perfiles portátiles y preservación de mods instalados manualmente.
- Launcher Tauri compartido para Windows y macOS con actualizaciones verificadas por la firma del updater de Tauri.
- Inicio de sesión Microsoft con Authorization Code + PKCE y callback local; varias cuentas guardadas con cambio rápido y renovación automática.
- Visor de registros y cierres por instancia con copia en un clic (oculta tokens y la carpeta personal).
- Ajustes de Java por instancia: RAM, argumentos JVM validados y presets baja, media y alta.
- Lista de servidores con ping y entrada directa.
- Activar y desactivar mods, resource packs y shaders desde el launcher.
- Modos de juego Bedwars, UHC y práctica con su propio HUD y keybinds.
- Discord Rich Presence opcional y comparación de FPS antes y después de un cambio.

## Estado de autenticación

El Client ID de Aureus está pendiente de revisión para la allowlist de Minecraft Java Game Services. Hasta que Mojang lo apruebe, Minecraft Services rechazará el último paso del inicio de sesión y el launcher no podrá abrir el juego, porque PLAY exige una cuenta verificada.

El inicio de sesión usa el flujo oficial de Microsoft con Authorization Code + PKCE y callback local. No se incluyen secretos en este repositorio y la cuenta conectada necesita una licencia válida de Minecraft Java.

## Integridad de descargas

Toda descarga que hace el launcher se verifica antes de escribirse en disco: SHA-1 para los archivos oficiales de Minecraft, SHA-512 (o SHA-1 si es el único publicado) para los mods de Modrinth y SHA-256 para el runtime de Java. Si el origen no publica un hash, Aureus no instala el archivo. Los recursos integrados en la compilación, como Fabric Installer, están fijados por SHA-256 en `launcher/scripts/prepare-embedded-assets.mjs`.

## Juego limpio

Aureus no incluye autoclicker, aim assist, reach, velocity, triggerbot, automatización de inventario, modificación maliciosa de paquetes ni evasión de anticheat. Cada usuario debe respetar las reglas del servidor en el que juegue.

## Compilar el mod

Requiere Java 21:

```bash
./gradlew build
```

## Compilar el launcher

Requiere Node.js, Rust y las dependencias de Tauri 2:

```bash
cd launcher
npm install
npm run build
cd src-tauri
cargo check
```

Para generar un instalador local de prueba sin una clave privada de actualización:

```bash
cd launcher
npm run tauri:build:local
```

Este paquete local no representa una versión oficial firmada. Las publicaciones
oficiales conservan `createUpdaterArtifacts` activo y requieren los secretos
`TAURI_SIGNING_PRIVATE_KEY` y `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` en GitHub.

## Descargas y firma de código

Consulta la [Code signing policy](CODE_SIGNING_POLICY.md), que define alcance,
procedencia de compilación y responsables de revisión y aprobación.

Las versiones oficiales se publican exclusivamente en [GitHub Releases](https://github.com/jjfrancoms/aureus-client/releases). Los instaladores de Windows y macOS no tienen todavía firma de código del sistema operativo: la firma de los instaladores de Windows con [SignPath](https://signpath.org/) todavía está pendiente, así que Windows SmartScreen y macOS Gatekeeper pueden mostrar una advertencia al instalar. Las actualizaciones automáticas sí están firmadas con la clave del updater de Tauri y el launcher verifica esa firma antes de instalarlas.

Cada versión se construye desde una etiqueta pública `v*` mediante [`.github/workflows/package.yml`](.github/workflows/package.yml). El flujo compila el mod, instala dependencias desde los archivos de bloqueo, prepara los recursos integrados y genera por separado los paquetes de Windows y macOS. La publicación solo se hace visible cuando ambos trabajos terminan correctamente.

### Verificación y reproducibilidad

- Código fuente y etiqueta de cada versión: públicos en este repositorio.
- Dependencias de Node y Rust: fijadas mediante `package-lock.json` y `Cargo.lock`.
- Historial de compilaciones: [GitHub Actions](https://github.com/jjfrancoms/aureus-client/actions).
- Artefactos oficiales: [GitHub Releases](https://github.com/jjfrancoms/aureus-client/releases).
- Política de privacidad: [PRIVACY.md](PRIVACY.md).

## Privacidad

Consulta [PRIVACY.md](PRIVACY.md). Aureus está en desarrollo y no es un producto oficial de Minecraft, Mojang ni Microsoft.

## Licencia

MIT. Las marcas Minecraft, Mojang, Microsoft y Xbox pertenecen a sus respectivos propietarios.
