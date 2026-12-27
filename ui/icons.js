// Prepares application icons, for the dock and the settings.
const ICON = 128;
const urls = new Map();

/** Trims the empty margins and tells whether the icon fills its whole square. */
function prepareIcon(rgba) {
  const px = new Uint8ClampedArray(rgba);
  let l = ICON, t = ICON, r = -1, b = -1;
  for (let y = 0; y < ICON; y++) for (let x = 0; x < ICON; x++) if (px[(y * ICON + x) * 4 + 3] > 8) { l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); b = Math.max(b, y); }
  if (r < 0) throw Error('empty icon');
  const src = new OffscreenCanvas(ICON, ICON); src.getContext('2d').putImageData(new ImageData(px, ICON, ICON), 0, 0);
  const w = r - l + 1, h = b - t + 1, z = ICON / Math.max(w, h), image = new OffscreenCanvas(ICON, ICON), g = image.getContext('2d');
  g.imageSmoothingQuality = 'high';
  g.drawImage(src, l, t, w, h, (ICON - w * z) / 2, (ICON - h * z) / 2, w * z, h * z);
  // Corners at 9 %: when opaque, the icon already is a full tile and gets clipped; otherwise it sits on a tile.
  const d = g.getImageData(0, 0, ICON, ICON).data, i = Math.round(ICON * .09), j = ICON - 1 - i;
  return { image, full: [[i, i], [j, i], [i, j], [j, j]].every(([x, y]) => d[(y * ICON + x) * 4 + 3] > 200) };
}

/** The icon of an application as a picture address, read only once. */
function iconUrl(key) {
  if (!urls.has(key)) urls.set(key, invoke('icon', { key }).then((rgba) => prepareIcon(rgba).image.convertToBlob()).then((b) => URL.createObjectURL(b)).catch((e) => { urls.delete(key); throw e; }));
  return urls.get(key);
}
