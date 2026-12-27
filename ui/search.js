// The search: pages of the Windows settings, and how results are ranked.
const PAGES = [
  { name: "Display", page: "display", also: "screen resolution brightness écran résolution luminosité" }, { name: "Sound", page: "sound", also: "audio volume" },
  { name: "Notifications", page: "notifications" }, { name: "Power", page: "powersleep", also: "sleep battery veille batterie" },
  { name: "Storage", page: "storagesense", also: "disk space disque espace" }, { name: "About this computer", page: "about", also: "system version système" },
  { name: "Bluetooth and devices", page: "bluetooth", also: "appareils" }, { name: "Printers", page: "printers", also: "scanner" },
  { name: "Mouse", page: "mousetouchpad", also: "pointer pointeur" }, { name: "Typing", page: "typing", also: "keyboard clavier" },
  { name: "Network", page: "network", also: "internet" }, { name: "Wi-Fi", page: "network-wifi", also: "wifi" }, { name: "VPN", page: "network-vpn" },
  { name: "Wallpaper", page: "personalization-background", also: "background" }, { name: "Windows colours", page: "personalization-colors", also: "theme dark thème sombre" },
  { name: "Fonts", page: "fonts" }, { name: "Installed applications", page: "appsfeatures", also: "uninstall désinstaller" },
  { name: "Default applications", page: "defaultapps", also: "browser navigateur" }, { name: "Startup applications", page: "startupapps", also: "boot démarrage" },
  { name: "Your account", page: "yourinfo", also: "user utilisateur" }, { name: "Sign-in options", page: "signinoptions", also: "password pin mot de passe" },
  { name: "Date and time", page: "dateandtime", also: "clock horloge" }, { name: "Language and region", page: "regionlanguage", also: "keyboard clavier" },
  { name: "Game mode", page: "gaming-gamemode", also: "jeu" }, { name: "Accessibility", page: "easeofaccess", also: "ease" },
  { name: "Privacy and security", page: "privacy", also: "camera microphone caméra micro" }, { name: "Windows Update", page: "windowsupdate", also: "mises à jour" },
];
/** Without case, accents or curly apostrophes: "été" is found by "ETE". */
const plain = (text) => text.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/’/g, "'").toLowerCase();

/** The best `max` of `list` for what was typed. Every word must be there; names that start with it come first. */
function rank(list, typed, max, words = (x) => x.name) {
  const query = plain(typed).trim(), parts = query.split(/\s+/);
  if (!query) return [];
  return list.map((x) => {
    const name = plain(x.name), all = plain(words(x));
    if (!parts.every((p) => all.includes(p))) return null;
    return { x, score: name === query ? 0 : name.startsWith(query) ? 1 : name.split(/[^\p{L}\p{N}]+/u).some((w) => w.startsWith(parts[0])) ? 2 : name.includes(query) ? 3 : 4 };
  }).filter(Boolean).sort((a, b) => a.score - b.score || a.x.name.length - b.x.name.length || a.x.name.localeCompare(b.x.name)).slice(0, max).map((r) => r.x);
}
