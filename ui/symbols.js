// The drawn symbols of the network and of the sound, for the bar and the dock.
const speaker = (volume, off) => 'M4 9.5v5h3.500L12 18.500v-13L7.500 9.500z' + (off || !volume ? 'M16 9.5l5 5M21 9.5l-5 5' : 'M15.500 9a4.500 4.500 0 0 1 0 6' + (volume > 50 ? 'M18 6.500a8 8 0 0 1 0 11' : ''));
const CABLE = 'M4 6h16v10H4zM8 16v3h8v-3M9 6v3M12 6v3M15 6v3', WIFI = 'M3 9.500a13 13 0 0 1 18 0M6 13a8.500 8.500 0 0 1 12 0M9 16.300a4 4 0 0 1 6 0M12 19.500v0', BLUETOOTH = 'M7 8l10 8-5 4V4l5 4-10 8';
const ARCS = ['M12 19.500v0', 'M9 16.300a4 4 0 0 1 6 0', 'M6 13a8.500 8.500 0 0 1 12 0', 'M3 9.500a13 13 0 0 1 18 0'], STEPS = ['M5 19v-3', 'M10 19v-7', 'M15 19V9', 'M20 19V5'];
const strength = (parts, percent) => parts.map((d, i) => `<path d="${d}" ${!i || percent > i * 25 ? '' : 'class="weak"'}/>`).join('');
/** The symbol of a connection: cable, Wi-Fi or mobile with its strength, a mark without Internet, crossed out without a connection. */
function connection(net) {
  if (!net) return '<path class="weak" d="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c-5 5-5 13 0 18M12 3c5 5 5 13 0 18"/><path d="M4 4l16 16"/>';
  if (!net.internet) return `<path class="weak" transform="translate(-2 3) scale(.82)" d="${net.kind === 'wifi' ? WIFI : net.kind === 'mobile' ? STEPS.join('') : CABLE}"/><path d="M21.500 6v8M21.500 19v0"/>`;
  return net.kind === 'wifi' ? strength(ARCS, net.bars * 20) : net.kind === 'mobile' ? strength(STEPS, net.bars * 20) : `<path d="${CABLE}"/>`;
}
