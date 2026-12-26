//! Les réglages : communs aux docks liés, ou propres à chaque écran. Les deux sont gardés.
use crate::{apps, shell};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

/// Une application épinglée. `exe` sert à reconnaître ses fenêtres, `lancer` à l'ouvrir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin { pub nom: String, pub lancer: String, pub exe: String }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position { Gauche, Bas, Droite }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forme { Douce, Ronde, Carree }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockCfg {
    pub dock: bool,
    pub taille: u32,
    pub loupe: u32,
    pub verre: u32,
    pub position: Position,
    pub forme: Forme,
    pub epingles: Vec<Pin>,
    /// Barre du haut, et nom de l'application active dedans.
    pub barre: bool,
    pub nom: bool,
}

impl Default for DockCfg {
    fn default() -> Self {
        Self { dock: true, taille: 52, loupe: 160, verre: 30, position: Position::Bas, forme: Forme::Douce, epingles: vec![], barre: true, nom: true }
    }
}

impl DockCfg {
    /// Un fichier modifié à la main ne doit pas donner un dock inutilisable.
    fn sane(&mut self) {
        self.taille = self.taille.clamp(36, 64);
        self.loupe = self.loupe.clamp(100, 200);
        self.verre = self.verre.clamp(10, 90);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Docks liés : les deux suivent `commun`.
    pub lies: bool,
    /// Chaque dock montre les fenêtres de tous les écrans, pas seulement du sien.
    pub toutes: bool,
    pub commun: DockCfg,
    /// Par identifiant matériel d'écran : Windows peut inverser les numéros 1 et 2.
    pub ecrans: BTreeMap<String, DockCfg>,
}

impl Default for Config {
    fn default() -> Self {
        Self { lies: false, toutes: false, commun: DockCfg::default(), ecrans: BTreeMap::new() }
    }
}

impl Config {
    pub fn parse(bytes: &[u8]) -> serde_json::Result<Self> {
        let mut c: Self = serde_json::from_slice(bytes)?;
        c.commun.sane();
        c.ecrans.values_mut().for_each(DockCfg::sane);
        Ok(c)
    }

    pub fn dock(&self, ecran: &str) -> &DockCfg {
        if self.lies { &self.commun } else { self.ecrans.get(ecran).unwrap_or(&self.commun) }
    }

    /// Le réglage à modifier pour cet écran. Un écran jamais vu part des réglages communs.
    pub fn dock_mut(&mut self, ecran: &str) -> &mut DockCfg {
        if self.lies { return &mut self.commun }
        let commun = &self.commun;
        self.ecrans.entry(ecran.into()).or_insert_with(|| commun.clone())
    }

    pub fn save(&self) -> io::Result<()> {
        shell::write_atomic(&path()?, &serde_json::to_vec_pretty(self)?)
    }
}

fn path() -> io::Result<PathBuf> { Ok(shell::data_dir()?.join("config.json")) }

/// Au premier lancement, le dock reprend les applications épinglées dans la barre des tâches.
pub fn load() -> Config {
    let Ok(path) = path() else { return Config::default() };
    let bytes = fs::read(&path).ok();
    if let Some(c) = bytes.as_ref().and_then(|b| Config::parse(b).ok()) { return c }
    // Fichier illisible : on le met de côté au lieu de l'écraser.
    if bytes.is_some() { let _ = fs::rename(&path, path.with_extension("json.abime")); }
    let mut c = Config::default();
    // Sur un fil à part : le shell y règle COM autrement que le fil des fenêtres.
    c.commun.epingles = std::thread::spawn(apps::taskbar_pins).join().unwrap_or_default();
    let _ = c.save();
    c
}
