# Aureus Client

Aureus es un mod cliente de código abierto para Minecraft Java 1.21.11 y un launcher de escritorio para Windows, macOS y Linux. La versión actual es la **0.4.2** (19 de diciembre de 2026). Su objetivo es ofrecer rendimiento medible y utilidades PvP de juego limpio sin automatizar el combate ni evadir sistemas anticheat.

## Funciones actuales

- HUD individual para FPS, frame time, 1% low, CPS, teclas, ping, coordenadas, memoria, armadura, efectos, cooldown y contadores PvP.
- Editor HUD arrastrable con escala, opacidad, búsqueda, perfiles por servidor y modo captura.
- Perfiles competitivo, máximo FPS, equilibrado, calidad, RAM mínima y batería.
- Benchmark A/B, telemetría local y recomendaciones por RAM, CPU y GPU.
- Gestor general de versiones, Fabric, dependencias y mods compatibles desde Modrinth.
- Descargas reanudables con hash obligatorio, manifiestos, backups, rollback, reparación y modo seguro.
- Instancias aisladas, perfiles portátiles y preservación de mods instalados manualmente.
- Launcher Tauri compartido para Windows, macOS y Linux con actualizaciones automáticas verificadas por la firma del updater de Tauri. La flecha de actualización de la barra superior solo aparece cuando hay una versión nueva publicada.
- Inicio de sesión Microsoft y Xbox con Authorization Code + PKCE y callback local; varias cuentas guardadas con cambio rápido y renovación automática.
- Importar una skin PNG de 64×64 (modelo normal o de brazos delgados) y subirla a la cuenta de Minecraft.
- Visor de registros y cierres por instancia con copia en un clic (oculta tokens y la carpeta personal).
- Ajustes de Java por instancia: RAM, argumentos JVM validados y presets baja, media y alta.
- Lista de servidores con ping y entrada directa.
- Activar y desactivar mods, resource packs y shaders desde el launcher.
- Modos de juego Bedwars, UHC y práctica con su propio HUD y keybinds.
- Discord Rich Presence opcional y comparación de FPS antes y después de un cambio.
- Botones de Discord (abre el servidor de la comunidad) y GitHub (abre este repositorio) en la barra superior.
- Biblioteca con versiones estables por defecto y un interruptor para snapshots y versiones antiguas; Registros dentro de Herramientas avanzadas.
- Red de servidores del owner: cada servidor publica sus mods, configs, packs, colores, logo y noticias en una lista firmada, y el launcher de los jugadores se sincroniza solo y entra directo. Guía: [docs/RED-DE-SERVIDORES.md](docs/RED-DE-SERVIDORES.md).
- Panel de owner: con GitHub conectado (el token queda en el llavero del sistema) se edita la red desde el launcher y se publica con un commit en `network/`; la firma la hace la Action del repositorio.

## Inicio de sesión

Desde la 0.4.1 Aureus usa el Client ID `c7d2ee0d-7dda-4de0-8e45-198e287ddc8b` (app de Azure solo para cuentas personales de Microsoft, redirección `http://localhost`). Mojang ya aprobó ese Client ID para Minecraft Java Game Services, así que el inicio de sesión con Microsoft y Xbox funciona y PLAY abre el juego con una cuenta verificada.

El inicio de sesión usa el flujo oficial de Microsoft con Authorization Code + PKCE y callback local. No se incluyen secretos en este repositorio y la cuenta conectada necesita una licencia válida de Minecraft Java.

## Integridad de descargas

Toda descarga que hace el launcher se verifica antes de escribirse en disco: SHA-1 para los archivos oficiales de Minecraft, SHA-512 (o SHA-1 si es el único publicado) para los mods de Modrinth y SHA-256 para el runtime de Java. Si el origen no publica un hash, Aureus no instala el archivo. Los archivos de la red de servidores se verifican por SHA-512 y su lista está firmada con Ed25519; la clave pública va dentro del launcher (`launcher/src-tauri/network.config.json`). Los recursos integrados en la compilación, como Fabric Installer, están fijados por SHA-256 en `launcher/scripts/prepare-embedded-assets.mjs`.

## Instalación

Descarga el instalador de tu sistema desde [GitHub Releases](https://github.com/jjfrancoms/aureus-client/releases). Los instaladores todavía no tienen firma de código del sistema operativo, por eso Windows y macOS muestran un aviso la primera vez. Descarga Aureus solo desde esa página.

### Windows 10 y 11

1. Descarga el archivo `.msi` o el instalador `-setup.exe`.
2. Ábrelo. Si aparece "Windows protegió su PC" (SmartScreen), pulsa **Más información** y luego **Ejecutar de todas formas**.
3. Sigue el asistente. Las actualizaciones posteriores se instalan desde el launcher.

### macOS (Intel y Apple Silicon)

1. Descarga el archivo `.dmg`. Es un paquete universal: funciona en Mac con Intel y con Apple Silicon (M1 o posterior).
2. Abre el `.dmg` y arrastra **Aureus Launcher** a **Aplicaciones**.
3. La primera vez, macOS dice que no puede verificar al desarrollador. Haz clic derecho (o Control + clic) sobre la app en Aplicaciones y elige **Abrir**, y luego **Abrir** otra vez. En macOS 15 o posterior, si no aparece esa opción, ve a **Ajustes del Sistema → Privacidad y seguridad** y pulsa **Abrir igualmente** junto al aviso de Aureus.

### Linux (x86_64)

- **AppImage** (cualquier distribución): descárgalo, dale permiso de ejecución con `chmod +x Aureus*.AppImage` y ábrelo. Es el formato recomendado porque recibe las actualizaciones automáticas.
- **Debian, Ubuntu y derivadas**: `sudo apt install ./Aureus*.deb`.
- **Fedora y derivadas**: `sudo dnf install ./Aureus*.rpm`; en openSUSE, `sudo zypper install ./Aureus*.rpm`.

Linux no pide firma de código. El launcher necesita WebKitGTK 4.1, que ya viene en las distribuciones de escritorio recientes; el `.deb` y el `.rpm` lo instalan como dependencia. Para guardar la sesión de Microsoft se usa el llavero del sistema (Secret Service, por ejemplo GNOME Keyring o KWallet).

Desde la 0.4.1 el launcher se actualiza solo cuando se publica una versión nueva, sin volver a descargar el instalador.

## Juego limpio

Aureus no incluye autoclicker, aim assist, reach, velocity, triggerbot, automatización de inventario, modificación maliciosa de paquetes ni evasión de anticheat. Cada usuario debe respetar las reglas del servidor en el que juegue.

## Compilar el mod

Requiere Java 21:

```bash
./gradlew build
```

## Desarrollo del launcher

### Requisitos

- [Node.js](https://nodejs.org/) 22 (la versión que usa el CI).
- [Rust](https://rustup.rs/) estable, instalado con `rustup`.
- Java 21, porque el launcher incluye el mod compilado.
- Dependencias de Tauri 2 según el sistema:
  - **Windows**: Visual Studio Build Tools con la carga de trabajo "Desarrollo para el escritorio con C++" y WebView2 (ya viene en Windows 10 y 11 actualizados).
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`).
  - **Linux** (Debian/Ubuntu): `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev libdbus-1-dev libssl-dev patchelf xdg-utils`.

### Primera vez

El núcleo en Rust incrusta el mod y Fabric Installer desde la carpeta `outputs/`, así que hay que generarlos antes de abrir el launcher. Desde la raíz del repositorio:

```bash
./gradlew build            # En Windows: .\gradlew.bat build
cd launcher
npm install                # Debe ejecutarse dentro de launcher/, donde está package.json
npm run prepare-assets     # Copia el mod a outputs/ y descarga Fabric Installer verificado por SHA-256
```

Repite `./gradlew build` y `npm run prepare-assets` cuando cambies el código del mod.

### Abrir en modo desarrollo

```bash
cd launcher
npm run tauri dev
```

Abre la ventana del launcher y recarga la interfaz al guardar cambios en `launcher/src`. Los cambios en Rust recompilan y reinician la app.

### Comprobar antes de un PR

```bash
cd launcher
npm run build              # TypeScript y Vite
cd src-tauri
cargo test --lib           # Pruebas del núcleo en Rust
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

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

Consulta la [Code signing policy](CODE_SIGNING_POLICY.md), que define alcance,
procedencia de compilación y responsables de revisión y aprobación.

Las versiones oficiales se publican exclusivamente en [GitHub Releases](https://github.com/jjfrancoms/aureus-client/releases). Los instaladores de Windows y macOS no tienen todavía firma de código del sistema operativo: la firma de los instaladores de Windows con SignPath Foundation está solicitada y aún no activa, así que Windows SmartScreen y macOS Gatekeeper pueden mostrar una advertencia al instalar. Las actualizaciones automáticas sí están firmadas con la clave del updater de Tauri y el launcher verifica esa firma antes de instalarlas.

Cada versión se construye desde una etiqueta pública `v*` mediante [`.github/workflows/package.yml`](.github/workflows/package.yml). El flujo compila el mod, instala dependencias desde los archivos de bloqueo, prepara los recursos integrados y genera por separado los paquetes de Windows, macOS (universal) y Linux. La publicación solo se hace visible cuando los tres trabajos terminan correctamente.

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
