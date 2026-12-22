// Dibuja la cabeza 3D (vista en ángulo) del personaje a partir de su skin.
// Se pinta una sola vez en un canvas y se guarda como imagen, así que no
// necesita WebGL ni librerías: solo transformaciones afines del canvas 2D.

type Vec3 = [number, number, number];
type Face = { sx: number; sy: number; origin: Vec3; u: Vec3; v: Vec3; normal: Vec3 };

// Caras de la cabeza en la plantilla de skin de Minecraft (8×8 cada una).
// x hacia la derecha del espectador, y hacia arriba, z hacia el espectador.
const HEAD_FACES: Face[] = [
  { sx: 8, sy: 8, origin: [-4, 4, 4], u: [1, 0, 0], v: [0, -1, 0], normal: [0, 0, 1] },    // frente
  { sx: 16, sy: 8, origin: [4, 4, 4], u: [0, 0, -1], v: [0, -1, 0], normal: [1, 0, 0] },   // lado izquierdo del personaje
  { sx: 0, sy: 8, origin: [-4, 4, -4], u: [0, 0, 1], v: [0, -1, 0], normal: [-1, 0, 0] },  // lado derecho del personaje
  { sx: 24, sy: 8, origin: [4, 4, -4], u: [-1, 0, 0], v: [0, -1, 0], normal: [0, 0, -1] }, // nuca
  { sx: 8, sy: 0, origin: [-4, 4, -4], u: [1, 0, 0], v: [0, 0, 1], normal: [0, 1, 0] },    // arriba
  { sx: 16, sy: 0, origin: [-4, -4, 4], u: [1, 0, 0], v: [0, 0, -1], normal: [0, -1, 0] }, // abajo
];

// Ángulo de cámara parecido al de la referencia: frente girado a la izquierda,
// costado visible a la derecha y un poco de la parte de arriba.
const YAW = (-35 * Math.PI) / 180;
const PITCH = (22 * Math.PI) / 180;
const HAT_SCALE = 9 / 8; // Minecraft agranda la capa de sombrero medio píxel por lado.
const TEXEL = 12; // píxeles de salida por píxel de skin

function rotate([x, y, z]: Vec3): Vec3 {
  const x1 = x * Math.cos(YAW) + z * Math.sin(YAW);
  const z1 = -x * Math.sin(YAW) + z * Math.cos(YAW);
  return [x1, y * Math.cos(PITCH) - z1 * Math.sin(PITCH), y * Math.sin(PITCH) + z1 * Math.cos(PITCH)];
}

function loadSkin(png: Blob): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(png);
    const image = new Image();
    image.onload = () => { URL.revokeObjectURL(url); resolve(image); };
    image.onerror = () => { URL.revokeObjectURL(url); reject(new Error("La skin no es una imagen válida")); };
    image.src = url;
  });
}

// En skins antiguas de 64×32 la zona del sombrero suele venir rellena; Minecraft
// la ignora si no tiene ningún píxel transparente, y aquí se hace lo mismo.
function hatIsUsable(image: HTMLImageElement): boolean {
  if (image.naturalHeight !== 32) return true;
  const probe = document.createElement("canvas");
  probe.width = 32; probe.height = 16;
  const context = probe.getContext("2d");
  if (!context) return false;
  context.drawImage(image, 32, 0, 32, 16, 0, 0, 32, 16);
  const pixels = context.getImageData(0, 0, 32, 16).data;
  for (let i = 3; i < pixels.length; i += 4) if (pixels[i] < 255) return true;
  return false;
}

/** Devuelve la cabeza 3D como imagen PNG (data URL) lista para usar de fondo. */
export async function renderSkinHead(png: Blob): Promise<string> {
  const image = await loadSkin(png);
  if (image.naturalWidth !== 64 || (image.naturalHeight !== 64 && image.naturalHeight !== 32)) {
    throw new Error("La skin no mide 64×64 ni 64×32");
  }
  const withHat = hatIsUsable(image);

  // Tamaño del lienzo según las esquinas del cubo del sombrero ya girado.
  const corners: Vec3[] = [];
  for (const x of [-1, 1]) for (const y of [-1, 1]) for (const z of [-1, 1]) corners.push(rotate([x * 4.5, y * 4.5, z * 4.5]));
  const xs = corners.map(c => c[0]); const ys = corners.map(c => -c[1]);
  const pad = 0.5;
  const minX = Math.min(...xs) - pad, minY = Math.min(...ys) - pad;
  const size = Math.ceil(Math.max(Math.max(...xs) - minX + pad, Math.max(...ys) - minY + pad) * TEXEL);

  const canvas = document.createElement("canvas");
  canvas.width = size; canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("No se pudo crear el lienzo");
  context.imageSmoothingEnabled = false;

  const toScreen = (point: Vec3) => {
    const [x, y] = rotate(point);
    return [(x - minX) * TEXEL, (-y - minY) * TEXEL];
  };
  const draw = (face: Face, scale: number, offsetX: number) => {
    // Se agranda la cara un poquito para que no se vea una línea entre caras.
    const grow = 1.012;
    const center: Vec3 = [0, 1, 2].map(i => face.origin[i] + (face.u[i] + face.v[i]) * 4) as Vec3;
    const at = (p: Vec3): Vec3 => [0, 1, 2].map(i => (center[i] + (p[i] - center[i]) * grow) * scale) as Vec3;
    const o = at(face.origin);
    const uEnd = at([0, 1, 2].map(i => face.origin[i] + face.u[i] * 8) as Vec3);
    const vEnd = at([0, 1, 2].map(i => face.origin[i] + face.v[i] * 8) as Vec3);
    const [ox, oy] = toScreen(o); const [ux, uy] = toScreen(uEnd); const [vx, vy] = toScreen(vEnd);
    context.setTransform((ux - ox) / 8, (uy - oy) / 8, (vx - ox) / 8, (vy - oy) / 8, ox, oy);
    context.drawImage(image, face.sx + offsetX, face.sy, 8, 8, 0, 0, 8, 8);
  };
  const facesViewer = (face: Face) => rotate(face.normal)[2] > 0;

  // Orden: interior del sombrero (caras de atrás), cabeza, sombrero de frente.
  if (withHat) HEAD_FACES.filter(face => !facesViewer(face)).forEach(face => draw(face, HAT_SCALE, 32));
  HEAD_FACES.filter(facesViewer).forEach(face => draw(face, 1, 0));
  if (withHat) HEAD_FACES.filter(facesViewer).forEach(face => draw(face, HAT_SCALE, 32));
  context.setTransform(1, 0, 0, 1, 0, 0);
  return canvas.toDataURL("image/png");
}

/**
 * Pone la cabeza en un círculo de avatar. Sin imagen deja la inicial, que
 * también queda como texto para lectores de pantalla.
 */
export function paintAvatar(node: HTMLElement, letter: string, head: string | null) {
  node.textContent = letter;
  if (head) {
    node.style.backgroundImage = `url("${head}")`;
    node.classList.add("has-head");
  } else {
    node.style.removeProperty("background-image");
    node.classList.remove("has-head");
  }
}
