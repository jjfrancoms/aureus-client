import { createIcons, Activity, AppWindow, ArrowLeft, CloudDownload, Coffee, Copy, Cpu, Crown, Download, FileSearch, FlaskConical, FolderOpen, Gamepad2, Gauge, GitCompare, ImagePlus, Info, Library, ListChecks, Lock, LogIn, LogOut, MemoryStick, Newspaper, Package, PackageSearch, PanelTop, Power, Puzzle, RefreshCw, ScrollText, Server, Settings, Settings2, Share2, ShieldCheck, SlidersHorizontal, Sparkles, Stethoscope, Trash2, Type, UserPlus, UserRound, Wrench, X } from "lucide";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { check } from "@tauri-apps/plugin-updater";
import { exit, relaunch } from "@tauri-apps/plugin-process";
import { siDiscord, siGithub } from "simple-icons";
import { loadOwnerPanel, setupOwner, type HomeBranding } from "./owner";
import { paintAvatar, renderSkinBody, renderSkinHead, SkinViewer } from "./skin-head";

type Status = { clientId: string; minecraftVersion: string; minecraftDirectory: string | null; modInstalled: boolean; javaAvailable: boolean; fabricInstalled: boolean; fabricApiInstalled: boolean };
type LoginStart = { authorizationUrl: string };
type MinecraftSession = { username: string; uuid: string };
type Diagnostics = { operatingSystem: string; architecture: string; javaVersion: string; minecraftDirectory: string; fabricInstalled: boolean; fabricApiInstalled: boolean; aureusInstalled: boolean; latestLogTail: string };
type LaunchProgress = { percent: number; stage: string; detail: string };
type RuntimeStatus = { running: boolean; pid: number | null; startedAt: number | null };
type MinecraftVersionEntry = { id: string; versionType: string; releaseTime: string; installed: boolean };
type SelectedVersionStatus = { version: string; prepared: boolean; mode: string; modCount: number };
type ContentEntry = { name: string; kind: string; enabled: boolean; size: number; sha256: string };
type HardwareProfile = { memoryMb: number; cpuThreads: number; recommendedMemoryMb: number; profile: string; renderDistance: number; simulationDistance: number; gpuName: string; onBattery: boolean; operatingSystem: string };
type CrashAnalysis = { detected: boolean; summary: string; suspectedMods: string[]; actions: string[] };
type StoredAccount = { username: string; uuid: string; active: boolean; ready: boolean };
type ModrinthHit = { project_id: string; slug: string; title: string; description: string; downloads: number; icon_url?: string };
type BenchmarkReport = { available: boolean; averageFps: number; onePercentLow: number; memoryUsedMb: number; samples: number; recommendation: string };
type BackupEntry = { path: string; createdAt: number; size: number };
type IntegrityReport = { valid: boolean; verifiedFiles: number; missingFiles: string[]; modifiedFiles: string[]; unmanagedFiles: string[]; summary: string };
type DownloadMetrics = { downloadedBytes: number; totalBytes: number; bytesPerSecond: number };
type SystemTelemetry = { processCpuPercent: number; processMemoryMb: number; gpuName: string; onBattery: boolean; thermalState: string };
type ModImpactReport = { modCount: number; totalSizeMb: number; likelyVisualCost: string[]; largeFiles: string[]; recommendation: string };
type ManagedInstance = { id: string; name: string; minecraftVersion: string; memoryMb: number; resolutionWidth: number; resolutionHeight: number; javaPath: string | null; jvmArgs: string[]; profile: string; createdAt: number };
type SavedServer = { id: string; name: string; address: string };
type ServerStatus = { online: boolean; latencyMs: number | null; version: string; playersOnline: number; playersMax: number; motd: string; favicon: string | null; error: string | null };
type GameMode = { id: string; label: string; description: string; customized: boolean; keybindCount: number; active: boolean };
type DiscordStatus = { available: boolean; enabled: boolean; showServer: boolean };
type BenchmarkEntry = { id: string; label: string; measuredAt: number; averageFps: number; onePercentLow: number; memoryUsedMb: number; samples: number; memoryMb: number; enabledMods: number; mode: string | null; profile: string };
type BenchmarkComparison = { fpsDelta: number; fpsPercent: number; lowDelta: number; lowPercent: number; memoryDelta: number; verdict: string; warnings: string[]; changes: string[] };
type JavaPreset = { id: string; label: string; memoryMb: number; jvmArgs: string[]; description: string };
type LogFile = { id: string; label: string; kind: string; modified: number; size: number };
type LogContent = { id: string; label: string; text: string; truncated: boolean; size: number };
type NewsItem = { title: string; body: string; date: string };
type NetworkServer = { id: string; instanceId: string; name: string; description: string; address: string; minecraft: string; accent: string | null; logo: string | null; background: string | null; news: NewsItem[]; fileCount: number; synced: boolean; mapUrl?: string | null };
type NetworkOverview = { configured: boolean; fromCache: boolean; error: string | null; name: string; accent: string | null; logo: string | null; background: string | null; news: NewsItem[]; servers: NetworkServer[] };
type NetworkSyncResult = { instanceId: string; name: string; address: string; minecraft: string; downloaded: number; unchanged: number; removed: number; disabled: string[]; memoryMb: number; memoryWarning: string | null };
type ViewName = "home" | "instances" | "servers" | "performance" | "account" | "settings" | "owner";

const el = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const all = <T extends HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];
const pageCopy: Record<ViewName, [string, string]> = {
  home: ["Inicio", "Prepara Minecraft para jugar con Aureus."],
  instances: ["Biblioteca", "Elige una versión de Minecraft y Aureus prepara todo lo necesario."],
  servers: ["Servidores", "Comprueba si están en línea y entra directo desde Aureus."],
  performance: ["Rendimiento", "Ajusta el perfil y la memoria según tu equipo. Los cambios se guardan solos."],
  account: ["Cuenta", "Gestiona Microsoft, la licencia y el acceso sin conexión."],
  settings: ["Ajustes", "Elige cómo funciona Aureus en este equipo."],
  owner: ["Owner", "Edita tu red y publícala para tus jugadores."],
};
// Enlaces de la barra superior. Pega aquí la invitación de tu servidor de
// Discord (https://discord.gg/…); mientras esté vacía, el ícono no se muestra.
const DISCORD_INVITE_URL = "https://discord.gg/uvfgdDteEP";
const GITHUB_REPOSITORY_URL = "https://github.com/jjfrancoms/aureus-client";
const isDiscordInvite = (url: string) => /^https:\/\/(discord\.gg|discord\.com\/invite)\/[A-Za-z0-9-]+\/?$/.test(url);
let activeInstance: ManagedInstance | null = null;
let toastTimer: number | undefined;
let selectedMinecraftVersion = "1.21.11";
let selectedInstanceId = "1.21.11";
let updateInProgress = false;
let pendingUpdate: NonNullable<Awaited<ReturnType<typeof check>>> | null = null;
let minecraftSession: MinecraftSession | null = null;
let installInProgress = false;
let launchRequestInProgress = false;
let gameLaunchInProgress = false;
let backgroundObjectUrl: string | null = null;
let pendingServer: SavedServer | null = null;
let network: NetworkOverview | null = null;
let savedServerCount = 0;
let versionCatalog: MinecraftVersionEntry[] = [];
// Texto del contenido preparado ("Fabric · 12 mods"); vacío si falta preparar.
let selectedContentCopy = "";
let hardwareRecommendation: HardwareProfile | null = null;
let hardwareDetection: Promise<void> | null = null;
let networkSyncInProgress = false;
let networkPrefetch: Promise<unknown> | null = null;
// Cada intento de inicio recibe un número; cancelar lo invalida, así una
// respuesta que llega tarde no reabre el diálogo ni deja Minecraft abierto.
let launchSession = 0;
let launchLocked = false;

async function installPendingUpdate() {
  if (!pendingUpdate || updateInProgress) return;
  const title = el<HTMLElement>("#updater-title");
  const status = el<HTMLElement>("#updater-status");
  const progress = el<HTMLElement>("#update-progress");
  const bar = el<HTMLElement>("#update-progress-bar");
  const button = el<HTMLButtonElement>("#check-update-now");
  updateInProgress = true;
  button.disabled = true;
  const version = pendingUpdate.version;
  const globalButton = el<HTMLButtonElement>("#global-update");
  const globalLabel = el<HTMLElement>("#global-update-label");
  globalButton.disabled = true;
  setUpdateArrow(`Descargando Aureus ${version}…`);
  globalLabel.textContent = "0%";
  title.textContent = `Instalando Aureus ${version}`;
  status.textContent = "Descargando y verificando la firma…";
  progress.hidden = false;
  try {
    let downloaded = 0;
    let total = 0;
    await pendingUpdate.downloadAndInstall(event => {
      if (event.event === "Started") total = event.data.contentLength ?? 0;
      if (event.event === "Progress") downloaded += event.data.chunkLength;
      if (event.event === "Finished") downloaded = total || downloaded;
      const percent = total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : 0;
      bar.style.width = `${percent}%`;
      status.textContent = total > 0 ? `Descargando y verificando… ${percent}%` : "Instalando actualización verificada…";
      globalLabel.textContent = total > 0 ? `${percent}%` : "…";
    });
    title.textContent = "Actualización instalada";
    status.textContent = "Reiniciando Aureus…";
    bar.style.width = "100%";
    pendingUpdate = null;
    await relaunch();
  } catch (error) {
    title.textContent = "No se pudo actualizar";
    status.textContent = String(error);
    progress.hidden = true;
    globalLabel.textContent = "";
    setUpdateArrow(`Reintentar la actualización a Aureus ${version}`);
    showNotice(`Actualización no completada: ${String(error)}`, "error");
  } finally {
    updateInProgress = false;
    button.disabled = false;
    globalButton.disabled = false;
  }
}

async function checkForAureusUpdate(manual = false) {
  if (updateInProgress) return;
  const title = el<HTMLElement>("#updater-title");
  const status = el<HTMLElement>("#updater-status");
  const button = el<HTMLButtonElement>("#check-update-now");
  const globalButton = el<HTMLButtonElement>("#global-update");
  const globalLabel = el<HTMLElement>("#global-update-label");
  updateInProgress = true;
  button.disabled = true;
  button.textContent = "Buscando…";
  title.textContent = "Buscando actualización…";
  status.textContent = "Consultando el canal estable de Aureus.";
  try {
    pendingUpdate = await check();
    if (!pendingUpdate) {
      title.textContent = "Aureus está actualizado";
      status.textContent = "Tienes la versión estable más reciente.";
      button.textContent = "Buscar ahora";
      globalButton.hidden = true;
      globalLabel.textContent = "";
      if (manual) showNotice("No hay actualizaciones disponibles.", "success");
      return;
    }
    title.textContent = `Aureus ${pendingUpdate.version} está disponible`;
    // La descripción de la release está pensada para la página de descargas;
    // aquí basta un resumen y un enlace a las novedades de esa versión.
    const notesUrl = `${GITHUB_REPOSITORY_URL}/releases/tag/v${encodeURIComponent(pendingUpdate.version)}`;
    const notesLink = Object.assign(document.createElement("button"), { type: "button", className: "text-link", textContent: "Ver novedades" });
    notesLink.addEventListener("click", () => void openUrl(notesUrl).catch(error => showNotice(`No se pudo abrir el enlace: ${String(error)}`, "error")));
    status.replaceChildren("Trae mejoras y correcciones. · ", notesLink);
    button.textContent = "Descargar actualización";
    globalButton.hidden = false;
    globalButton.disabled = false;
    globalLabel.textContent = "";
    setUpdateArrow(`Actualizar Aureus a ${pendingUpdate.version}. Se descarga, se verifica y Aureus se reinicia.`);
    showNotice(`Nueva versión ${pendingUpdate.version} disponible.`, "neutral");
  } catch (error) {
    const message = String(error);
    const platformPending = message.includes("fallback platforms") || message.includes("platforms` object");
    title.textContent = platformPending ? "Actualización de Windows en preparación" : "No se pudo comprobar";
    status.textContent = platformPending ? "macOS terminó primero. Aureus volverá a comprobar cuando el instalador de Windows esté publicado." : message;
    button.textContent = "Reintentar";
    // La flecha solo aparece cuando hay una versión nueva publicada; los
    // errores de comprobación se muestran en Ajustes › Actualizaciones.
    globalButton.hidden = !pendingUpdate;
    globalButton.disabled = false;
    if (manual) showNotice(platformPending ? "La versión de Windows todavía se está generando. Intenta nuevamente en unos minutos." : `No se pudo buscar actualizaciones: ${message}`, platformPending ? "neutral" : "error");
  } finally {
    updateInProgress = false;
    button.disabled = false;
  }
}

function setUpdateArrow(description: string) {
  const button = el<HTMLButtonElement>("#global-update");
  button.title = description;
  button.setAttribute("aria-label", description);
}

const mediaDatabase = () => new Promise<IDBDatabase>((resolve, reject) => {
  const request = indexedDB.open("aureus-media", 1);
  request.onupgradeneeded = () => request.result.createObjectStore("assets");
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});

async function saveAsset(key: string, file: Blob) {
  const database = await mediaDatabase();
  await new Promise<void>((resolve, reject) => {
    const transaction = database.transaction("assets", "readwrite");
    transaction.objectStore("assets").put(file, key);
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error);
  });
  database.close();
}

async function loadAsset(key: string): Promise<Blob | null> {
  const database = await mediaDatabase();
  const value = await new Promise<Blob | null>((resolve, reject) => {
    const request = database.transaction("assets").objectStore("assets").get(key);
    request.onsuccess = () => resolve(request.result ?? null);
    request.onerror = () => reject(request.error);
  });
  database.close();
  return value;
}

async function removeAsset(key: string) {
  const database = await mediaDatabase();
  await new Promise<void>((resolve, reject) => {
    const transaction = database.transaction("assets", "readwrite");
    transaction.objectStore("assets").delete(key);
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error);
  });
  database.close();
}

// Fondo de Inicio: la portada propia del jugador manda; si no tiene, se usa
// la de la red. Puede ser imagen, GIF, WebP animado o video en bucle.
let localCover = false;
let networkBackground: string | null = null;
let gameRunning = false;

function setStageMedia(src: string | null, video: boolean) {
  const image = el<HTMLImageElement>("#custom-background");
  const player = el<HTMLVideoElement>("#custom-background-video");
  image.hidden = true;
  image.removeAttribute("src");
  player.pause();
  player.hidden = true;
  player.removeAttribute("src");
  player.load();
  const stage = el(".launcher-stage");
  stage.classList.toggle("has-media", Boolean(src));
  // La imagen se ve entera; el hueco que sobra lo rellena una copia difuminada.
  if (src && !video) stage.style.setProperty("--stage-backdrop", `url("${src.replace(/"/g, "%22")}")`);
  else stage.style.removeProperty("--stage-backdrop");
  if (!src) return;
  if (video) {
    player.src = src;
    player.hidden = false;
    syncBackgroundPlayback();
  } else {
    image.src = src;
    image.hidden = false;
  }
}

// El video solo se reproduce en Inicio, con la ventana visible, sin Minecraft
// abierto y si el jugador no pidió reducir animaciones.
function syncBackgroundPlayback() {
  const player = el<HTMLVideoElement>("#custom-background-video");
  if (player.hidden) return;
  const paused = gameRunning || document.hidden || !document.body.classList.contains("home-active")
    || document.documentElement.classList.contains("reduce-motion");
  if (paused) player.pause();
  else void player.play().catch(() => undefined);
}

// ── Vista previa del Inicio desde Owner ────────────────────────────────────
// Guarda cómo estaba la marca y el fondo, aplica la apariencia del borrador y
// lo restaura todo al salir. No cambia nada guardado.
type HomeSnapshot = { mark: Node[]; hasLogo: boolean; name: string; title: string; accent: string; media: string | null; video: boolean };
let homePreview: HomeSnapshot | null = null;

// focus "logo" resalta dónde aparece el logo; "background" muestra el fondo.
function startHomePreview(branding: HomeBranding, focus: "logo" | "background") {
  const mark = el(".brand-mark");
  const image = el<HTMLImageElement>("#custom-background");
  const player = el<HTMLVideoElement>("#custom-background-video");
  homePreview ??= {
    mark: [...mark.childNodes].map(node => node.cloneNode(true)),
    hasLogo: mark.classList.contains("has-logo"),
    name: el(".brand-name").textContent ?? "",
    title: document.title,
    accent: document.documentElement.style.getPropertyValue("--network-accent"),
    media: !player.hidden ? player.getAttribute("src") : !image.hidden ? image.getAttribute("src") : null,
    video: !player.hidden,
  };
  const root = document.documentElement;
  if (branding.accent && SAFE_COLOR.test(branding.accent)) root.style.setProperty("--network-accent", branding.accent);
  else root.style.removeProperty("--network-accent");
  if (branding.name) el(".brand-name").textContent = branding.name.toUpperCase();
  if (branding.logo) {
    mark.replaceChildren(Object.assign(document.createElement("img"), { src: branding.logo, alt: "" }));
    mark.classList.add("has-logo");
  }
  setStageMedia(branding.background, branding.background?.startsWith("data:video/") ?? false);
  root.classList.add("home-preview");
  root.classList.toggle("home-preview-logo", focus === "logo");
  el("#home-preview-text").textContent = focus === "logo"
    ? (branding.logo ? "Tu logo va en el círculo de arriba a la izquierda; se recorta al centro." : "Todavía no elegiste un logo: se ve el ícono de Aureus.")
    : "Así verán el Inicio tus jugadores con los cambios sin publicar.";
  switchView("home");
}

function endHomePreview() {
  const saved = homePreview;
  if (!saved) return;
  homePreview = null;
  const root = document.documentElement;
  root.classList.remove("home-preview", "home-preview-logo");
  const mark = el(".brand-mark");
  mark.replaceChildren(...saved.mark);
  mark.classList.toggle("has-logo", saved.hasLogo);
  el(".brand-name").textContent = saved.name;
  document.title = saved.title;
  if (saved.accent) root.style.setProperty("--network-accent", saved.accent);
  else root.style.removeProperty("--network-accent");
  setStageMedia(saved.media, saved.video);
}

function displayBackground(blob: Blob | null) {
  if (backgroundObjectUrl) {
    URL.revokeObjectURL(backgroundObjectUrl);
    backgroundObjectUrl = null;
  }
  el("#remove-background").hidden = !blob;
  localCover = Boolean(blob);
  if (!blob) {
    // Sin portada propia vuelve el fondo de la red, si hay.
    setStageMedia(networkBackground, networkBackground?.startsWith("data:video/") ?? false);
    return;
  }
  backgroundObjectUrl = URL.createObjectURL(blob);
  setStageMedia(backgroundObjectUrl, blob.type.startsWith("video/"));
}

// Skin importada en este equipo; se usa en la vista previa cuando no hay cuenta activa.
function displaySkin(blob: Blob | null, name = "Skin importada", slim?: boolean) {
  if (!blob) return;
  el("#skin-name").textContent = name;
  if (previewOwner !== "local") resetSkinModel();
  previewOwner = "local";
  void showSkinModel(blob, slim, () => !minecraftSession);
}

// Vista previa que se gira con el puntero. La imagen fija guardada se muestra
// mientras llega la skin, y el visor la reemplaza en cuanto puede dibujarla.
let skinViewerInstance: SkinViewer | null = null;
const skinViewer = () => (skinViewerInstance ??= new SkinViewer(el(".skin-canvas")));
let previewSkin: Blob | null = null;
let previewOwner: string | null = null; // uuid de la cuenta o "local"

function resetSkinModel() {
  void skinViewerInstance?.setSkin(null);
  previewSkin = null;
}

async function showSkinModel(png: Blob, slim: boolean | undefined, stillWanted: () => boolean) {
  const viewer = skinViewer();
  const shown = await viewer.setSkin(png, slim);
  if (!stillWanted()) return;
  if (!shown) return;
  previewSkin = png;
  const canvas = el(".skin-canvas");
  canvas.style.removeProperty("background-image");
  canvas.classList.add("has-skin");
  el<HTMLInputElement>("#skin-slim").checked = viewer.isSlim;
}

type NoticeAction = { label: string; run: () => unknown };

function showNotice(message: string, tone: "neutral" | "success" | "error" = "neutral", action?: NoticeAction) {
  const notice = el("#notice");
  const button = el<HTMLButtonElement>("#notice-action");
  el("#notice-text").textContent = message;
  notice.dataset.tone = tone;
  button.hidden = !action;
  button.disabled = false;
  button.textContent = action?.label ?? "";
  button.onclick = action ? () => { button.disabled = true; void action.run(); } : null;
}

function showToast(message: string, tone: "success" | "error" = "success") {
  const toast = el("#toast");
  window.clearTimeout(toastTimer);
  toast.textContent = message;
  toast.dataset.tone = tone;
  toast.hidden = false;
  requestAnimationFrame(() => toast.classList.add("visible"));
  toastTimer = window.setTimeout(() => {
    toast.classList.remove("visible");
    window.setTimeout(() => { toast.hidden = true; }, 180);
  }, 3200);
}

function switchView(view: ViewName) {
  // Salir de Inicio termina la vista previa de la red y devuelve lo de antes.
  if (homePreview && view !== "home") endHomePreview();
  all(".nav-item, .rail-btn[data-view]").forEach(button => {
    const active = button.dataset.view === view;
    button.classList.toggle("active", active);
    button.setAttribute("aria-current", active ? "page" : "false");
  });
  all(".view").forEach(panel => panel.classList.toggle("active", panel.dataset.viewPanel === view));
  el("#page-title").textContent = pageCopy[view][0];
  el("#page-description").textContent = pageCopy[view][1];
  localStorage.setItem("aureus.view", view);
  document.body.classList.toggle("home-active", view === "home");
  document.body.dataset.view = view;
  syncBackgroundPlayback();
  document.querySelector("main")?.scrollTo({ top: 0, behavior: "smooth" });
  if (view === "owner") void loadOwnerPanel();
  if (view === "performance") void detectHardware();
}

function applyStatus(status: Status) {
  el("#java-status").textContent = status.javaAvailable ? "Listo" : "No detectado";
  el("#mc-status").textContent = status.minecraftDirectory ? status.minecraftVersion : "No detectado";
  el("#mod-status").textContent = status.modInstalled ? "Instalado" : "Pendiente";
  el("#minecraft-path").textContent = status.minecraftDirectory ?? "No se encontró la carpeta de Minecraft";
  el("#client-id").textContent = status.clientId;
}

async function refresh() {
  try {
    const [status, selected] = await Promise.all([
      invoke<Status>("launcher_status"), invoke<SelectedVersionStatus>("selected_version_status")
    ]);
    applyStatus(status);
    all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = false);
    showVersionStatus(selected);
    all<HTMLButtonElement>(".install-action").forEach(button => button.textContent = selected.prepared ? "Reparar" : "Preparar");
    const ready = selected.prepared && status.javaAvailable;
    el("#health-label").textContent = ready ? "LISTO" : "ACCIÓN NECESARIA";
    el("#health-detail").textContent = ready ? `Minecraft ${selected.version} está preparado` : selected.prepared ? "Java necesita reparación" : `Prepara Minecraft ${selected.version}`;
    if (selected.prepared) showNotice(`Minecraft ${selected.version} está preparado.`, "success");
    else showNotice(`Minecraft ${selected.version} aún no está preparado. Jugar lo prepara la primera vez, o puedes hacerlo ahora.`, "neutral", { label: "Preparar ahora", run: installMod });
  } catch (error) {
    showNotice(`No se pudo revisar el sistema: ${String(error)}`, "error");
  }
}

// El aviso superior y el botón Preparar ya dicen si falta preparar; aquí solo se
// muestra qué contiene la versión cuando ya está lista.
function showVersionStatus(status: SelectedVersionStatus) {
  selectedContentCopy = !status.prepared ? "" : status.mode === "aureus" ? "Aureus completo" : status.mode === "fabric" ? `Fabric · ${status.modCount} mods` : status.mode === "vanilla" ? "Vanilla preparado" : "";
  el("#version-compatibility").textContent = selectedContentCopy;
}

async function installMod() {
  if (installInProgress) {
    showToast("La preparación ya está en curso.", "error");
    return false;
  }
  installInProgress = true;
  showNotice(`Preparando Minecraft ${selectedMinecraftVersion}…`);
  all<HTMLButtonElement>(".install-action").forEach(button => button.disabled = true);
  const metricsTimer = window.setInterval(async () => {
    try {
      const metrics = await invoke<DownloadMetrics>("download_metrics");
      if (!metrics.totalBytes) return;
      const downloaded = (metrics.downloadedBytes / 1048576).toFixed(1);
      const total = (metrics.totalBytes / 1048576).toFixed(1);
      const speed = (metrics.bytesPerSecond / 1048576).toFixed(1);
      el("#launch-detail").textContent = `${downloaded} / ${total} MB · ${speed} MB/s`;
    } catch { /* The native core may still be starting. */ }
  }, 400);
  try {
    const path = await invoke<string>("install_selected_version");
    selectedInstanceId = selectedMinecraftVersion;
    await refreshManagedInstances(selectedInstanceId);
    await refresh();
    showNotice(`Instalación completada: ${path}`, "success");
    all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = false);
    return true;
  } catch (error) {
    showNotice(`No se pudo instalar: ${String(error)}`, "error");
    return false;
  } finally {
    installInProgress = false;
    window.clearInterval(metricsTimer);
    all<HTMLButtonElement>(".install-action").forEach(button => button.disabled = false);
  }
}

// ── Red de servidores del owner ─────────────────────────────────────────────
// Cuando el launcher trae una red configurada, PLAY entra al servidor elegido
// después de sincronizar sus mods; las instancias personales siguen
// disponibles desde Biblioteca.
const SAFE_COLOR = /^#[0-9a-fA-F]{6}$/;

function preferredNetworkServer(): NetworkServer | null {
  if (!network?.configured || !network.servers.length) return null;
  const selected = network.servers.find(server => server.instanceId === selectedInstanceId);
  if (selected) return selected;
  const saved = localStorage.getItem("aureus.networkServer");
  return network.servers.find(server => server.id === saved) ?? network.servers[0];
}

function networkModeActive() {
  return Boolean(preferredNetworkServer()) && (selectedInstanceId.startsWith("server-") || localStorage.getItem("aureus.mode") !== "personal");
}

function rememberPersonalMode() {
  localStorage.setItem("aureus.mode", "personal");
  updateNetworkStage();
}

function updateNetworkStage() {
  const server = networkModeActive() ? preferredNetworkServer() : null;
  const title = el(".stage-placeholder strong");
  const subtitle = el(".stage-placeholder span");
  if (server) {
    title.textContent = server.name;
    subtitle.textContent = `${server.address} · tus mods se actualizan al jugar`;
  } else {
    title.textContent = network?.configured && network.name ? network.name : "Aureus";
    subtitle.textContent = "";
  }
}

function applyNetworkBranding(overview: NetworkOverview) {
  const root = document.documentElement;
  if (overview.accent && SAFE_COLOR.test(overview.accent)) root.style.setProperty("--network-accent", overview.accent);
  else root.style.removeProperty("--network-accent");
  if (overview.name) {
    el(".brand-name").textContent = overview.name.toUpperCase();
    document.title = overview.name;
  }
  const mark = el(".brand-mark");
  if (overview.logo) {
    const image = Object.assign(document.createElement("img"), { src: overview.logo, alt: "" });
    mark.replaceChildren(image);
    mark.classList.add("has-logo");
  }
  // La portada del owner solo se usa si el jugador no puso una propia.
  networkBackground = overview.background ?? null;
  if (!localCover && networkBackground) setStageMedia(networkBackground, networkBackground.startsWith("data:video/"));
}

// «2026-12-23» → «23 dic»; el año solo si no es el actual. Otro texto queda igual.
function newsDate(value: string) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value.trim());
  if (!match) return value;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  const options: Intl.DateTimeFormatOptions = { day: "numeric", month: "short" };
  if (date.getFullYear() !== new Date().getFullYear()) options.year = "numeric";
  return date.toLocaleDateString("es", options).replace(".", "");
}

function newsList(items: NewsItem[]) {
  const list = document.createElement("div");
  list.className = "network-news";
  for (const item of items.slice(0, 5)) {
    const entry = document.createElement("article");
    const heading = Object.assign(document.createElement("strong"), { textContent: item.title });
    const date = Object.assign(document.createElement("small"), { textContent: newsDate(item.date) });
    const body = Object.assign(document.createElement("p"), { textContent: item.body });
    entry.append(heading, date, body);
    list.append(entry);
  }
  return list;
}

// Estado de instalación de cada servidor de la red (preparación en segundo
// plano incluida), para mostrarlo dentro de su tarjeta.
const installNotes = new Map<string, string>();
let prefetchServerId: string | null = null;

function setInstallNote(id: string, text: string) {
  installNotes.set(id, text);
  const pill = document.querySelector<HTMLElement>(`.network-server[data-server-id="${CSS.escape(id)}"] .server-install`);
  if (pill) pill.textContent = text;
}

function networkCard(server: NetworkServer) {
  const card = document.createElement("article");
  card.className = "network-server";
  card.dataset.serverId = server.id;
  if (server.accent && SAFE_COLOR.test(server.accent)) card.style.setProperty("--server-accent", server.accent);
  const icon = document.createElement("div");
  icon.className = "network-server-icon";
  if (server.logo) icon.append(Object.assign(document.createElement("img"), { src: server.logo, alt: "" }));
  else icon.textContent = server.name.slice(0, 1).toUpperCase();
  const copy = document.createElement("div");
  copy.className = "network-server-copy";
  copy.append(
    Object.assign(document.createElement("strong"), { textContent: server.name }),
    Object.assign(document.createElement("small"), { textContent: `${server.address} · Minecraft ${server.minecraft}` }),
  );
  if (server.description) copy.append(Object.assign(document.createElement("p"), { textContent: server.description }));
  // Dos etiquetas: si el servidor contesta y si ya está descargado en este equipo.
  const online = Object.assign(document.createElement("span"), { className: "server-pill server-online", textContent: "Comprobando…" });
  online.dataset.state = "checking";
  const install = Object.assign(document.createElement("span"), {
    className: "server-pill server-install",
    textContent: installNotes.get(server.id) ?? (server.synced ? "Instalado" : "Se descarga al jugar"),
  });
  const pills = Object.assign(document.createElement("div"), { className: "server-pills" });
  pills.append(online, install);
  copy.append(pills);
  const play = Object.assign(document.createElement("button"), { className: "primary", textContent: "Jugar" });
  play.addEventListener("click", () => void playNetworkServer(server));
  const actions = Object.assign(document.createElement("div"), { className: "network-server-actions" });
  // Mapa en vivo (squaremap, BlueMap…) para ver el mundo y a los jugadores antes de entrar.
  if (server.mapUrl) {
    const map = Object.assign(document.createElement("button"), { className: "secondary", type: "button", textContent: "Mapa", title: "Ver el mapa en vivo del servidor" });
    map.addEventListener("click", () => {
      void invoke("open_server_map", { url: server.mapUrl, title: server.name }).catch(error => showNotice(`No se pudo abrir el mapa: ${String(error)}`, "error"));
    });
    actions.append(map);
  }
  actions.append(play);
  card.append(icon, copy, actions);
  void invoke<ServerStatus>("ping_server", { address: server.address }).then(status => {
    const sleeping = status.online && /offline/i.test(status.version.replace(/§./g, ""));
    online.dataset.state = sleeping ? "sleeping" : status.online ? "online" : "offline";
    online.textContent = sleeping ? "Apagado" : status.online
      ? `En línea · ${status.playersOnline}/${status.playersMax}${status.latencyMs !== null ? ` · ${status.latencyMs} ms` : ""}`
      : "Sin respuesta";
    online.title = sleeping ? "El servidor está apagado: enciéndelo desde su panel (por ejemplo, Aternos) para poder entrar." : status.error ?? "";
  }).catch(error => { online.dataset.state = "offline"; online.textContent = "Sin respuesta"; online.title = String(error); });
  if (server.news.length) card.append(newsList(server.news));
  return card;
}

function applyNetworkMode() {
  // Solo entra en modo red cuando hay una lista verificada con servidores; si
  // la red aún no se publicó o no carga, el launcher sigue en modo normal.
  const configured = Boolean(network?.configured && !network.error && network.servers.length);
  document.body.classList.toggle("has-network", configured);
  document.body.classList.toggle("network-mode", configured && localStorage.getItem("aureus.advancedTools") !== "true");
  updatePingAllButton();
}

// Al abrir el launcher deja listo el servidor elegido en segundo plano, así
// Jugar solo tiene que comprobar los archivos.
function prefetchNetworkServer() {
  const server = networkModeActive() ? preferredNetworkServer() : null;
  if (!server || network?.fromCache || localStorage.getItem("aureus.networkPrefetch") === "false") return;
  prefetchServerId = server.id;
  setInstallNote(server.id, "Preparando…");
  networkPrefetch = invoke<NetworkSyncResult>("sync_network_server", { id: server.id, quiet: true })
    .then(result => {
      setInstallNote(server.id, "Listo para jugar");
      if (result.memoryWarning) showNotice(result.memoryWarning, "error");
    })
    .catch(error => {
      console.warn("Preparación en segundo plano", error);
      setInstallNote(server.id, server.synced ? "Instalado" : "Se descarga al jugar");
    })
    .finally(() => { networkPrefetch = null; prefetchServerId = null; });
}

function renderNetwork(overview: NetworkOverview) {
  for (const id of ["#network-servers"]) {
    const panel = el(id);
    // Un 404 significa que la red todavía no se publicó: para el jugador no
    // hay nada que mostrar. Otros errores se resumen sin el texto técnico.
    const notPublished = Boolean(overview.error && /\b404\b/.test(overview.error));
    if (overview.error) console.warn("Red de servidores no disponible", overview.error);
    panel.hidden = !overview.configured || notPublished;
    if (panel.hidden) continue;
    const heading = document.createElement("div");
    heading.className = "panel-title";
    const title = document.createElement("div");
    title.append(
      Object.assign(document.createElement("span"), { className: "panel-kicker", textContent: overview.fromCache ? "SIN CONEXIÓN · ÚLTIMA LISTA VERIFICADA" : "SERVIDORES OFICIALES" }),
      Object.assign(document.createElement("h3"), { textContent: overview.name || "Red de servidores" }),
    );
    const recheck = Object.assign(document.createElement("button"), { className: "secondary", type: "button", textContent: "Comprobar estado", title: "Vuelve a comprobar si cada servidor está en línea" });
    recheck.addEventListener("click", () => { if (network) renderNetwork(network); });
    heading.append(title, recheck);
    const content: HTMLElement[] = [heading];
    if (overview.error) {
      content.push(Object.assign(document.createElement("p"), { className: "muted-copy", textContent: "No se pudo cargar la lista oficial de servidores. Revisa tu conexión; Aureus la vuelve a buscar cada vez que se abre." }));
    } else {
      const list = document.createElement("div");
      list.className = "network-server-list";
      list.append(...overview.servers.map(networkCard));
      content.push(list);
    }
    panel.replaceChildren(...content);
  }
  // Noticias de la red en su propia tarjeta, en la columna derecha.
  const newsPanel = el("#network-news-panel");
  const news = overview.configured && !overview.error ? overview.news : [];
  newsPanel.hidden = !news.length;
  el("#network-news").replaceChildren(...(news.length ? [newsList(news)] : []));
}

async function refreshNetwork() {
  try {
    network = await invoke<NetworkOverview>("network_overview");
    renderNetwork(network);
    if (network.configured && !network.error) applyNetworkBranding(network);
  } catch (error) {
    console.warn("No se pudo cargar la red de servidores", error);
  }
  applyNetworkMode();
  updateNetworkStage();
  if (network?.configured && !network.error) prefetchNetworkServer();
}

// Mientras Minecraft se inicia, las demás pestañas se ven pero no se pueden
// tocar: cambiar versión, memoria o servidor a mitad del inicio dejaría el
// juego con una mezcla de ajustes viejos y nuevos.
function lockLaunch(): number {
  launchSession += 1;
  if (!launchLocked) {
    launchLocked = true;
    document.documentElement.classList.add("launch-locked");
    all('.view:not([data-view-panel="home"])').forEach(view => { view.inert = true; });
  }
  return launchSession;
}

function unlockLaunch() {
  if (!launchLocked) return;
  launchLocked = false;
  document.documentElement.classList.remove("launch-locked");
  all('.view:not([data-view-panel="home"])').forEach(view => { view.inert = false; });
}

function launchStillWanted(session: number) {
  return session === launchSession;
}

function showLaunchProgress() {
  el("#launch-progress").hidden = false;
  el<HTMLButtonElement>("#cancel-launch").hidden = false;
}

// Devuelve el botón PLAY a su estado normal y libera los ajustes.
function resetLaunchProgress() {
  el("#launch-progress").hidden = true;
  el("#launch-progress-bar").style.width = "0%";
  el("#launch-percent").textContent = "0%";
  el("#launch-stage").textContent = "Preparando";
  el("#launch-detail").textContent = "Comprobando componentes…";
  el<HTMLButtonElement>("#cancel-launch").hidden = true;
  all<HTMLButtonElement>(".play-action").forEach(button => { button.hidden = false; button.disabled = false; });
  unlockLaunch();
}

// Un error deja el mensaje a la vista un momento y luego devuelve PLAY, para
// que el botón no quede tapado por un progreso que ya no avanza.
function failLaunch(session: number, stage: string, detail: string) {
  el("#launch-stage").textContent = stage;
  el("#launch-detail").textContent = detail;
  el<HTMLButtonElement>("#cancel-launch").hidden = true;
  unlockLaunch();
  window.setTimeout(() => { if (launchStillWanted(session)) resetLaunchProgress(); }, 2500);
}

async function playNetworkServer(server: NetworkServer) {
  if (networkSyncInProgress || launchRequestInProgress || installInProgress || launchLocked) {
    showToast("Aureus ya está procesando esta acción.", "error");
    return;
  }
  try {
    minecraftSession = await invoke<MinecraftSession | null>("ensure_active_session");
    if (minecraftSession) applyMinecraftSession(minecraftSession);
  } catch { minecraftSession = null; }
  if (!minecraftSession) {
    showToast("Inicia sesión con Microsoft para poder jugar.", "error");
    switchView("account");
    return;
  }
  const session = lockLaunch();
  networkSyncInProgress = true;
  localStorage.setItem("aureus.networkServer", server.id);
  localStorage.setItem("aureus.mode", "network");
  switchView("home");
  all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = true);
  showLaunchProgress();
  let ready = false;
  try {
    if (networkPrefetch) {
      showNotice(`Terminando de preparar ${server.name}…`);
      await networkPrefetch;
    }
    if (!launchStillWanted(session)) return;
    showNotice(`Actualizando ${server.name}…`);
    const result = await invoke<NetworkSyncResult>("sync_network_server", { id: server.id });
    if (!launchStillWanted(session)) return;
    selectedInstanceId = result.instanceId;
    selectedMinecraftVersion = result.minecraft;
    const changes = [
      result.downloaded ? `${result.downloaded} descargados` : "",
      result.removed ? `${result.removed} retirados` : "",
      result.disabled.length ? `${result.disabled.length} mods tuyos apartados en mods-desactivados` : "",
    ].filter(Boolean);
    if (result.memoryWarning) showNotice(result.memoryWarning, "error");
    else showNotice(`${result.name} está al día${changes.length ? `: ${changes.join(", ")}` : ""}. Memoria: ${(result.memoryMb / 1024).toFixed(1)} GB.`, "success");
    pendingServer = { id: server.id, name: result.name, address: result.address };
    ready = true;
  } catch (error) {
    // Cancelar hace fallar la sincronización a propósito: no es un error.
    if (!launchStillWanted(session)) return;
    showNotice(`No se pudo actualizar ${server.name}: ${String(error)}`, "error");
    failLaunch(session, "No se pudo actualizar", String(error));
  } finally {
    networkSyncInProgress = false;
  }
  if (ready) {
    updateNetworkStage();
    await requestMinecraftLaunch(session);
  }
}

async function repairNetworkInstance(button: HTMLButtonElement) {
  const serverId = selectedInstanceId.slice("server-".length);
  if (networkSyncInProgress || launchRequestInProgress || installInProgress) {
    showToast("Aureus ya está procesando esta acción.", "error");
    return;
  }
  networkSyncInProgress = true;
  button.disabled = true;
  showNotice("Reparando los archivos del servidor…");
  try {
    if (networkPrefetch) await networkPrefetch;
    const result = await invoke<NetworkSyncResult>("sync_network_server", { id: serverId });
    showNotice(`${result.name} reparado: ${result.downloaded} archivos descargados.`, "success");
    el("#verify-integrity").click();
  } catch (error) {
    showNotice(`No se pudo reparar: ${String(error)}`, "error");
    button.disabled = false;
  } finally {
    networkSyncInProgress = false;
    el("#launch-progress").hidden = true;
  }
}

async function playFromHome() {
  const server = networkModeActive() ? preferredNetworkServer() : null;
  if (server) await playNetworkServer(server);
  else await requestMinecraftLaunch();
}

async function requestMinecraftLaunch(existingSession?: number) {
  if (launchRequestInProgress || installInProgress || (existingSession === undefined && launchLocked)) {
    showToast("Aureus ya está procesando esta acción.", "error");
    return;
  }
  const session = existingSession ?? lockLaunch();
  launchRequestInProgress = true;
  all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = true);
  let dialogOpened = false;
  try {
    try {
      minecraftSession = await invoke<MinecraftSession | null>("ensure_active_session");
      if (minecraftSession) applyMinecraftSession(minecraftSession);
    } catch (error) {
      minecraftSession = null;
      showNotice(String(error), "error");
    }
    if (!launchStillWanted(session)) return;
    if (!minecraftSession) {
      showToast("Inicia sesión con Microsoft para poder jugar.", "error");
      switchView("account");
      return;
    }
    const runtime = await invoke<RuntimeStatus>("runtime_status");
    if (runtime.running) {
      showToast("Minecraft ya está ejecutándose.", "error");
      return;
    }
    const selected = await invoke<SelectedVersionStatus>("selected_version_status");
    if (!selected.prepared) {
      showToast(`Preparando Minecraft ${selected.version} por primera vez…`, "success");
      showLaunchProgress();
      if (!await installMod()) return;
      const prepared = await invoke<SelectedVersionStatus>("selected_version_status");
      if (!prepared.prepared) return;
    }
    if (!launchStillWanted(session)) return;
    const dialog = el<HTMLDialogElement>("#launch-confirmation");
    el("#confirm-version").textContent = selectedMinecraftVersion;
    el("#confirm-instance").textContent = activeInstance?.name ?? selectedInstanceId;
    el("#confirm-memory").textContent = `${Math.round((activeInstance?.memoryMb ?? Number(localStorage.getItem("aureus.memory") ?? "5") * 1024) / 1024)} GB`;
    el("#confirm-profile").textContent = activeInstance?.profile ?? localStorage.getItem("aureus.profile") ?? "Personalizado";
    el("#confirm-content").textContent = selectedContentCopy || "Se prepara al iniciar";
    el("#confirm-server-row").hidden = !pendingServer;
    el("#confirm-server").textContent = pendingServer ? `${pendingServer.name} · ${pendingServer.address}` : "—";
    // Cualquier cierre (Cancelar, Escape, Configurar o Iniciar) consume el
    // servidor pendiente; playMinecraft lo lee antes de cerrar el diálogo.
    // Si no fue «Iniciar», el inicio termina aquí y PLAY vuelve a su sitio.
    dialog.addEventListener("close", () => {
      pendingServer = null;
      if (!gameLaunchInProgress && launchStillWanted(session)) {
        launchSession += 1;
        resetLaunchProgress();
      }
    }, { once: true });
    dialog.showModal();
    dialogOpened = true;
  } catch (error) {
    if (launchStillWanted(session)) {
      showNotice(`No se pudo preparar el inicio: ${String(error)}`, "error");
      showToast("No se pudo iniciar Minecraft.", "error");
    }
  } finally {
    if (!dialogOpened) {
      pendingServer = null;
      if (launchStillWanted(session)) resetLaunchProgress();
    }
    launchRequestInProgress = false;
    all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = false);
    void refreshRuntime();
  }
}

async function playMinecraft() {
  if (gameLaunchInProgress) return;
  gameLaunchInProgress = true;
  const session = launchSession;
  const confirmButton = el<HTMLButtonElement>("#confirm-launch");
  confirmButton.disabled = true;
  const server = pendingServer?.address ?? null;
  pendingServer = null;
  el<HTMLDialogElement>("#launch-confirmation").close();
  showNotice("Iniciando Minecraft directamente con Fabric…");
  showLaunchProgress();
  all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = true);
  try {
    const result = await invoke<string>("launch_selected_minecraft", { server, keepOpen: localStorage.getItem("aureus.keepOpen") !== "false" });
    if (!launchStillWanted(session)) {
      // Se canceló justo cuando el proceso ya arrancaba: se cierra para
      // respetar la cancelación.
      await invoke("kill_minecraft").catch(() => undefined);
      return;
    }
    gameRunning = true;
    syncBackgroundPlayback();
    showNotice(result, "success");
  } catch (error) {
    if (!launchStillWanted(session)) return;
    showNotice(String(error), "error");
    failLaunch(session, "No se pudo iniciar", String(error));
    if (String(error).includes("Inicia sesión")) switchView("account");
  } finally {
    gameLaunchInProgress = false;
    confirmButton.disabled = false;
  }
}

async function cancelLaunch() {
  // Se invalida primero: cualquier paso que termine después ya no sigue.
  launchSession += 1;
  const session = launchSession;
  el<HTMLButtonElement>("#cancel-launch").hidden = true;
  const dialog = el<HTMLDialogElement>("#launch-confirmation");
  if (dialog.open) dialog.close();
  try {
    await invoke("cancel_launch");
  } catch (error) {
    showNotice(`No se pudo cancelar: ${String(error)}`, "error");
  }
  el("#launch-progress").hidden = false;
  el("#launch-stage").textContent = "Cancelado";
  el("#launch-detail").textContent = "El inicio fue cancelado";
  showNotice("Inicio cancelado. Puedes cambiar los ajustes y volver a jugar.");
  window.setTimeout(() => { if (launchStillWanted(session)) resetLaunchProgress(); }, 650);
}

async function killMinecraft() {
  const button = el<HTMLButtonElement>("#kill-game");
  button.disabled = true;
  try {
    showNotice(await invoke<string>("kill_minecraft"));
  } catch (error) {
    showNotice(String(error), "error");
    button.disabled = false;
  }
}

async function refreshRuntime() {
  try {
    const runtime = await invoke<RuntimeStatus>("runtime_status");
    el<HTMLButtonElement>("#kill-game").hidden = !runtime.running;
    all<HTMLButtonElement>(".play-action").forEach(button => button.hidden = runtime.running);
  } catch (error) {
    console.warn("No se pudo consultar la instancia", error);
  }
}

// Solo lee la selección guardada en este equipo: no depende de internet, así
// que el resto de controles se activan de inmediato.
async function loadSelectedVersion() {
  const selector = el<HTMLSelectElement>("#minecraft-version");
  try {
    const selected = await invoke<string>("selected_version");
    if (![...selector.options].some(option => option.value === selected)) {
      selector.append(Object.assign(document.createElement("option"), { value: selected, textContent: selected }));
    }
    selector.value = selected;
    selectedMinecraftVersion = selected;
    selectedInstanceId = selected;
    all(".selected-version-label").forEach(label => label.textContent = selected);
    const initialStatus = await invoke<SelectedVersionStatus>("selected_version_status");
    all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = false);
    showVersionStatus(initialStatus);
  } catch (error) {
    showNotice(`No se pudo leer la versión seleccionada: ${String(error)}`, "error");
  }
  bindVersionSelector(selector);
}

// Descarga el catálogo oficial de Mojang en segundo plano para llenar el selector.
async function loadVersionCatalog() {
  try {
    versionCatalog = await invoke<MinecraftVersionEntry[]>("version_catalog");
    renderVersionOptions();
  } catch (error) {
    // En modo red el selector de versiones está oculto: no se avisa al jugador.
    if (document.body.classList.contains("network-mode")) console.warn("No se pudo cargar el catálogo oficial", error);
    else showNotice(`No se pudo cargar el catálogo oficial de versiones: ${String(error)}`, "error");
  }
}

// Por defecto solo se listan las versiones estables (las más nuevas primero).
// Snapshots, betas y alphas aparecen con "Mostrar snapshots y versiones antiguas".
function renderVersionOptions() {
  const selector = el<HTMLSelectElement>("#minecraft-version");
  // El jugador pudo cambiar de versión mientras se descargaba el catálogo.
  if (selector.disabled || !versionCatalog.length) return;
  const showAll = el<HTMLInputElement>("#show-snapshots").checked;
  const option = (version: MinecraftVersionEntry) => Object.assign(document.createElement("option"), {
    value: version.id,
    textContent: `${version.id}${version.id === "1.21.11" ? " · Predeterminada" : ""}${version.installed ? " · Descargada" : ""}`,
  });
  const releases = versionCatalog.filter(version => version.versionType === "release");
  let children: HTMLElement[];
  if (!showAll) {
    children = releases.map(option);
  } else {
    const groupNames: Record<string, string> = { release: "Versiones estables", snapshot: "Snapshots", old_beta: "Beta históricas", old_alpha: "Alpha históricas" };
    const order = ["release", "snapshot", "old_beta", "old_alpha"];
    const types = [...new Set(versionCatalog.map(version => version.versionType))]
      .sort((a, b) => (order.indexOf(a) + 1 || order.length + 1) - (order.indexOf(b) + 1 || order.length + 1));
    children = types.map(type => {
      const group = document.createElement("optgroup");
      group.label = groupNames[type] ?? type;
      group.append(...versionCatalog.filter(version => version.versionType === type).map(option));
      return group;
    });
  }
  const current = selectedMinecraftVersion;
  selector.replaceChildren(...children);
  // La versión elegida sigue visible aunque sea un snapshot y estén ocultos.
  if (![...selector.options].some(item => item.value === current)) {
    const entry = versionCatalog.find(version => version.id === current);
    selector.prepend(entry ? option(entry) : Object.assign(document.createElement("option"), { value: current, textContent: current }));
  }
  selector.value = current;
}

function bindVersionSelector(selector: HTMLSelectElement) {
  selector.addEventListener("change", async () => {
    const previous = selectedMinecraftVersion;
    selector.disabled = true;
    try {
      const version = await invoke<string>("select_version", { version: selector.value });
      rememberPersonalMode();
      selectedMinecraftVersion = version;
      selectedInstanceId = version;
      await refreshManagedInstances(version);
      all(".selected-version-label").forEach(label => label.textContent = version);
      const status = await invoke<SelectedVersionStatus>("selected_version_status");
      showVersionStatus(status);
      all<HTMLButtonElement>(".play-action").forEach(button => button.disabled = false);
      showNotice(`Versión ${version} seleccionada. Prepara la instancia antes de jugar.`);
    } catch (error) {
      selector.value = previous;
      showNotice(`No se pudo cambiar de versión: ${String(error)}`, "error");
    } finally {
      selector.disabled = false;
    }
  });
}

async function showInstanceContent() {
  const manager = el("#content-manager");
  const list = el("#content-list");
  manager.hidden = false;
  list.replaceChildren(Object.assign(document.createElement("p"), { textContent: "Revisando contenido…", className: "muted-copy" }));
  try {
    const entries = await invoke<ContentEntry[]>("list_instance_content", { instanceId: selectedInstanceId });
    if (!entries.length) {
      list.replaceChildren(Object.assign(document.createElement("p"), { textContent: "Esta instancia todavía no contiene mods, paquetes, shaders ni datapacks.", className: "muted-copy" }));
      return;
    }
    list.replaceChildren(...entries.map(entry => {
      const row = document.createElement("div"); row.className = "content-entry";
      const name = document.createElement("strong"); name.textContent = entry.name;
      const kindLabel: Record<string, string> = { mod: "Mod", resourcepack: "Resource pack", shader: "Shader", datapack: "Datapack" };
      // En los servidores de la red solo los packs y shaders son del jugador.
      const serverManaged = selectedInstanceId.startsWith("server-") && entry.kind !== "resourcepack" && entry.kind !== "shader";
      const meta = document.createElement("small"); meta.textContent = `${kindLabel[entry.kind] ?? entry.kind} · ${entry.enabled ? "activo" : "inactivo"} · ${(entry.size / 1048576).toFixed(1)} MB${serverManaged ? " · lo administra el servidor" : ""}`;
      if (serverManaged) { row.append(name, meta); return row; }
      const toggle = document.createElement("button"); toggle.className = entry.enabled ? "secondary" : "primary"; toggle.textContent = entry.enabled ? "Desactivar" : entry.kind === "shader" ? "Usar este shader" : "Activar";
      toggle.addEventListener("click", async () => {
        const runtime = await invoke<RuntimeStatus>("runtime_status").catch(() => null);
        if (runtime?.running) return showToast("Cierra Minecraft antes de cambiar mods, packs o shaders.", "error");
        toggle.disabled = true;
        try {
          await invoke("toggle_instance_content", { instanceId: selectedInstanceId, kind: entry.kind, name: entry.name, enabled: !entry.enabled });
          await showInstanceContent();
        } catch (error) { showNotice(`No se pudo cambiar ${entry.name}: ${String(error)}`, "error"); toggle.disabled = false; }
      });
      row.append(name, meta, toggle); return row;
    }));
  } catch (error) { showNotice(`No se pudo leer el contenido: ${String(error)}`, "error"); }
}

const logKindLabel: Record<string, string> = { launcher: "Launcher", game: "Juego", crash: "Cierre", "jvm-crash": "Cierre de Java" };
let currentLogText = "";

function setMemorySlider(memoryMb: number) {
  const gigabytes = Math.max(2, Math.min(16, Math.round(memoryMb / 1024)));
  el<HTMLInputElement>("#memory").value = String(gigabytes);
  el<HTMLOutputElement>("#memory-value").value = `${gigabytes} GB`;
  localStorage.setItem("aureus.memory", String(gigabytes));
}

function javaFeedback(message: string, tone: "neutral" | "error" = "neutral") {
  const feedback = el("#java-feedback");
  feedback.textContent = message;
  feedback.dataset.tone = tone;
}

function showJavaSettings() {
  el<HTMLTextAreaElement>("#jvm-args").value = activeInstance?.jvmArgs.join("\n") ?? "";
  el<HTMLTextAreaElement>("#jvm-args").disabled = !activeInstance;
  if (!activeInstance) javaFeedback("Prepara la instancia en Biblioteca para ajustar su Java.");
}

async function loadJavaPresets() {
  const container = el("#java-presets");
  try {
    const presets = await invoke<JavaPreset[]>("java_presets");
    container.replaceChildren(...presets.map(preset => {
      // Los presets solo cambian los argumentos: la RAM tiene un único control,
      // el deslizador de Memoria asignada.
      const button = Object.assign(document.createElement("button"), { className: "secondary", textContent: preset.label, title: preset.description });
      button.addEventListener("click", async () => {
        if (!activeInstance) return javaFeedback("Prepara la instancia en Biblioteca para ajustar su Java.", "error");
        button.disabled = true;
        try {
          activeInstance = await invoke<ManagedInstance>("save_java_settings", { instanceId: activeInstance.id, memoryMb: activeInstance.memoryMb, jvmArgs: preset.jvmArgs });
          showJavaSettings();
          el("#java-preset-info").textContent = `${preset.label}: ${preset.description} La memoria no cambia.`;
          javaFeedback(`Preset ${preset.label} guardado: ${preset.jvmArgs.length} argumentos.`);
        } catch (error) { javaFeedback(String(error), "error"); }
        finally { button.disabled = false; }
      });
      return button;
    }));
  } catch (error) { console.warn("No se pudieron calcular los presets de Java", error); }
}

async function saveJavaSettings() {
  if (!activeInstance) return javaFeedback("Prepara la instancia en Biblioteca para ajustar su Java.", "error");
  const jvmArgs = el<HTMLTextAreaElement>("#jvm-args").value.split("\n").map(line => line.trim()).filter(Boolean);
  const memoryMb = Number(el<HTMLInputElement>("#memory").value) * 1024;
  try {
    activeInstance = await invoke<ManagedInstance>("save_java_settings", { instanceId: activeInstance.id, memoryMb, jvmArgs });
    showJavaSettings();
    javaFeedback(`Argumentos guardados: ${activeInstance.jvmArgs.length}.`);
  } catch (error) { javaFeedback(String(error), "error"); }
}

async function pingServerRow(server: SavedServer, row: HTMLElement) {
  const state = row.querySelector<HTMLElement>(".server-state")!;
  const motd = row.querySelector<HTMLElement>(".server-motd")!;
  const icon = row.querySelector<HTMLElement>(".server-icon")!;
  state.textContent = "Comprobando…";
  delete row.dataset.online;
  try {
    const status = await invoke<ServerStatus>("ping_server", { address: server.address });
    row.dataset.online = String(status.online);
    if (!status.online) {
      state.textContent = status.error ?? "Sin respuesta";
      motd.textContent = "";
      return;
    }
    state.textContent = `${status.latencyMs ?? "?"} ms · ${status.playersOnline}/${status.playersMax} jugadores · ${status.version}`;
    motd.textContent = status.motd;
    if (status.favicon?.startsWith("data:image/png;base64,")) {
      const image = Object.assign(document.createElement("img"), { src: status.favicon, alt: "" });
      image.className = "server-icon";
      icon.replaceWith(image);
    }
  } catch (error) {
    row.dataset.online = "false";
    state.textContent = String(error);
  }
}

async function refreshServers(ping = true) {
  const list = el("#server-list");
  try {
    const servers = await invoke<SavedServer[]>("list_servers");
    savedServerCount = servers.length;
    updatePingAllButton();
    if (!servers.length) {
      list.replaceChildren(Object.assign(document.createElement("p"), { className: "muted-copy", textContent: "Todavía no añadiste servidores. Pulsa Añadir servidor para guardar uno." }));
      return;
    }
    list.replaceChildren(...servers.map(server => {
      const row = document.createElement("div"); row.className = "server-entry";
      const icon = Object.assign(document.createElement("div"), { className: "server-icon", textContent: server.name.slice(0, 1).toUpperCase() });
      const copy = document.createElement("div");
      const name = Object.assign(document.createElement("strong"), { textContent: server.name });
      const address = Object.assign(document.createElement("small"), { textContent: server.address });
      const motd = Object.assign(document.createElement("small"), { className: "server-motd" });
      const state = Object.assign(document.createElement("small"), { className: "server-state", textContent: "Sin comprobar" });
      copy.append(name, address, motd, state);
      const actions = document.createElement("div"); actions.className = "actions";
      const refreshButton = Object.assign(document.createElement("button"), { className: "secondary", textContent: "Ping" });
      refreshButton.addEventListener("click", () => void pingServerRow(server, row));
      const join = Object.assign(document.createElement("button"), { className: "primary", textContent: "Jugar" });
      join.addEventListener("click", () => { pendingServer = server; void requestMinecraftLaunch(); });
      const remove = Object.assign(document.createElement("button"), { className: "secondary danger-action", textContent: "Quitar" });
      remove.addEventListener("click", async () => {
        if (!window.confirm(`¿Quitar ${server.name} de la lista?`)) return;
        try { await invoke("remove_server", { id: server.id }); await refreshServers(false); }
        catch (error) { showNotice(String(error), "error"); }
      });
      actions.append(refreshButton, join, remove);
      row.append(icon, copy, actions);
      if (ping) void pingServerRow(server, row);
      return row;
    }));
  } catch (error) {
    list.textContent = `No se pudo leer la lista: ${String(error)}`;
  }
}

// "Actualizar todos" solo aparece si hay algo que comprobar: servidores propios
// visibles o servidores de la red oficial.
function updatePingAllButton() {
  // La red tiene su propio «Comprobar estado» en el encabezado de la lista.
  const personal = savedServerCount > 0 && !document.body.classList.contains("network-mode");
  el<HTMLButtonElement>("#ping-all-servers").hidden = !personal;
}

function showServerForm(visible: boolean) {
  el("#server-form-panel").hidden = !visible;
  el<HTMLButtonElement>("#show-server-form").hidden = visible;
  el("#server-feedback").textContent = "";
  if (visible) el<HTMLInputElement>("#server-name").focus();
}

async function gameIsRunning() {
  const runtime = await invoke<RuntimeStatus>("runtime_status").catch(() => null);
  if (runtime?.running) showToast("Cierra Minecraft antes de cambiar el modo de juego.", "error");
  return Boolean(runtime?.running);
}

async function refreshGameModes() {
  const list = el("#game-mode-list");
  try {
    const modes = await invoke<GameMode[]>("list_game_modes", { instanceId: selectedInstanceId });
    list.replaceChildren(...modes.map(mode => {
      const row = document.createElement("div"); row.className = "content-entry";
      const copy = document.createElement("div");
      const title = Object.assign(document.createElement("strong"), { textContent: mode.active ? `${mode.label} · activo` : mode.label });
      const detail = Object.assign(document.createElement("small"), { textContent: mode.customized ? `Personalizado · ${mode.keybindCount} keybinds` : mode.description });
      copy.append(title, detail);
      const actions = document.createElement("div"); actions.className = "account-actions";
      const use = Object.assign(document.createElement("button"), { className: mode.active ? "secondary" : "primary", textContent: "Usar" });
      use.addEventListener("click", async () => {
        if (await gameIsRunning()) return;
        try { showNotice(await invoke<string>("apply_game_mode", { instanceId: selectedInstanceId, mode: mode.id }), "success"); await refreshGameModes(); }
        catch (error) { showNotice(String(error), "error"); }
      });
      const save = Object.assign(document.createElement("button"), { className: "secondary", textContent: "Guardar actual" });
      save.addEventListener("click", async () => {
        if (await gameIsRunning()) return;
        if (mode.customized && !window.confirm(`¿Reemplazar lo guardado en ${mode.label} con el HUD y keybinds actuales?`)) return;
        try { showNotice(await invoke<string>("save_game_mode", { instanceId: selectedInstanceId, mode: mode.id }), "success"); await refreshGameModes(); }
        catch (error) { showNotice(String(error), "error"); }
      });
      actions.append(use, save);
      row.append(copy, actions); return row;
    }));
  } catch (error) {
    list.textContent = `No se pudieron leer los modos: ${String(error)}`;
  }
}

async function setupDiscordSettings() {
  const enabled = el<HTMLInputElement>("#discord-enabled");
  const server = el<HTMLInputElement>("#discord-server");
  // Sin ID de aplicación de Discord en la compilación, las opciones no se
  // pueden usar: se esconden. "Mostrar el servidor" depende de Rich Presence.
  const apply = (status: DiscordStatus) => {
    enabled.checked = status.enabled;
    server.checked = status.showServer;
    el("#discord-enabled-row").hidden = !status.available;
    el("#discord-server-row").hidden = !status.available || !status.enabled;
  };
  try { apply(await invoke<DiscordStatus>("discord_status")); } catch (error) { console.warn("Discord no disponible", error); }
  const save = async () => {
    try { apply(await invoke<DiscordStatus>("save_discord_settings", { enabled: enabled.checked, showServer: server.checked })); }
    catch (error) { showNotice(`No se pudo guardar la opción de Discord: ${String(error)}`, "error"); }
  };
  enabled.addEventListener("change", save);
  server.addEventListener("change", save);
}

async function refreshBenchmarks() {
  try {
    const entries = await invoke<BenchmarkEntry[]>("list_benchmarks", { instanceId: selectedInstanceId });
    const options = () => entries.map(entry => Object.assign(document.createElement("option"), {
      value: entry.id,
      textContent: `${entry.label} · ${entry.averageFps} FPS · 1% low ${entry.onePercentLow} · ${new Date(entry.measuredAt).toLocaleString()}`,
    }));
    el<HTMLSelectElement>("#benchmark-before").replaceChildren(...options());
    el<HTMLSelectElement>("#benchmark-after").replaceChildren(...options());
    if (entries.length >= 2) {
      el<HTMLSelectElement>("#benchmark-before").value = entries[entries.length - 2].id;
      el<HTMLSelectElement>("#benchmark-after").value = entries[entries.length - 1].id;
    }
    el<HTMLButtonElement>("#compare-benchmark").disabled = entries.length < 2;
  } catch (error) { console.warn("No se pudieron leer las mediciones", error); }
}

function signed(value: number, suffix = "") {
  return `${value >= 0 ? "+" : ""}${value}${suffix}`;
}

async function compareBenchmarks() {
  const output = el("#benchmark-comparison");
  try {
    const result = await invoke<BenchmarkComparison>("compare_benchmarks", {
      instanceId: selectedInstanceId,
      beforeId: el<HTMLSelectElement>("#benchmark-before").value,
      afterId: el<HTMLSelectElement>("#benchmark-after").value,
    });
    const title = Object.assign(document.createElement("strong"), { textContent: result.verdict });
    const numbers = Object.assign(document.createElement("p"), {
      textContent: `${signed(result.fpsDelta)} FPS (${signed(result.fpsPercent, " %")}) · 1% low ${signed(result.lowDelta)} (${signed(result.lowPercent, " %")}) · RAM ${signed(result.memoryDelta, " MB")}`,
    });
    const changes = document.createElement("ul");
    changes.append(...(result.changes.length ? result.changes : ["No cambió la RAM, Java, los mods activos, el modo ni el perfil"]).map(text => Object.assign(document.createElement("li"), { textContent: text })));
    const warnings = document.createElement("ul");
    warnings.append(...result.warnings.map(text => Object.assign(document.createElement("li"), { textContent: text })));
    output.replaceChildren(title, numbers, changes, warnings);
  } catch (error) { output.textContent = String(error); }
}

async function refreshLogList(preferred?: string) {
  const selector = el<HTMLSelectElement>("#log-file");
  try {
    const files = await invoke<LogFile[]>("list_game_logs", { instanceId: selectedInstanceId });
    if (!files.length) {
      selector.replaceChildren(Object.assign(document.createElement("option"), { value: "", textContent: "Sin registros todavía" }));
      el("#log-output").textContent = "";
      el("#log-meta").textContent = "Esta instancia aún no tiene registros. Aparecerán después de abrir Minecraft.";
      el<HTMLButtonElement>("#copy-log").disabled = true;
      currentLogText = "";
      return;
    }
    selector.replaceChildren(...files.map(file => Object.assign(document.createElement("option"), {
      value: file.id,
      textContent: `${logKindLabel[file.kind] ?? file.kind} · ${file.label} · ${new Date(file.modified * 1000).toLocaleString()}`,
    })));
    selector.value = files.some(file => file.id === preferred) ? preferred! : files[0].id;
    await showLog(selector.value);
  } catch (error) {
    el("#log-meta").textContent = `No se pudieron listar los registros: ${String(error)}`;
  }
}

async function showLog(logId: string) {
  if (!logId) return;
  try {
    const content = await invoke<LogContent>("read_game_log", { instanceId: selectedInstanceId, logId });
    currentLogText = content.text;
    const output = el("#log-output");
    output.textContent = content.text;
    output.scrollTop = output.scrollHeight;
    el("#log-meta").textContent = `${content.label} · ${(content.size / 1024).toFixed(0)} KB${content.truncated ? " · se muestran los últimos 512 KB" : ""} · tokens y carpeta personal ocultos`;
    el<HTMLButtonElement>("#copy-log").disabled = !content.text;
  } catch (error) {
    el("#log-meta").textContent = `No se pudo leer el registro: ${String(error)}`;
  }
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const area = Object.assign(document.createElement("textarea"), { value: text });
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.append(area);
    area.select();
    const copied = document.execCommand("copy");
    area.remove();
    return copied;
  }
}

async function showBackups() {
  const panel = el("#recovery-result");
  panel.hidden = false;
  panel.replaceChildren();
  const heading = document.createElement("div");
  heading.className = "panel-title";
  heading.innerHTML = "<div><span class=\"panel-kicker\">RECUPERACIÓN</span><h3>Respaldos de la instancia</h3></div>";
  panel.append(heading);
  try {
    const backups = await invoke<BackupEntry[]>("list_instance_backups", { instanceId: selectedInstanceId });
    if (!backups.length) {
      const empty = document.createElement("p"); empty.className = "muted-copy"; empty.textContent = "Todavía no existen respaldos para esta instancia."; panel.append(empty); return;
    }
    const list = document.createElement("div"); list.className = "content-list";
    backups.forEach((backup, index) => {
      const row = document.createElement("div"); row.className = "content-entry";
      const copy = document.createElement("div");
      const title = document.createElement("strong"); title.textContent = index === 0 ? "Respaldo más reciente" : `Respaldo ${index + 1}`;
      const detail = document.createElement("small"); detail.textContent = `${new Date(backup.createdAt * 1000).toLocaleString()} · ${(backup.size / 1048576).toFixed(1)} MB`;
      copy.append(title, detail);
      const restore = document.createElement("button"); restore.className = "secondary"; restore.textContent = "Restaurar";
      restore.addEventListener("click", async () => {
        if (!window.confirm("Aureus respaldará el estado actual y restaurará esta copia. ¿Continuar?")) return;
        restore.disabled = true;
        try { showNotice(await invoke<string>("restore_instance_backup", { instanceId: selectedInstanceId, backupPath: backup.path }), "success"); }
        catch (error) { showNotice(`No se pudo restaurar: ${String(error)}`, "error"); }
        finally { restore.disabled = false; }
      });
      row.append(copy, restore); list.append(row);
    });
    panel.append(list);
  } catch (error) { panel.textContent = `No se pudieron leer los respaldos: ${String(error)}`; }
}

async function searchMods() {
  const query = el<HTMLInputElement>("#mod-search").value.trim(); if (!query) return;
  const results = el("#mod-search-results"); results.hidden = false; results.textContent = "Buscando…";
  try {
    const hits = await invoke<ModrinthHit[]>("search_modrinth", { query, version: selectedMinecraftVersion });
    if (!hits.length) {
      results.textContent = "No se encontraron mods Fabric compatibles con esta versión.";
      return;
    }
    results.replaceChildren(...hits.map(hit => {
      const row = document.createElement("div"); row.className = "content-entry";
      const title = document.createElement("strong"); title.textContent = hit.title;
      const detail = document.createElement("small"); detail.textContent = `${hit.downloads.toLocaleString()} descargas`;
      const install = document.createElement("button"); install.className = "secondary"; install.textContent = "Instalar";
      install.addEventListener("click", async () => { install.disabled = true; try { showNotice(await invoke<string>("install_modrinth", { instanceId: selectedInstanceId, version: selectedMinecraftVersion, projectId: hit.project_id }), "success"); await showInstanceContent(); } catch (error) { showNotice(String(error), "error"); } finally { install.disabled = false; } });
      row.append(title, detail, install); return row;
    }));
  } catch (error) { results.textContent = `No se pudo buscar: ${String(error)}`; }
}

const recommendedProfileOption: Record<string, string> = { BATERIA: "battery", RAM_MINIMA: "memory_saver", EQUILIBRADO: "balanced", COMPETITIVO: "competitive" };

// Detecta el equipo una vez, al abrir Rendimiento. "Aplicar" queda desactivado
// hasta que se sabe qué perfil recomendar.
function detectHardware() {
  if (hardwareDetection) return hardwareDetection;
  const button = el<HTMLButtonElement>("#recommend-profile");
  button.disabled = true;
  el("#hardware-summary").textContent = "Detectando memoria y procesador…";
  hardwareDetection = invoke<HardwareProfile>("recommend_hardware_profile").then(recommendation => {
    hardwareRecommendation = recommendation;
    const value = recommendedProfileOption[recommendation.profile];
    const name = el<HTMLSelectElement>("#profile").querySelector<HTMLOptionElement>(`option[value="${value}"]`)?.textContent ?? recommendation.profile;
    el("#hardware-summary").textContent = `${name} con ${Math.round(recommendation.recommendedMemoryMb / 1024)} GB · tu equipo: ${Math.round(recommendation.memoryMb / 1024)} GB RAM, ${recommendation.cpuThreads} hilos${recommendation.onBattery ? ", con batería" : ""}`;
  }).catch(error => {
    el("#hardware-summary").textContent = `No se pudo detectar tu equipo: ${String(error)}`;
    hardwareDetection = null;
  }).finally(() => {
    button.disabled = !hardwareRecommendation;
  });
  return hardwareDetection;
}

async function recommendProfile() {
  const recommendation = hardwareRecommendation;
  if (!recommendation) return;
  try {
    // Se aplica como si el jugador eligiera ese perfil, así el selector, la
    // descripción y la configuración del mod coinciden con lo aplicado.
    const value = recommendedProfileOption[recommendation.profile] ?? "balanced";
    el<HTMLSelectElement>("#profile").value = value;
    updateProfile(value, true);
    setMemorySlider(recommendation.recommendedMemoryMb);
    if (activeInstance) {
      activeInstance.memoryMb = Number(el<HTMLInputElement>("#memory").value) * 1024;
      await invoke("upsert_managed_instance", { instance: activeInstance });
    }
    showNotice("Perfil recomendado aplicado.", "success");
  } catch (error) { showNotice(`No se pudo aplicar la recomendación: ${String(error)}`, "error"); }
}

async function refreshManagedInstances(preferred?: string) {
  const selector = el<HTMLSelectElement>("#managed-instance");
  const instances = await invoke<ManagedInstance[]>("managed_instances");
  selector.replaceChildren(...instances.map(instance => Object.assign(document.createElement("option"), { value:instance.id, textContent:`${instance.name} · ${instance.minecraftVersion}` })));
  if (!instances.length) selector.append(Object.assign(document.createElement("option"), { value: "", textContent: "Aún no hay instancias" }));
  selector.disabled = !instances.length;
  const desired = preferred ?? selectedInstanceId;
  if (instances.some(instance => instance.id === desired)) selector.value = desired;
  else if (instances.some(instance => instance.id === selectedMinecraftVersion)) selector.value = selectedMinecraftVersion;
  selectedInstanceId = selector.value || selectedMinecraftVersion;
  activeInstance = instances.find(instance => instance.id === selectedInstanceId) ?? null;
  el("#instance-mode").textContent = activeInstance
    ? "Cada instancia guarda sus propios mods y ajustes."
    : `Se crea al preparar Minecraft ${selectedMinecraftVersion}.`;
  showJavaSettings();
  void refreshGameModes();
  void refreshBenchmarks();
  void refreshLogList();
  if (activeInstance) {
    el("#instance-name").textContent = activeInstance.name;
    el<HTMLInputElement>("#memory").value = String(activeInstance.memoryMb / 1024);
    el<HTMLOutputElement>("#memory-value").value = `${activeInstance.memoryMb / 1024} GB`;
  } else {
    el("#instance-name").textContent = `Minecraft ${selectedMinecraftVersion}`;
  }
}

// Cambia el texto de un botón sin borrar su icono.
function setButtonLabel(button: HTMLElement, text: string) {
  (button.querySelector<HTMLElement>(".btn-label") ?? button).textContent = text;
}

// Logos de marca (Simple Icons, CC0) para Discord y GitHub.
function renderBrandIcons() {
  const brands: Record<string, { path: string }> = { discord: siDiscord, github: siGithub };
  all("[data-brand]").forEach(slot => {
    const brand = brands[slot.dataset.brand ?? ""];
    if (!brand) return;
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    svg.classList.add("icon", "brand");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", brand.path);
    svg.append(path);
    slot.replaceWith(svg);
  });
}

// Menús emergentes del engranaje y del avatar de la barra lateral.
function setupRailMenus() {
  const menus = [
    { trigger: el<HTMLButtonElement>("#settings-menu-button"), menu: el("#settings-menu") },
    { trigger: el<HTMLButtonElement>("#account-menu"), menu: el("#profile-menu") }
  ];
  const close = (focusTrigger = false) => menus.forEach(({ trigger, menu }) => {
    if (menu.hidden) return;
    menu.hidden = true;
    trigger.setAttribute("aria-expanded", "false");
    if (focusTrigger) trigger.focus();
  });
  const open = (trigger: HTMLButtonElement, menu: HTMLElement) => {
    close();
    el("#settings-menu-owner").hidden = el("#owner-nav").hidden;
    menu.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    const rect = trigger.getBoundingClientRect();
    menu.style.left = `${rect.right + 12}px`;
    menu.style.top = `${Math.max(8, Math.min(rect.bottom - menu.offsetHeight, window.innerHeight - menu.offsetHeight - 8))}px`;
    menu.querySelector<HTMLButtonElement>(".rail-menu-item:not([hidden])")?.focus();
  };
  menus.forEach(({ trigger, menu }) => {
    trigger.addEventListener("click", event => {
      event.stopPropagation();
      if (menu.hidden) open(trigger, menu); else close();
    });
    menu.addEventListener("click", event => {
      const item = (event.target as HTMLElement).closest<HTMLElement>(".rail-menu-item, .quick-accounts button");
      if (!item) return;
      if (item.dataset.go) switchView(item.dataset.go as ViewName);
      close();
    });
    menu.addEventListener("keydown", event => {
      const items = [...menu.querySelectorAll<HTMLButtonElement>(".rail-menu-item:not([hidden]), .quick-accounts button")];
      const index = items.indexOf(document.activeElement as HTMLButtonElement);
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        items[(index + (event.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
      }
    });
  });
  el("#menu-logout").addEventListener("click", () => void logoutAccount());
  document.addEventListener("click", event => {
    if (!menus.some(({ menu }) => menu.contains(event.target as Node))) close();
  });
  document.addEventListener("keydown", event => { if (event.key === "Escape") close(true); });
  window.addEventListener("resize", () => close());
}

// Cabeza y cuerpo 3D de la skin que cada cuenta tiene puesta en Minecraft. Se
// guardan en localStorage para mostrarlos al instante (también sin internet) y
// la skin se vuelve a pedir una vez por arranque por si cambió.
type SkinView = "head" | "body";
const skinRenderers: Record<SkinView, (png: Blob) => Promise<string>> = { head: renderSkinHead, body: png => renderSkinBody(png) };
const skinViewKey = (view: SkinView, uuid: string) => `aureus.${view}.${uuid.replace(/-/g, "")}`;
const skinTextureRequests = new Map<string, Promise<Blob | null>>();
const skinViewRequests = new Map<string, Promise<string | null>>();
const cachedSkinView = (view: SkinView, uuid: string) => localStorage.getItem(skinViewKey(view, uuid));

function storeSkinView(view: SkinView, uuid: string, image: string | null) {
  try {
    if (image) localStorage.setItem(skinViewKey(view, uuid), image);
    else localStorage.removeItem(skinViewKey(view, uuid));
  } catch { /* sin espacio: se queda la inicial o el marcador */ }
}

// Skin de la cuenta en Mojang; null si usa la skin por defecto.
function accountSkinTexture(uuid: string): Promise<Blob | null> {
  let request = skinTextureRequests.get(uuid);
  if (!request) {
    request = invoke<number[]>("minecraft_skin_texture", { uuid })
      .then(bytes => new Blob([new Uint8Array(bytes)], { type: "image/png" }))
      .catch(error => { if (String(error).includes("por defecto")) return null; throw error; });
    skinTextureRequests.set(uuid, request);
  }
  return request;
}

function accountSkinView(view: SkinView, uuid: string): Promise<string | null> {
  const key = `${view}:${uuid}`;
  let request = skinViewRequests.get(key);
  if (!request) {
    request = accountSkinTexture(uuid)
      .then(skin => (skin ? skinRenderers[view](skin) : null))
      .then(image => { storeSkinView(view, uuid, image); return image; })
      // Si falló la red o la imagen, se queda lo último que se guardó.
      .catch(() => cachedSkinView(view, uuid));
    skinViewRequests.set(key, request);
  }
  return request;
}

// Tras subir una skin, Mojang tarda en publicarla: se usa lo dibujado con el archivo subido.
function setAccountSkinView(view: SkinView, uuid: string, image: string) {
  storeSkinView(view, uuid, image);
  skinViewRequests.set(`${view}:${uuid}`, Promise.resolve(image));
}

function paintSkinPreview(body: string | null) {
  const canvas = el(".skin-canvas");
  // Si el visor ya dibuja la skin, la imagen fija no hace falta.
  if (skinViewerInstance?.hasSkin) return;
  if (body) {
    canvas.style.backgroundImage = `url("${body}")`;
    canvas.classList.add("has-skin");
  } else {
    canvas.style.removeProperty("background-image");
    canvas.classList.remove("has-skin");
  }
}

function accountAvatarNodes() {
  return [el(".avatar"), el("#menu-account-avatar"), el(".large-avatar")];
}

function showAccountHead(session: MinecraftSession) {
  const letter = session.username.slice(0, 1).toUpperCase();
  const paint = (head: string | null) => accountAvatarNodes().forEach(node => paintAvatar(node, letter, head));
  const current = () => minecraftSession?.uuid === session.uuid;
  paint(cachedSkinView("head", session.uuid));
  void accountSkinView("head", session.uuid).then(head => { if (current()) paint(head); });
  // La vista previa de la cuenta muestra el cuerpo completo de la skin que tiene puesta.
  if (previewOwner !== session.uuid) resetSkinModel();
  previewOwner = session.uuid;
  paintSkinPreview(cachedSkinView("body", session.uuid));
  void accountSkinView("body", session.uuid).then(body => { if (current()) paintSkinPreview(body); });
  void accountSkinTexture(session.uuid).then(png => { if (png && current()) void showSkinModel(png, undefined, current); }).catch(() => undefined);
}

function applyMinecraftSession(session: MinecraftSession) {
  minecraftSession = session;
  // Con la sesión al día no hace falta ningún botón aquí: «Reconectar» solo
  // aparece si la sesión caduca (lo decide refreshAccounts).
  setAccountAction(null);
  el(".account strong").textContent = session.username;
  el(".account small").textContent = "Minecraft Java";
  showAccountHead(session);
  el("#menu-account-name").textContent = session.username;
  el("#menu-account-sub").textContent = "Minecraft Java";
  el("#menu-logout").hidden = false;
  el("#menu-login-label").textContent = "Añadir cuenta";
  el("#account-name").textContent = session.username;
  setAccountStatus("Microsoft conectado · Minecraft Java verificado");
}

// Botón de la tarjeta de cuenta: «Iniciar con Microsoft» sin sesión,
// «Reconectar» si caducó y nada cuando todo está bien.
function setAccountAction(label: string | null) {
  all<HTMLButtonElement>(".login-action").forEach(button => {
    button.hidden = !label;
    if (label) setButtonLabel(button, label);
  });
}

function setAccountStatus(text: string, warning = false) {
  const copy = el("#account-status-copy");
  copy.textContent = text;
  copy.classList.toggle("account-warning", warning);
}

function clearMinecraftSession() {
  minecraftSession = null;
  setAccountAction("Iniciar con Microsoft");
  el(".account strong").textContent = "Sin sesión";
  el(".account small").textContent = "Cuenta Microsoft";
  accountAvatarNodes().forEach(node => paintAvatar(node, "?", null));
  // Sin cuenta, la vista previa vuelve a la skin importada en este equipo, si hay.
  resetSkinModel();
  previewOwner = null;
  paintSkinPreview(null);
  void loadAsset("local-skin").then(skin => displaySkin(skin, localStorage.getItem("aureus.skinName") ?? "Skin importada")).catch(() => undefined);
  el("#menu-account-name").textContent = "Sin sesión";
  el("#menu-account-sub").textContent = "Cuenta Microsoft";
  el("#menu-logout").hidden = true;
  el("#menu-login-label").textContent = "Iniciar sesión";
  el("#account-name").textContent = "Sin sesión iniciada";
  setAccountStatus("Conecta la cuenta que compró Minecraft Java. Aureus nunca recibe ni guarda tu contraseña.");
}

// Deja la cuenta guardada pero sin usar; está en el menú del avatar.
async function logoutAccount() {
  try {
    showNotice(await invoke<string>("logout_minecraft_account"), "success");
    clearMinecraftSession();
    await refreshAccounts();
  } catch (error) {
    showNotice(String(error), "error");
  }
}

async function useAccount(account: StoredAccount) {
  try {
    applyMinecraftSession(await invoke<MinecraftSession>("switch_minecraft_account", { uuid: account.uuid }));
    showToast(`Ahora juegas como ${account.username}.`);
  } catch (error) {
    showNotice(`No se pudo cambiar a ${account.username}: ${String(error)}`, "error");
    switchView("account");
  }
  await refreshAccounts();
}

async function refreshAccounts() {
  const list = el("#account-list");
  const quick = el("#quick-accounts");
  try {
    const accounts = await invoke<StoredAccount[]>("list_minecraft_accounts");
    const others = accounts.filter(account => !account.active);
    const active = accounts.find(account => account.active);
    if (active && !active.ready) {
      setAccountAction("Reconectar");
      setAccountStatus("La sesión caducó: reconéctate para poder jugar.", true);
    } else if (active && minecraftSession) {
      setAccountAction(null);
      setAccountStatus("Microsoft conectado · Minecraft Java verificado");
    }
    quick.hidden = others.length === 0;
    quick.replaceChildren(...others.slice(0, 4).map(account => {
      const button = document.createElement("button");
      button.title = account.ready ? `Cambiar a ${account.username}` : `${account.username}: necesita iniciar sesión otra vez`;
      const initial = document.createElement("span");
      const letter = account.username.slice(0, 1).toUpperCase();
      paintAvatar(initial, letter, cachedSkinView("head", account.uuid));
      void accountSkinView("head", account.uuid).then(head => paintAvatar(initial, letter, head));
      button.append(initial, document.createTextNode(account.username));
      button.addEventListener("click", async () => { button.disabled = true; await useAccount(account); });
      return button;
    }));
    if (!accounts.length) { list.innerHTML = '<p class="muted-copy">No hay cuentas guardadas.</p>'; return; }
    list.replaceChildren(...accounts.map(account => {
      const row = document.createElement("div"); row.className = "content-entry";
      const name = document.createElement("strong"); name.textContent = account.username;
      const state = document.createElement("small");
      state.textContent = account.active ? "EN USO" : account.ready ? "LISTA" : "INICIA SESIÓN";
      if (account.active) state.className = "account-in-use";
      const actions = document.createElement("div"); actions.className = "account-actions";
      // La cuenta en uso solo lleva la etiqueta; «Usar» es para las demás.
      if (!account.active) {
        const use = document.createElement("button"); use.className = "secondary"; use.textContent = "Usar";
        use.addEventListener("click", async () => { use.disabled = true; await useAccount(account); });
        actions.append(use);
      }
      const remove = document.createElement("button"); remove.className = "secondary danger-action"; remove.textContent = "Quitar";
      remove.addEventListener("click", async () => {
        if (!window.confirm(`¿Quitar ${account.username} de este equipo? Se borrarán sus credenciales guardadas.`)) return;
        try {
          showNotice(await invoke<string>("remove_minecraft_account", { uuid: account.uuid }), "success");
          if (account.active) clearMinecraftSession();
        } catch (error) { showNotice(String(error), "error"); }
        await refreshAccounts();
      });
      actions.append(remove);
      row.append(name, state, actions); return row;
    }));
  } catch (error) { console.warn("No se pudieron leer las cuentas", error); }
}

async function login() {
  showNotice("Abriendo el inicio de sesión seguro de Microsoft…");
  all<HTMLButtonElement>(".login-action").forEach(button => button.disabled = true);
  try {
    const start = await invoke<LoginStart>("begin_microsoft_login");
    await openUrl(start.authorizationUrl);
    await invoke("complete_microsoft_login");
    showNotice("Conectando Xbox y Minecraft…");
    const session = await invoke<MinecraftSession>("connect_minecraft");
    showNotice(`Minecraft conectado como ${session.username}.`, "success");
    applyMinecraftSession(session);
    await refreshAccounts();
  } catch (error) {
    showNotice(`No se pudo iniciar sesión: ${String(error)}`, "error");
  } finally {
    all<HTMLButtonElement>(".login-action").forEach(button => button.disabled = false);
  }
}

// Muestra el perfil elegido. Solo con apply (el jugador lo cambió) se escribe
// en la configuración del mod: al abrir el launcher no se toca nada, así lo
// que se ajustó dentro del juego no se pierde.
function updateProfile(profile: string, apply = false) {
  const copy: Record<string, string> = {
    custom: "12 chunks visibles y 8 de simulación, conservando partículas y efectos reducidos.",
    competitive: "Prioriza latencia, 1% low y claridad PvP: partículas mínimas, sombras fuera y distancia estable.",
    memory_saver: "Baja la distancia y los efectos al mínimo seguro y deja la memoria en 3 GB para que el sistema tenga más RAM libre.",
    battery: "Limita FPS en segundo plano, distancia y efectos para reducir consumo, temperatura y ruido del portátil.",
    max: "Reduce efectos y carga visual para priorizar la menor latencia y el máximo número de FPS.",
    balanced: "Mantiene buena visibilidad y estabilidad sin sacrificar demasiado rendimiento.",
    quality: "Más distancia, sombras de entidades, más partículas y texturas suavizadas, para equipos con margen.",
  };
  el("#profile-info").textContent = copy[profile] ?? copy.balanced;
  localStorage.setItem("aureus.profile", profile);
  if (!apply) return;
  // Los valores de cada perfil viven en el launcher (profile_settings) y en el
  // mod (OptimizationProfile); aquí solo se manda cuál se eligió.
  void invoke("sync_client_config", { instanceId: selectedInstanceId, profile }).catch(error =>
    showNotice(`No se pudo aplicar el perfil: ${String(error)}`, "error"));
  if (profile === "memory_saver") setMemorySlider(3072);
  if (!selectedInstanceId.startsWith("server-")) void invoke("apply_profile_content_policy", { instanceId: selectedInstanceId, profile }).catch(error =>
    showNotice(`No se pudo ajustar el contenido del perfil: ${String(error)}`, "error"));
  if (activeInstance) {
    activeInstance.profile = profile.toUpperCase();
    if (profile === "memory_saver") activeInstance.memoryMb = 3072;
    void invoke("upsert_managed_instance", { instance: activeInstance }).catch(error =>
      showNotice(`No se pudo guardar el perfil de la instancia: ${String(error)}`, "error"));
  }
}

window.addEventListener("DOMContentLoaded", async () => {
  // Bind essential navigation before any native or storage operation. Optional
  // services may fail, but they must never leave the launcher unresponsive.
  all(".nav-item, .rail-btn[data-view]").forEach(button => button.addEventListener("click", () => switchView(button.dataset.view as ViewName)));
  createIcons({
    icons: { Activity, AppWindow, ArrowLeft, CloudDownload, Coffee, Copy, Cpu, Crown, Download, FileSearch, FlaskConical, FolderOpen, Gamepad2, Gauge, GitCompare, ImagePlus, Info, Library, ListChecks, Lock, LogIn, LogOut, MemoryStick, Newspaper, Package, PackageSearch, PanelTop, Power, Puzzle, RefreshCw, ScrollText, Server, Settings, Settings2, Share2, ShieldCheck, SlidersHorizontal, Sparkles, Stethoscope, Trash2, Type, UserPlus, UserRound, Wrench, X },
    attrs: { width: "20", height: "20", "stroke-width": "1.75", class: "icon" }
  });
  renderBrandIcons();
  setupRailMenus();
  el("#back-home").addEventListener("click", () => switchView("home"));
  el("#menu-exit").addEventListener("click", () => { void exit(0); });
  all(".install-action").forEach(button => button.addEventListener("click", installMod));
  all(".play-action").forEach(button => button.addEventListener("click", () => void playFromHome()));
  void setupOwner({
    notice: showNotice,
    toast: showToast,
    openView: view => switchView(view),
    publishedBranding: () => ({ logo: network?.logo ?? null, background: network?.background ?? null }),
    publishedServer: id => {
      const server = network?.servers.find(item => item.id === id);
      return { logo: server?.logo ?? null, background: server?.background ?? null };
    },
    previewHome: startHomePreview,
  }).catch(error => console.error("owner", error));
  all<HTMLElement>("[data-open-view]").forEach(button => button.addEventListener("click", () => switchView(button.dataset.openView as ViewName)));
  localStorage.removeItem("aureus.sidebarCollapsed");

  el("#open-content").addEventListener("click", async () => { await showInstanceContent(); el("#content-manager").scrollIntoView({ behavior: "smooth", block: "start" }); });
  el("#close-content").addEventListener("click", () => el("#content-manager").hidden = true);
  el("#search-mods").addEventListener("click", searchMods);
  el("#backup-instance").addEventListener("click", async () => {
    try { await invoke<string>("create_instance_backup", { instanceId: selectedInstanceId }); showNotice("Respaldo creado correctamente.", "success"); await showBackups(); }
    catch (error) { showNotice(`No se pudo respaldar: ${String(error)}`, "error"); }
  });
  el("#restore-instance").addEventListener("click", showBackups);
  el("#export-instance").addEventListener("click", async () => { try { showNotice(`Paquete exportado: ${await invoke<string>("export_instance", { instanceId: selectedInstanceId })}`, "success"); } catch (error) { showNotice(`No se pudo exportar: ${String(error)}`, "error"); } });
  el("#analyze-crash").addEventListener("click", async () => {
    const panel = el("#recovery-result"); panel.hidden = false;
    try {
      const report = await invoke<CrashAnalysis>("analyze_latest_crash", { instanceId: selectedInstanceId });
      const title = document.createElement("h3"); title.textContent = report.summary;
      const detail = document.createElement("p"); detail.textContent = report.detected ? (report.suspectedMods.join(" · ") || "No se identificó un mod concreto; usa Reparar para verificar archivos.") : "Juega normalmente; no hay ningún cierre que recuperar.";
      panel.replaceChildren(title, detail);
      if (report.detected) {
        const actions = document.createElement("div"); actions.className = "actions";
        const safe = document.createElement("button"); safe.className = "secondary"; safe.textContent = "Activar modo seguro";
        safe.addEventListener("click", async () => { showNotice(await invoke<string>("enable_safe_mode", { instanceId: selectedInstanceId }), "success"); });
        const rollback = document.createElement("button"); rollback.className = "secondary"; rollback.textContent = "Volver al último respaldo";
        rollback.addEventListener("click", async () => {
          const backups = await invoke<BackupEntry[]>("list_instance_backups", { instanceId: selectedInstanceId });
          if (!backups[0]) return showNotice("No existe un respaldo anterior.", "neutral");
          if (!window.confirm("Se restaurará el respaldo más reciente y se conservará el estado actual. ¿Continuar?")) return;
          showNotice(await invoke<string>("restore_instance_backup", { instanceId: selectedInstanceId, backupPath: backups[0].path }), "success");
        });
        actions.append(safe, rollback); panel.append(actions);
      }
    } catch (error) { panel.textContent = String(error); }
  });
  el<HTMLFormElement>("#server-form").addEventListener("submit", async event => {
    event.preventDefault();
    const name = el<HTMLInputElement>("#server-name");
    const address = el<HTMLInputElement>("#server-address");
    try {
      const saved = await invoke<SavedServer>("save_server", { name: name.value, address: address.value });
      name.value = ""; address.value = "";
      showServerForm(false);
      showToast(`${saved.name} añadido.`, "success");
      await refreshServers();
    } catch (error) {
      el("#server-feedback").textContent = String(error);
    }
  });
  el("#show-server-form").addEventListener("click", () => showServerForm(true));
  el("#cancel-server-form").addEventListener("click", () => showServerForm(false));
  el("#ping-all-servers").addEventListener("click", () => void refreshServers());
  void refreshServers();
  void setupDiscordSettings();
  el<HTMLFormElement>("#benchmark-form").addEventListener("submit", async event => {
    event.preventDefault();
    try {
      const entry = await invoke<BenchmarkEntry>("record_benchmark", { instanceId: selectedInstanceId, label: el<HTMLInputElement>("#benchmark-label").value });
      el<HTMLInputElement>("#benchmark-label").value = "";
      showNotice(`Medición guardada: ${entry.averageFps} FPS, 1% low ${entry.onePercentLow}.`, "success");
      await refreshBenchmarks();
    } catch (error) { showNotice(String(error), "error"); }
  });
  el("#compare-benchmark").addEventListener("click", compareBenchmarks);
  el("#jvm-args").addEventListener("change", () => void saveJavaSettings());
  void loadJavaPresets();
  el("#refresh-logs").addEventListener("click", () => void refreshLogList(el<HTMLSelectElement>("#log-file").value));
  el<HTMLSelectElement>("#log-file").addEventListener("change", event => void showLog((event.target as HTMLSelectElement).value));
  el("#copy-log").addEventListener("click", async () => {
    if (!currentLogText) return;
    showToast(await copyText(currentLogText) ? "Registro copiado al portapapeles." : "No se pudo copiar el registro.", "success");
  });
  el("#verify-integrity").addEventListener("click", async () => {
    const panel = el("#recovery-result"); panel.hidden = false;
    try {
      const report = await invoke<IntegrityReport>("verify_instance_integrity", { instanceId: selectedInstanceId });
      const serverInstance = selectedInstanceId.startsWith("server-");
      const title = document.createElement("h3"); title.textContent = !report.valid ? "La instancia necesita reparación" : report.verifiedFiles ? "Integridad verificada" : "Nada que verificar todavía";
      const detail = document.createElement("p");
      const extras = report.unmanagedFiles.length
        ? serverInstance ? ` · ${report.unmanagedFiles.length} mods tuyos se apartarán al jugar` : ` · ${report.unmanagedFiles.length} mods personales preservados`
        : "";
      detail.textContent = `${report.summary}${extras}`;
      panel.replaceChildren(title, detail);
      if (!report.valid) {
        const repair = document.createElement("button"); repair.className = "primary"; repair.textContent = "Reparar archivos"; panel.append(repair);
        // Un servidor de la red se repara sincronizándolo otra vez; el resto, preparando la versión.
        repair.addEventListener("click", () => serverInstance ? void repairNetworkInstance(repair) : all<HTMLButtonElement>(".install-action")[0]?.click());
      }
    } catch (error) { panel.textContent = `No se pudo verificar: ${String(error)}`; }
  });
  el("#recommend-profile").addEventListener("click", recommendProfile);
  el("#read-benchmark").addEventListener("click", async () => { try { const report = await invoke<BenchmarkReport>("read_benchmark", { instanceId: selectedInstanceId }); el("#benchmark-summary").textContent = report.available ? `${report.averageFps} FPS · 1% low ${report.onePercentLow} · ${report.memoryUsedMb} MB — ${report.recommendation}` : report.recommendation; } catch (error) { showNotice(String(error), "error"); } });
  el("#analyze-mod-impact").addEventListener("click", async () => {
    try { const report = await invoke<ModImpactReport>("analyze_mod_impact", { instanceId: selectedInstanceId });
      el("#mod-impact-summary").textContent = `${report.modCount} mods · ${report.totalSizeMb.toFixed(1)} MB · ${report.recommendation}`; }
    catch (error) { showNotice(`No se pudo analizar: ${String(error)}`, "error"); }
  });
  el("#apply-performance-mods").addEventListener("click", async () => {
    const projects = [el<HTMLInputElement>("#enable-bura").checked && "bura", el<HTMLInputElement>("#enable-rhenium").checked && "rhenium-mod"].filter(Boolean) as string[];
    if (!projects.length) return showNotice("Marca al menos un mod experimental para instalarlo.", "neutral");
    const button = el<HTMLButtonElement>("#apply-performance-mods"); button.disabled = true;
    try {
      await invoke("create_instance_backup", { instanceId: selectedInstanceId });
      for (const projectId of projects) await invoke("install_modrinth", { instanceId: selectedInstanceId, version: selectedMinecraftVersion, projectId });
      showNotice(`${projects.length} optimizaciones experimentales instaladas. Se creó una selección reversible.`, "success");
      await showInstanceContent();
    } catch (error) { showNotice(`No se pudo aplicar: ${String(error)}`, "error"); }
    finally { button.disabled = false; }
  });
  el("#export-profile").addEventListener("click", async () => {
    try { showNotice(`Perfil exportado: ${await invoke<string>("export_profile", { instanceId: selectedInstanceId })}`, "success"); }
    catch (error) { showNotice(`No se pudo exportar el perfil: ${String(error)}`, "error"); }
  });
  el("#import-profile").addEventListener("click", async () => {
    const profilePath = window.prompt("Ruta del archivo .aureusprofile")?.trim(); if (!profilePath) return;
    try { await invoke<ManagedInstance>("import_profile", { instanceId: selectedInstanceId, profilePath }); showNotice("Perfil importado. El estado anterior quedó respaldado.", "success"); await refresh(); }
    catch (error) { showNotice(`No se pudo importar el perfil: ${String(error)}`, "error"); }
  });
  el<HTMLSelectElement>("#managed-instance").addEventListener("change", async event => {
    const selector = event.target as HTMLSelectElement;
    const id = selector.value;
    if (!id) return;
    const previousId = selectedInstanceId;
    selector.disabled = true;
    try {
      const version = await invoke<string>("select_managed_instance", { id });
      selectedInstanceId = id;
      if (!id.startsWith("server-")) rememberPersonalMode();
      selectedMinecraftVersion = version;
      await refreshManagedInstances(id);
      el<HTMLSelectElement>("#minecraft-version").value = version;
      all(".selected-version-label").forEach(label => label.textContent = version);
      await refresh();
    } catch (error) {
      selector.value = previousId;
      showNotice(`No se pudo seleccionar la instancia: ${String(error)}`, "error");
    } finally {
      selector.disabled = false;
    }
  });
  el("#duplicate-instance").addEventListener("click", async () => { const name = window.prompt("Nombre de la copia", `Copia de ${selectedInstanceId}`)?.trim(); if (!name) return; const id = `${selectedMinecraftVersion}-${Date.now()}`; try { await invoke("duplicate_managed_instance", { sourceId:selectedInstanceId, newId:id, newName:name }); await refreshManagedInstances(id); selectedInstanceId = id; await invoke("select_managed_instance", { id }); showNotice("Instancia duplicada y seleccionada.", "success"); } catch (error) { showNotice(String(error), "error"); } });
  el("#import-instance").addEventListener("click", async () => { const archivePath = window.prompt("Ruta del archivo .aureuspack")?.trim(); if (!archivePath) return; const id = `${selectedMinecraftVersion}-import-${Date.now()}`; try { await invoke("import_instance", { archivePath, newId:id, version:selectedMinecraftVersion }); await refreshManagedInstances(id); selectedInstanceId = id; await invoke("select_managed_instance", { id }); showNotice("Paquete importado y aislado correctamente.", "success"); } catch (error) { showNotice(String(error), "error"); } });
  el("#delete-instance").addEventListener("click", async () => { if (!selectedInstanceId || !window.confirm(`¿Eliminar ${selectedInstanceId} y sus archivos?`)) return; try { await invoke("delete_managed_instance", { id:selectedInstanceId, deleteFiles:true }); await invoke("select_version", { version:selectedMinecraftVersion }); selectedInstanceId = selectedMinecraftVersion; await refreshManagedInstances(); showNotice("Instancia eliminada.", "success"); } catch (error) { showNotice(String(error), "error"); } });
  void refreshAccounts();
  void listen<LaunchProgress>("network-prefetch", event => {
    if (networkPrefetch && prefetchServerId) setInstallNote(prefetchServerId, `Preparando · ${event.payload.percent}%`);
  }).catch(error => console.warn("No se pudo escuchar la preparación en segundo plano", error));
  void listen<LaunchProgress>("launch-progress", event => {
    // Un aviso tardío de un inicio ya cancelado no debe volver a tapar PLAY.
    if (!launchLocked && !installInProgress && !networkSyncInProgress) return;
    const progress = event.payload;
    el("#launch-progress").hidden = false;
    el("#launch-stage").textContent = progress.stage;
    el("#launch-percent").textContent = `${progress.percent}%`;
    el("#launch-detail").textContent = progress.detail;
    el("#launch-progress-bar").style.width = `${progress.percent}%`;
    if (progress.percent === 100) {
      // Minecraft ya abrió: el botón vuelve a su sitio y deja paso a "Cerrar Minecraft".
      window.setTimeout(() => { el("#launch-progress").hidden = true; }, 1500);
      el<HTMLButtonElement>("#kill-game").hidden = false;
      el<HTMLButtonElement>("#cancel-launch").hidden = true;
      all<HTMLButtonElement>(".play-action").forEach(button => button.hidden = true);
      unlockLaunch();
    }
  }).catch(error => console.warn("No se pudo escuchar el progreso de inicio", error));
  // La lectura lanza procesos del sistema (PowerShell en Windows), así que solo
  // corre mientras "Avanzado" de Rendimiento está abierto y visible.
  window.setInterval(async () => {
    const visible = !document.hidden
      && el('[data-view-panel="performance"]').classList.contains("active")
      && el<HTMLDetailsElement>("#performance-advanced").open;
    if (!visible) return;
    try {
      const runtime = await invoke<RuntimeStatus>("runtime_status");
      if (!runtime.running) {
        el("#telemetry-summary").textContent = "Minecraft no está abierto. Juega con esta sección abierta para ver su consumo.";
        return;
      }
      const telemetry = await invoke<SystemTelemetry>("system_telemetry", { pid: runtime.pid });
      // Solo macOS detecta la limitación térmica; "Normal" no se muestra porque
      // en Windows y Linux no se comprueba.
      const thermal = telemetry.thermalState !== "Normal" ? ` · ${telemetry.thermalState}` : "";
      el("#telemetry-summary").textContent = `${telemetry.processMemoryMb} MB · CPU ${telemetry.processCpuPercent.toFixed(1)}%${thermal} · se actualiza cada 3 s`;
    } catch { /* Optional telemetry must not affect launching. */ }
  }, 3000);
  document.addEventListener("visibilitychange", syncBackgroundPlayback);
  void listen<string>("game-state", event => {
    gameRunning = false;
    syncBackgroundPlayback();
    const successful = event.payload.includes("correctamente");
    showToast(event.payload, successful ? "success" : "error");
    if (!successful) {
      showNotice(`${event.payload}. Revisa el registro en Biblioteca → Herramientas avanzadas.`, "error");
      el<HTMLDetailsElement>("#library-tools").open = true;
      void refreshLogList();
    }
    el<HTMLButtonElement>("#kill-game").hidden = true;
    el<HTMLButtonElement>("#kill-game").disabled = false;
    resetLaunchProgress();
    void refreshRuntime();
  }).catch(error => console.warn("No se pudo escuchar el estado del juego", error));
  // Restaurar la sesión puede renovar el token por internet: no se espera, para
  // que ningún botón quede bloqueado mientras tanto.
  void (async () => {
    try {
      const restored = await invoke<MinecraftSession | null>("current_minecraft_session")
        ?? await invoke<MinecraftSession | null>("ensure_active_session").catch(() => null);
      if (restored) applyMinecraftSession(restored);
    } catch (error) {
      console.warn("No se pudo restaurar la sesión", error);
    }
  })();
  el("#confirm-launch").addEventListener("click", playMinecraft);
  el("#configure-before-launch").addEventListener("click", () => {
    el<HTMLDialogElement>("#launch-confirmation").close();
    switchView("performance");
  });
  el("#cancel-launch").addEventListener("click", cancelLaunch);
  el("#home-preview-exit").addEventListener("click", () => switchView("owner"));
  el("#launch-lock-cancel").addEventListener("click", cancelLaunch);
  el("#kill-game").addEventListener("click", killMinecraft);
  await Promise.allSettled([refreshRuntime(), loadSelectedVersion().then(() => refreshManagedInstances())]);
  const showSnapshots = el<HTMLInputElement>("#show-snapshots");
  showSnapshots.checked = localStorage.getItem("aureus.showSnapshots") === "true";
  showSnapshots.addEventListener("change", () => {
    localStorage.setItem("aureus.showSnapshots", String(showSnapshots.checked));
    renderVersionOptions();
  });
  void loadVersionCatalog();
  window.setInterval(refreshRuntime, 1000);
  el("#run-diagnostics").addEventListener("click", async () => {
    showNotice("Recopilando diagnóstico local…");
    try {
      const report = await invoke<Diagnostics>("collect_diagnostics");
      const output = el<HTMLPreElement>("#diagnostics-output");
      output.textContent = [
        `${report.operatingSystem} · ${report.architecture}`,
        report.javaVersion,
        `Fabric: ${report.fabricInstalled ? "OK" : "FALTA"} · API: ${report.fabricApiInstalled ? "OK" : "FALTA"} · Aureus: ${report.aureusInstalled ? "OK" : "FALTA"}`,
        `Directorio: ${report.minecraftDirectory}`,
        "", "Último registro:", report.latestLogTail,
      ].join("\n");
      output.hidden = false;
      showNotice("Diagnóstico completado.", "success");
    } catch (error) {
      showNotice(`Falló el diagnóstico: ${String(error)}`, "error");
    }
  });
  el("#clean-caches").addEventListener("click", async () => {
    try { showNotice(await invoke<string>("clean_safe_caches", { instanceId: selectedInstanceId }), "success"); }
    catch (error) { showNotice(`No se pudo limpiar: ${String(error)}`, "error"); }
  });

  try {
    displayBackground(await loadAsset("home-background"));
    void refreshNetwork();
    const savedSkin = await loadAsset("local-skin");
    if (savedSkin) displaySkin(savedSkin, localStorage.getItem("aureus.skinName") ?? "Skin importada");
  } catch (error) {
    console.warn("No se pudieron restaurar los recursos visuales locales", error);
  }

  el<HTMLInputElement>("#background-file").addEventListener("change", async event => {
    const file = (event.target as HTMLInputElement).files?.[0];
    if (!file) return;
    const video = file.type === "video/mp4" || file.type === "video/webm";
    if (!file.type.startsWith("image/") && !video) return showNotice("Selecciona una imagen, GIF o video MP4/WebM.", "error");
    const limit = video ? 50 : 20;
    if (file.size > limit * 1024 * 1024) return showNotice(`El archivo no puede superar ${limit} MB.`, "error");
    try {
      await saveAsset("home-background", file);
      displayBackground(file);
      showNotice("Portada personalizada guardada.", "success");
    } catch (error) {
      showNotice(`No se pudo guardar la portada: ${String(error)}`, "error");
    }
  });
  el("#remove-background").addEventListener("click", async () => {
    try {
      await removeAsset("home-background");
      displayBackground(null);
      showNotice("Portada personalizada eliminada.", "success");
    } catch (error) {
      showNotice(`No se pudo quitar la portada: ${String(error)}`, "error");
    }
  });
  // Brazos delgados: cambia la vista previa al momento y, con una cuenta
  // activa, vuelve a subir la misma skin a Mojang con el otro modelo.
  const slimToggle = el<HTMLInputElement>("#skin-slim");
  slimToggle.addEventListener("change", async () => {
    const slim = slimToggle.checked;
    skinViewer().setSlim(slim);
    const session = minecraftSession;
    const skin = previewSkin;
    if (!session || !skin) return;
    slimToggle.disabled = true;
    showNotice(slim ? "Cambiando a brazos delgados…" : "Cambiando a brazos normales…");
    try {
      const png = Array.from(new Uint8Array(await skin.arrayBuffer()));
      await invoke<string>("upload_minecraft_skin", { png, slim });
      const [head, body] = await Promise.all([renderSkinHead(skin), renderSkinBody(skin, slim)]);
      setAccountSkinView("head", session.uuid, head);
      setAccountSkinView("body", session.uuid, body);
      showNotice(`Modelo de brazos ${slim ? "delgados" : "normales"} guardado en tu cuenta. Se verá al entrar al juego.`, "success");
    } catch (error) {
      slimToggle.checked = !slim;
      skinViewer().setSlim(!slim);
      showNotice(`No se pudo cambiar el modelo: ${String(error)}`, "error");
    } finally {
      slimToggle.disabled = false;
    }
  });
  el<HTMLInputElement>("#skin-file").addEventListener("change", async event => {
    const file = (event.target as HTMLInputElement).files?.[0];
    if (!file) return;
    const input = event.target as HTMLInputElement;
    input.value = "";
    if (file.type !== "image/png") return showNotice("Las skins deben estar en formato PNG.", "error");
    // El backend usa la cuenta activa y avisa si no hay sesión iniciada.
    const slim = el<HTMLInputElement>("#skin-slim").checked;
    showNotice("Subiendo la skin a tu cuenta de Minecraft…");
    try {
      const png = Array.from(new Uint8Array(await file.arrayBuffer()));
      const message = await invoke<string>("upload_minecraft_skin", { png, slim });
      await saveAsset("local-skin", file);
      localStorage.setItem("aureus.skinName", file.name);
      el("#skin-name").textContent = file.name;
      // Mojang tarda en publicar la skin nueva, así que cabeza y cuerpo se arman con el archivo subido.
      const session = minecraftSession;
      if (session) {
        skinTextureRequests.set(session.uuid, Promise.resolve(file));
        void Promise.all([renderSkinHead(file), renderSkinBody(file, slim)]).then(([head, body]) => {
          setAccountSkinView("head", session.uuid, head);
          setAccountSkinView("body", session.uuid, body);
          if (minecraftSession?.uuid === session.uuid) showAccountHead(session);
        }).catch(() => undefined);
        void showSkinModel(file, slim, () => minecraftSession?.uuid === session.uuid);
      } else {
        displaySkin(file, file.name, slim);
      }
      showNotice(`${message}. Se verá al entrar al juego.`, "success");
    } catch (error) {
      showNotice(`No se pudo subir la skin: ${String(error)}`, "error");
    }
  });
  all(".login-action, .login-action-add").forEach(button => button.addEventListener("click", login));

  const profile = el<HTMLSelectElement>("#profile");
  const requestedPreset = "5gb-12-8-v1";
  if (localStorage.getItem("aureus.requestedPreset") !== requestedPreset) {
    localStorage.setItem("aureus.profile", "custom");
    localStorage.setItem("aureus.memory", "5");
    localStorage.setItem("aureus.requestedPreset", requestedPreset);
  }
  const storedProfile = localStorage.getItem("aureus.profile");
  profile.value = storedProfile ?? "custom";
  updateProfile(profile.value);
  profile.addEventListener("change", event => updateProfile((event.target as HTMLSelectElement).value, true));

  const memory = el<HTMLInputElement>("#memory");
  const storedMemory = localStorage.getItem("aureus.memory");
  memory.value = storedMemory ?? "5";
  el<HTMLOutputElement>("#memory-value").value = `${memory.value} GB`;
  memory.addEventListener("input", event => {
    const value = (event.target as HTMLInputElement).value;
    el<HTMLOutputElement>("#memory-value").value = `${value} GB`;
    localStorage.setItem("aureus.memory", value);
    if (activeInstance) {
      activeInstance.memoryMb = Number(value) * 1024;
      void invoke("upsert_managed_instance", { instance: activeInstance }).catch(error =>
        showNotice(`No se pudo guardar la memoria: ${String(error)}`, "error"));
    }
  });

  // Preferencias del launcher: se guardan en este equipo.
  const bindPreference = (selector: string, key: string, fallback: boolean, apply?: (on: boolean) => void) => {
    const input = el<HTMLInputElement>(selector);
    const stored = localStorage.getItem(key);
    input.checked = stored === null ? fallback : stored === "true";
    apply?.(input.checked);
    input.addEventListener("change", () => {
      localStorage.setItem(key, String(input.checked));
      apply?.(input.checked);
    });
  };
  bindPreference("#keep-open", "aureus.keepOpen", true);
  bindPreference("#large-text", "aureus.largeText", false, on => document.documentElement.classList.toggle("large-text", on));
  bindPreference("#reduce-motion", "aureus.reduceMotion", false, on => {
    document.documentElement.classList.toggle("reduce-motion", on);
    syncBackgroundPlayback();
  });

  // La etiqueta de versión toma la del launcher instalado, no un texto fijo.
  void getVersion().then(version => {
    el("#launcher-version").textContent = `v${version}`;
    el("#launcher-about-version").textContent = `Launcher ${version}`;
  }).catch(() => undefined);

  const updateCheck = el<HTMLInputElement>("#update-check");
  updateCheck.checked = localStorage.getItem("aureus.updateCheck") !== "false";
  updateCheck.addEventListener("change", () => localStorage.setItem("aureus.updateCheck", String(updateCheck.checked)));
  el("#check-update-now").addEventListener("click", () => {
    if (pendingUpdate) void installPendingUpdate();
    else void checkForAureusUpdate(true);
  });
  el("#global-update").addEventListener("click", () => { if (pendingUpdate) void installPendingUpdate(); });

  const openLink = (url: string) => openUrl(url).catch(error => showNotice(`No se pudo abrir el enlace: ${String(error)}`, "error"));
  const discord = el<HTMLButtonElement>("#open-discord");
  discord.hidden = !isDiscordInvite(DISCORD_INVITE_URL);
  discord.addEventListener("click", () => void openLink(DISCORD_INVITE_URL));
  el("#open-github").addEventListener("click", () => void openLink(GITHUB_REPOSITORY_URL));
  if (updateCheck.checked) void checkForAureusUpdate();

  localStorage.removeItem("aureus.compact");

  const prefetchToggle = el<HTMLInputElement>("#network-prefetch");
  prefetchToggle.checked = localStorage.getItem("aureus.networkPrefetch") !== "false";
  prefetchToggle.addEventListener("change", () => localStorage.setItem("aureus.networkPrefetch", String(prefetchToggle.checked)));
  const advancedToggle = el<HTMLInputElement>("#advanced-tools");
  advancedToggle.checked = localStorage.getItem("aureus.advancedTools") === "true";
  advancedToggle.addEventListener("change", () => {
    localStorage.setItem("aureus.advancedTools", String(advancedToggle.checked));
    applyNetworkMode();
  });

  const savedView = (localStorage.getItem("aureus.view") as ViewName | null) ?? "home";
  switchView(pageCopy[savedView] ? savedView : "home");
  await refresh();
});
