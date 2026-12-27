# Mode Mac

Un dock et une barre du haut en verre pour Windows 11, sur chaque écran. Tout s'éteint d'un geste, et Windows revient comme avant.

- `Ctrl + Alt + Maj + M` : allumer ou éteindre, même si le dock ne répond plus.
- Dernière icône du dock : les réglages. Clic droit dessus : docks liés, retour à Windows.
- Le fond d'écran n'est jamais modifié : Wallpaper Engine continue de le gérer.

## Installer

Lancer `Mode Mac_x.y.z_x64-setup.exe`. L'installation se fait pour ton compte, sans droits d'administrateur. Windows peut afficher un avertissement, car l'installateur n'est pas signé.

**Mettre à jour :** lancer le nouvel installateur et choisir de **ne pas** désinstaller l'ancienne version. Sinon, tes réglages restent, mais le lancement au démarrage est à réactiver.

**Désinstaller :** Paramètres > Applications > Mode Mac. Le bureau Windows est rétabli et le lancement au démarrage retiré. Tes réglages sont gardés, sauf si tu coches la suppression des données.

## En cas de problème

Si la barre des tâches n'est pas revenue :

```powershell
& "$env:LOCALAPPDATA\Mode Mac\mode-mac.exe" --restore
```

## Fabriquer l'installateur

Il faut Rust, Node et les Build Tools de Visual Studio.

```powershell
cd mode-mac; $env:RUSTFLAGS="--remap-path-prefix=$env:USERPROFILE=~"; npx @tauri-apps/cli@2 build
```

`RUSTFLAGS` évite que ton nom de session Windows se retrouve dans le programme.

Le résultat est dans `mode-mac/src-tauri/target/release/bundle/nsis/`.

Vérification rapide, qui masque et rend dix fois la barre des tâches : `mode-mac.exe --selftest`.

La suite est dans [TODO.md](TODO.md), le détail des choix dans [PLAN.md](PLAN.md).
