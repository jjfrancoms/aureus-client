# Changelog

## 0.4.9

- Cuenta más simple: una sola línea de estado en lugar del panel «Estado de acceso». El botón para volver a iniciar sesión solo aparece, como «Reconectar», si la sesión caduca.
- «Tus cuentas»: la cuenta en uso lleva la etiqueta EN USO y las demás el botón «Usar». «Cerrar sesión» está en el menú del avatar.
- Windows: las actualizaciones automáticas usan el instalador normal (setup.exe) y ya no abren Windows Installer (.msi).

## 0.4.8

- Servidores: cada servidor muestra su estado en una etiqueta («En línea · jugadores · ms», «Apagado», «Sin respuesta») y otra con lo que falta para jugar. El botón «Comprobar estado» vuelve a mirarlos todos.
- Las noticias de la red se muestran en su propio panel a la derecha, con fechas cortas.
- Botón «Mapa» en la tarjeta del servidor cuando tiene un mapa en vivo (squaremap, BlueMap o Dynmap): abre el mapa en una ventana aparte para ver el mundo y a los jugadores antes de entrar.
- Owner: campo «Mapa en vivo (opcional)» en el editor de servidor, con la dirección http(s) del mapa.
- La opción de preparar servidores en segundo plano pasa a Ajustes.
- La imagen de fondo de Inicio se ve entera a cualquier tamaño de ventana, sin recortes ni zoom; el espacio que sobra se rellena con la misma imagen difuminada.
- Al abrir Minecraft el aviso dice «Minecraft 1.21.11 está abierto» en vez de mostrar el PID.

## 0.4.7

- Servidores de Aternos (y otros hosts que usan un registro SRV): el ping encuentra el puerto real y «Jugar» entra con la dirección tal como se escribió, con sus mayúsculas. Antes salía «Sin respuesta» y no se podía entrar.
- Un servidor de Aternos apagado se muestra como apagado, no como «En línea».
- Owner: si un servidor no se puede guardar, el motivo aparece en la barra de guardar. Un servidor nuevo empieza con el Fabric Loader estable más reciente.

## 0.4.6

- Se puede cancelar el inicio en cualquier momento, también mientras se descarga o prepara Minecraft. Mientras arranca, los ajustes quedan bloqueados para que nada cambie a mitad.
- La confirmación de inicio muestra primero el servidor al que vas a entrar.
- La RAM del equipo se detecta con la API de Windows. En equipos con WMI dañado salía «0 GB» y solo dejaba asignar 2 GB.
- Los perfiles de rendimiento ya no borran el HUD ni los perfiles por servidor: solo cambian sus propios ajustes, y solo cuando eliges uno. Ahora coinciden con los del menú de Aureus dentro del juego.
- Owner, tu red: «Nombre y apariencia» ordenado en dos columnas y «Vista previa» del Inicio completo, con el logo resaltado.
- Owner, editor de servidor:
  - Dos columnas, con una barra fija para guardar que avisa de los cambios sin guardar.
  - «Probar conexión» junto a la dirección.
  - Versión de Minecraft y Fabric Loader se eligen de una lista.
  - Los mods de Modrinth muestran su nombre e icono.
  - «Solo mis mods» pasa a llamarse «Bloquear mods del jugador».
  - Los archivos propios se agrupan en «Siempre igual» y «Solo la primera vez».
  - Apariencia con una tarjeta de muestra tal como sale en Inicio.
- Logo y fondo se publican como logo.ext y fondo.ext.
- Prepara la firma de los instaladores de Windows con SignPath Foundation. Queda apagada hasta que se configure SignPath en el repositorio; mientras tanto las releases salen igual que antes.
- Las notas de cada release mencionan la firma de SignPath Foundation, como pide SignPath para la página de descargas.

## 0.4.5

- La skin de Cuenta se gira arrastrando con el puntero (o con ← →); doble clic la vuelve al frente.
- La casilla «Brazos delgados» funciona: se marca según tu skin, cambia la vista al momento y, con una cuenta activa, guarda el modelo en Mojang.
- Fondo de Inicio animado: la red acepta GIF y WebP animado (hasta 2 MB) y video MP4 o WebM (hasta 10 MB). El video va sin sonido y se pausa fuera de Inicio, mientras juegas o con «Reducir animaciones». La portada propia también acepta video. El logo sigue siendo una imagen fija.
- Al quitar la portada propia vuelve el fondo de la red sin reiniciar.
- Biblioteca, Servidores, Rendimiento, Ajustes y Owner se reparten en dos columnas en ventanas anchas.
- La tarjeta de actualización muestra un resumen corto con «Ver novedades» en lugar del texto completo de la release.
- La etiqueta de versión de la cabecera y de Ajustes usa la versión instalada (decía 0.4.3 fijo).
- Los botones desactivados ya no muestran el cursor de carga.

## 0.4.4

- Cuenta muestra tu skin en 3D: la cabeza en el avatar y el menú de cuentas, y el cuerpo completo (con brazos finos de Alex y capas exteriores) en la vista previa.
- Los servidores oficiales de la red aparecen en la lista de Multijugador del juego, encima de los que agregó el jugador. Si el owner cambia la dirección o retira un servidor, la lista se actualiza sola.
- Ajustes → Ventana y accesibilidad: mantener Aureus abierto al jugar (apagado, la ventana se oculta y vuelve al cerrar Minecraft), texto más grande y reducir animaciones.
- Red: los archivos publicados ya no cambian de nombre al subirse a GitHub (un logo con «..» en el nombre daba 404).
- Se quita el resource pack Better Default que el launcher instalaba y activaba solo: no tenía licencia que permitiera redistribuirlo. Las instancias nuevas abren con las texturas normales de Minecraft. Quien ya lo tenía lo conserva, porque el launcher no borra archivos.

## 0.4.3

- Nueva pantalla de Inicio: barra lateral de iconos (instancia arriba; configuración y perfil abajo), título centrado y PLAY grande.
- El progreso de preparación (red, Minecraft, Java, Fabric, mods) se ve dentro del botón PLAY, con barra, porcentaje, detalle y botón para cancelar.
- Menús emergentes de configuración y perfil: cambio rápido de cuenta, iniciar y cerrar sesión, y Salir de Aureus.
- Misma jerarquía en todas las secciones: cada tarjeta con icono, etiqueta, título, descripción y acción a la derecha; filas con icono y controles alineados.
- Iconos Lucide (ISC) y logos de Discord y GitHub de Simple Icons (CC0).
- Ajustes simplificado: actualizaciones en una sola tarjeta, se quita "Interfaz compacta" (ya no hacía nada), Diagnóstico pasa a Biblioteca y "Preparar en segundo plano" a Servidores.
- Cuenta en dos columnas con la skin a la derecha; "Personalizar portada" pasa a la pestaña Owner.
- Barras de desplazamiento oscuras y botón "← Inicio" en todas las secciones.

## 0.4.2

- Arregla 6 controles que fallaban o engañaban al jugador.
- Ajustes más claros: aviso de Minecraft con "Preparar ahora", opciones de Discord solo cuando se pueden usar, y botones de Discord y GitHub arriba. La flecha de actualización solo aparece cuando hay una versión nueva.
- Biblioteca, Servidores y Rendimiento con un solo título por pantalla: versiones estables por defecto (snapshots con un interruptor), Registros dentro de Herramientas avanzadas, lista de servidores antes del formulario, un solo control de RAM y el resto de Rendimiento plegado en "Avanzado".
- La lectura de consumo y la detección del equipo ya no congelan la ventana.
- Los checks de macOS ya no se quedan sin Mac.

## 0.4.1

- Activa la red de servidores: el launcher trae la clave pública con la que verifica la lista firmada de tus servidores.
- Panel de owner: conecta tu GitHub una vez (el token queda en el llavero del sistema) y edita desde el launcher el nombre, color, logo, fondo y noticias de tu red, y por servidor sus datos, RAM, mods de Modrinth (con versión fijada o la última), archivos propios y apariencia. Publicar crea un solo commit en `network/` y la Action firma y publica; el panel muestra el progreso. La clave privada nunca pasa por el equipo.
- Nuevo Client ID de Microsoft (`c7d2ee0d-7dda-4de0-8e45-198e287ddc8b`). El anterior pertenecía a un directorio de Azure desactivado y ya no puede iniciar sesión.
- El modo red solo se activa con una lista verificada que tenga servidores.

## 0.4.0

- Red de servidores del owner: lista firmada con Ed25519, un manifiesto por servidor con SHA-512 y tamaño de cada archivo, y sincronización al pulsar Jugar (descarga lo nuevo, retira lo quitado, aparta los mods ajenos sin borrarlos y entra directo al servidor).
- Personalización del launcher desde la red: nombre, color, logo, fondo y noticias.
- Action `Publish server network` y generador `npm run network:build` que resuelven Modrinth, calculan hashes y firman.
- Las instancias de servidores no aceptan instalar ni desactivar mods a mano.
- RAM recomendada por servidor, que nunca supera la mitad de la memoria del equipo y avisa si no alcanza.
- Descargas de la red en paralelo y preparación en segundo plano al abrir el launcher.
- Modo red: con una red configurada se ocultan las herramientas generales; Ajustes → Herramientas avanzadas las muestra.
- Orden de acciones: Biblioteca agrupa sus herramientas en Mantenimiento, Gestionar instancia y Problemas, sin el botón repetido de contenido; Perfil recomendado y Modos de juego pasan a Rendimiento; Importar skin pasa a Cuenta; la lista de tu red queda solo en Servidores.

- Nueva interfaz monocromática glass para el launcher y los módulos dentro del juego.
- Editor HUD individual con arrastre, escala y opacidad por elemento.
- Perfiles completos de rendimiento y HUD por servidor, modo captura y búsqueda de módulos.
- Descargas reanudables con velocidad, tamaño, hashes y actualización transaccional.
- Historial de respaldos, restauración segura, rollback de cierres y perfiles portátiles.
- Gestor de mods por versión con dependencias, manifiesto propio y preservación de contenido manual.
- Recomendaciones por RAM, CPU, GPU y batería; telemetría y benchmark A/B.
- Verificación de integridad, limpieza segura, política de firma y CI para Windows/macOS.
- Hash obligatorio en toda descarga y Fabric Installer fijado por SHA-256.
- Visor de registros y cierres con copia en un clic.
- Ajustes de Java con presets y argumentos JVM validados (los perfiles importados ya no pueden ejecutar programas).
- Varias cuentas Microsoft con cambio rápido y renovación de sesión.
- Lista de servidores con ping y entrada directa.
- Resource packs y shaders se activan de verdad desde el launcher.
- Modos de juego Bedwars, UHC y práctica con HUD y keybinds propios.
- Discord Rich Presence opcional y comparación de FPS antes/después.

## 0.3.9

- Corrige el inicio cruzado entre Windows y macOS: los argumentos exclusivos de macOS ya no se aplican en Windows.
- Oculta la consola auxiliar al ejecutar Minecraft y Fabric en Windows.
- Usa el runtime Java administrado por Aureus en preparación, estado y diagnósticos.
- Corrige el reemplazo de archivos descargados y configuraciones existentes en Windows.
- Usa `%APPDATA%` para localizar Minecraft de forma fiable en Windows.
- Sincroniza la configuración HUD actual y oculta la lista técnica de compatibilidad.
- Mejora los diagnósticos para leer el registro de la instancia seleccionada.
- Integra y activa The Better Default Pack por defecto en Minecraft 1.21.11, tanto en Windows como en macOS.
- Añade Simple Voice Chat para Fabric, con resolución automática de la versión compatible en cada instancia.

## 0.3.8

- Rediseña el panel de módulos dentro de Minecraft con tarjetas modernas, filtros y estados interactivos.
- Añade iconos reales, barras y valores de durabilidad para armadura, herramientas y armas.
- Incorpora contadores PvP para manzanas, tótems, cargas de viento, cristales, perlas y pociones.
- Integra Item Counter y su dependencia para ampliar los objetos configurables.
- Simplifica Biblioteca y Ajustes, agrupando las herramientas poco frecuentes en desplegables.

## 0.3.7

- Rediseña el menú dentro de Minecraft como un panel de módulos visuales con estado verde/gris.
- Oculta por defecto la línea técnica con los nombres de los mods instalados, incluso al migrar configuraciones antiguas.
- Añade módulos propios de dirección y bioma al HUD configurable.
- Incorpora para Fabric 1.21.11 HUD editable, minimapa, tooltips de shulkers, barras de efectos, inventario organizado, Mouse Tweaks y HUD de montura.
- Resuelve automáticamente esos complementos y sus dependencias en otras versiones cuando exista una compilación compatible.

## 0.3.6

- Simplifica Inicio a una única acción PLAY que prepara Minecraft automáticamente.
- Bloquea el inicio sin una cuenta Microsoft válida y dirige a Cuenta mediante una notificación.
- Elimina de Inicio la tarjeta con PID y cronómetro y evita reconstruir procesos ajenos al abrir Aureus.

## 0.3.5

- Publica una actualización únicamente cuando macOS y Windows estén completos.
- Sustituye el error técnico de plataforma por un estado comprensible de preparación.

## 0.3.4

- Corrige la falsa detección de Minecraft ejecutándose en Windows.
- Limpia automáticamente el panel después de cancelar un inicio.
- Añade estado y progreso de actualizaciones en la esquina superior derecha.

## 0.3.3

- Evita que PowerShell aparezca al iniciar Aureus en Windows.
- Ejecuta la detección de procesos y memoria en segundo plano.

## 0.3.2

- Añade Debugify y FPSFlow al stack estable de Fabric 1.21.11.
- Añade Bura y Rhenium como experimentales opcionales con respaldo previo.
- Incorpora perfiles Competitivo PvP y Batería.
- Añade comparación A/B de FPS, 1% low y memoria.
- Sincroniza automáticamente distancia, simulación y límite de FPS con el mod.

## 0.3.1

- Preparar Minecraft ya no inicia el juego.
- Añade confirmación previa con versión, instancia, memoria, perfil y contenido.
- Permite abrir Rendimiento para configurar antes de iniciar o cancelar el arranque.

## Unreleased

- Added persistent launcher instances with validated memory and JVM settings.
- Added local diagnostics for Java, Fabric, Fabric API, Aureus and Minecraft logs.
- Added automatic preparation of Fabric Loader, Fabric API and Aureus.
- Added simplified navigation, customizable animated cover and collapsible sidebar.
- Added in-game optimization profiles, adaptive particles and dockable settings menu.
- Added macOS and Windows quality checks in GitHub Actions.
