# Tu red de servidores en Aureus

Con esto, Aureus se convierte en el launcher de **tus** servidores: tú decides qué mods,
configs, resource packs, shaders, colores, logo y noticias tiene cada servidor, y tus
jugadores solo pulsan **Jugar**. El launcher descarga lo nuevo, retira lo que quitaste,
comprueba cada archivo por su hash y entra directo a tu servidor.

## Cómo funciona

```
Tú (GitHub)                                   Jugador (Aureus)
network/servers/survival/server.json   ──┐
network/servers/survival/files/...       │  Action "Publish server network"
network/network.json                     ├─► calcula SHA-512 y tamaño de cada archivo,
                                         │   firma el índice con tu clave privada
                                         └─► release "network" en GitHub
                                                         │
                                 Aureus lee el índice, comprueba la firma con la clave
                                 pública que lleva dentro, sincroniza la instancia
                                 "server-survival" y entra a play.miservidor.net
```

- **Firma Ed25519**: solo quien tenga tu clave privada puede publicar una lista que
  Aureus acepte. Un enlace cambiado o un archivo alterado se rechaza.
- **Cadena de hashes**: el índice firmado fija el SHA-512 de cada manifiesto, y cada
  manifiesto fija el SHA-512 de cada archivo.
- **Sin vuelta atrás**: Aureus no acepta una lista más antigua que la última que vio.

## Configuración inicial (una sola vez)

1. **Crea tus claves.** En tu computadora, dentro de la carpeta `launcher` del repositorio:

   ```
   npm run network:keygen
   ```

   Verás una **clave privada** (bloque `BEGIN PRIVATE KEY`) y una **clave pública** (una
   línea corta).

2. **Guarda la clave privada como secreto en GitHub.** En el repositorio:
   Settings → Secrets and variables → Actions → New repository secret.
   Nombre: `AUREUS_NETWORK_SIGNING_KEY`. Valor: el bloque completo de la clave privada,
   con las líneas `BEGIN` y `END`. No la pegues en ningún otro sitio ni la subas al
   repositorio. Guarda una copia en tu gestor de contraseñas: si la pierdes, tendrás que
   publicar un launcher nuevo con otra clave pública.

3. **Pon la clave pública en el launcher.** Edita
   `launcher/src-tauri/network.config.json` y pega la línea corta en `"publicKey"`.
   Esa clave va dentro del launcher, así que tus jugadores necesitan una versión de
   Aureus compilada con ella: publica una nueva versión del launcher después de este paso.

4. **Nombre, color y noticias de la red.** Edita `network/network.json`. Para el logo y
   el fondo, pon los archivos en `network/branding/` y escribe su ruta, por ejemplo
   `"logo": "branding/logo.png"`. El logo es una imagen fija (PNG, JPG o WebP, hasta
   2 MB). El fondo también puede ser GIF o WebP animado (hasta 2 MB) o un video MP4 o
   WebM en bucle (hasta 10 MB); el video no tiene sonido y se pausa mientras se juega o
   si el jugador activa «Reducir animaciones».

## Desde el panel de owner (recomendado)

1. En Ajustes pulsa **Conectar GitHub**. Crea un token "Fine-grained" solo para este repositorio con **Contents: Read and write** y **Actions: Read**, y pégalo. Aureus lo guarda en el llavero del sistema.
2. Aparece la pestaña **Owner**. Ahí editas la red y cada servidor.
3. Pulsa **Publicar cambios**: Aureus crea un commit en `network/` y la Action `Publish server network` firma y publica. Si la red cambió en GitHub mientras editabas, el panel te pide recargar en vez de pisar esos cambios.

Los cambios sin publicar viven solo en el panel abierto: si cierras el launcher antes de publicar, se pierden. Los archivos que subas quedan en el repositorio, que es público si tu repositorio lo es.

## Añadir o cambiar un servidor

1. Copia `network/servers/_ejemplo` y renómbrala sin el guion bajo, por ejemplo
   `network/servers/survival`. El nombre de la carpeta es el identificador: minúsculas,
   números y guiones. Las carpetas que empiezan con `_` se ignoran.
2. Edita `server.json`:

   | Campo | Qué es |
   | --- | --- |
   | `name` | Nombre que ven los jugadores |
   | `address` | Dirección del servidor, con `:puerto` si no es 25565 |
   | `minecraft` | Versión de Minecraft, por ejemplo `1.21.11` |
   | `loader.version` | Versión de Fabric Loader |
   | `modrinth` | Mods de Modrinth: `{ "project": "sodium", "version": "latest" }` o una versión exacta. Las dependencias obligatorias se añaden solas |
   | `memory` | RAM para tu modpack: `{ "recommendedMb": 6144, "minimumMb": 4096 }`. Aureus usa la recomendada en una instancia nueva, sube al mínimo a quien tenga menos y nunca pasa de la mitad de la RAM del equipo; si no alcanza, avisa al jugador |
   | `includeAureusMod` | `true` para incluir el mod de Aureus (HUD y optimización) en 1.21.11 |
   | `exclusiveMods` | `true` (recomendado): los `.jar` que el jugador añada por su cuenta se apartan a `mods-desactivados`, nunca se borran |
   | `branding` | `accent` (color `#rrggbb`), `logo` y `background` del servidor |
   | `news` | Noticias del servidor: `title`, `body`, `date` |

3. Archivos propios:
   - `files/mods/`, `files/config/`, `files/resourcepacks/`, `files/shaderpacks/`:
     siempre iguales a los tuyos. Si cambias uno, se actualiza en todos los jugadores.
   - `defaults/config/` (y las otras carpetas): se copian **solo la primera vez**; si el
     jugador los cambia (por ejemplo sus teclas), Aureus no los toca.
4. Haz commit y push a `main`. La Action **Publish server network** genera, firma y
   publica todo en la release `network`. Puedes ver el resultado en la pestaña Actions.
   La próxima vez que un jugador pulse **Jugar**, recibe los cambios.

Para quitar un mod, bórralo de `modrinth` o de `files/` y haz push. Aureus lo retira
de los jugadores en la siguiente sincronización.

## Recomendaciones

- **Fija versiones exactas** en `modrinth` cuando el servidor esté estable. Con
  `"latest"`, cada push vuelve a buscar la última versión y un mod puede actualizarse
  aunque no lo hayas tocado.
- **Licencias**: los archivos de `files/` se publican en un repositorio público. Sube
  solo mods que tengas permiso de redistribuir (los tuyos o con licencia que lo permita).
  Para el resto usa `modrinth`: el jugador los descarga del CDN oficial de Modrinth.
- **Pruébalo tú primero**: entra con tu cuenta antes de anunciar un cambio grande.

## Qué ve el jugador

- Al abrir Aureus, tu servidor se prepara en segundo plano (varias descargas a la vez), así
  que al pulsar PLAY normalmente solo comprueba los archivos. Se puede apagar en Ajustes.
- Con la red configurada, Aureus oculta lo que no necesita un jugador de tu red: catálogo
  de versiones, buscador de Modrinth, importar/exportar instancias, servidores propios y
  mods experimentales. **Ajustes → Herramientas avanzadas** los vuelve a mostrar.
- En **Inicio**, el botón PLAY entra al último servidor de la red que eligió (o al
  primero), después de comprobar y actualizar sus archivos.
- En **Servidores** aparecen tus servidores con logo, estado en línea y noticias.
- Sin conexión, Aureus muestra la última lista verificada; para jugar necesita que la
  instancia ya esté preparada.
- Sus instancias personales siguen disponibles en **Biblioteca**. En las instancias de
  tus servidores no puede instalar ni desactivar mods a mano.

## Comprobar sin publicar

```
cd launcher
npm run network:test          # pruebas del generador
AUREUS_NETWORK_SIGNING_KEY="..." npm run network:build -- --base-url https://github.com/USUARIO/REPO/releases/download/network/
npm run network:verify        # firma y hashes contra network.config.json
```
