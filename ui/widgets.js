let track = '', picture = null, last = '';
// The search opens over its field, with its results under it.
$('#search').onclick = () => invoke('summon', { panel: 'search', top: $('#search').getBoundingClientRect().top }).catch(console.error);
/** Called by the application on every change. */
window.setState = ({ cfg, look, music: m }) => {
  applyLook(look);
  $('#search').classList.toggle('glyph', !cfg.search_field);
  $('#search').hidden = cfg.search !== 'desktop'; $('#search span').textContent = t('Application, file, setting…');
  $('#music').hidden = cfg.music !== 'desktop' || !m;
  if (m && !$('#music').hidden) {
    if (track !== m.title + m.artist) {
      track = m.title + m.artist; picture = el('i', { textContent: '♪' });
      const mine = track; coverUrl().then((src) => { if (src && mine === track) { const old = picture; picture = el('img', { src, alt: '' }); old.replaceWith(picture); } });
    }
    const key = (label, d, action) => { const b = el('button', { title: label, ariaLabel: label, onclick: () => invoke('music_action', { action }).catch(console.error) }); b.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`; return b; };
    $('#music').replaceChildren(picture, el('div', {}, el('b', { textContent: m.title, title: m.title }), el('span', { textContent: m.artist }), el('nav', {}, key(t('Previous'), 'M6 5h2.500v14H6zM20 5v14L9.500 12z', 'previous'),
      key(m.playing ? t('Pause') : t('Play'), m.playing ? 'M7 5h3.500v14H7zM13.500 5H17v14h-3.500z' : 'M8 5l11 7-11 7z', 'toggle'), key(t('Next'), 'M15.500 5H18v14h-2.500zM4 5l10.500 7L4 19z', 'next'))));
  }
  // Only the cards take clicks: the desktop icons around stay within reach.
  const q = devicePixelRatio, zones = [...document.querySelectorAll('.card:not([hidden])')].map((c) => c.getBoundingClientRect()).map((r) => [r.left, r.top, r.width, r.height].map((v) => Math.round(v * q))), sign = JSON.stringify(zones);
  if (sign !== last) { last = sign; invoke('place', { panes: [], zones }).catch(console.error); }
};
invoke('ready');
