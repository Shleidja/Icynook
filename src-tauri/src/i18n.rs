//! Interface texts. The code holds the English text, which is also the key; every other language has its file in `ui/locales`.
use crate::config::Language;
use std::{collections::HashMap, sync::{atomic::{AtomicBool, Ordering}, LazyLock}};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

/// The pages load the very same file: `LOCALES.fr = { … };`
static FR: LazyLock<HashMap<String, String>> = LazyLock::new(|| parse(include_str!("../../ui/locales/fr.js")));
static FRENCH: AtomicBool = AtomicBool::new(false);

fn parse(js: &str) -> HashMap<String, String> {
    let json = js.find("= {").zip(js.rfind('}')).map_or("{}", |(a, b)| &js[a + 2..=b]);
    serde_json::from_str(json).unwrap_or_default()
}

/// Applies the choice and returns the language code for the pages. `Auto` follows Windows, English otherwise.
pub fn choose(l: Language) -> &'static str {
    const LANG_FRENCH: u16 = 0x0c;
    let windows = unsafe { GetUserDefaultUILanguage() } & 0x3ff;
    let french = match l { Language::Fr => true, Language::En => false, Language::Auto => windows == LANG_FRENCH };
    FRENCH.store(french, Ordering::Relaxed);
    if french { "fr" } else { "en" }
}

pub fn french() -> bool { FRENCH.load(Ordering::Relaxed) }

/// The text in the chosen language. A missing translation shows in English.
pub fn t(en: &str) -> String {
    french().then(|| FR.get(en).cloned()).flatten().unwrap_or_else(|| en.into())
}

/// Every text of the pages and of the program is translated.
pub fn check_rules() {
    let sources = [
        include_str!("../../ui/bar.html"), include_str!("../../ui/bar.js"), include_str!("../../ui/dock.html"), include_str!("../../ui/dock.js"), include_str!("../../ui/search.js"),
        include_str!("../../ui/widgets.html"), include_str!("../../ui/widgets.js"), include_str!("../../ui/settings.html"), include_str!("../../ui/settings.js"),
        include_str!("main.rs"), include_str!("panels/wifi.rs"), include_str!("panels/weather.rs"), include_str!("dock/item.rs"),
        include_str!("dock/screens.rs"), include_str!("dock/refresh.rs"), include_str!("dock/actions.rs"), include_str!("settings.rs"), include_str!("update.rs"), include_str!("shell/mod.rs"),
    ];
    assert!(FR.len() > 50, "ui/locales/fr.js is unreadable");
    let mut missing = vec![];
    for s in sources {
        for (start, quote) in [("t('", '\''), ("t(\"", '"')] {
            for (i, _) in s.match_indices(start) {
                if s[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') { continue }
                let text = s[i + 3..].split(quote).next().unwrap_or("");
                if !FR.contains_key(text) { missing.push(text) }
            }
        }
    }
    let pages = include_str!("../../ui/search.js");
    missing.extend(pages.match_indices("name: \"").filter_map(|(i, _)| pages[i + 7..].split('"').next()).filter(|t| !FR.contains_key(*t)));
    let icy = include_str!("../../ui/icy.js");
    for start in ["name: \"", "when: \"", "flagDay(\""] {
        missing.extend(icy.match_indices(start).filter_map(|(i, _)| icy[i + start.len()..].split('"').next()).filter(|t| !FR.contains_key(*t)));
    }
    assert!(missing.is_empty(), "missing translations: {missing:#?}");
}
