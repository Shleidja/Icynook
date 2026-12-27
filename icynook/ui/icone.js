// Préparation des icônes, pour le dock et les réglages.
const ICON = 128;

/** Rogne les bords vides et dit si l'icône remplit tout son carré. */
function preparer(rvba) {
  const px = new Uint8ClampedArray(rvba);
  let l = ICON, t = ICON, r = -1, b = -1;
  for (let y = 0; y < ICON; y++) for (let x = 0; x < ICON; x++) if (px[(y * ICON + x) * 4 + 3] > 8) { l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); b = Math.max(b, y); }
  if (r < 0) throw Error('icône vide');
  const src = new OffscreenCanvas(ICON, ICON); src.getContext('2d').putImageData(new ImageData(px, ICON, ICON), 0, 0);
  const w = r - l + 1, h = b - t + 1, z = ICON / Math.max(w, h), c = new OffscreenCanvas(ICON, ICON), g = c.getContext('2d');
  g.imageSmoothingQuality = 'high';
  g.drawImage(src, l, t, w, h, (ICON - w * z) / 2, (ICON - h * z) / 2, w * z, h * z);
  // Coins à 9 % : opaques, l'icône est déjà une tuile pleine et on la découpe ; sinon on la pose sur une tuile.
  const d = g.getImageData(0, 0, ICON, ICON).data, i = Math.round(ICON * .09), j = ICON - 1 - i;
  return { c, plein: [[i, i], [j, i], [i, j], [j, j]].every(([x, y]) => d[(y * ICON + x) * 4 + 3] > 200) };
}
