# Icynook

Un dock et une barre du haut en verre pour Windows 11, sur chaque écran. Tout s'éteint d'un geste, et Windows revient comme avant.

- `Ctrl + Alt + Maj + M` : allumer ou éteindre, même si le dock ne répond plus.
- Dernière icône du dock : les réglages. Clic droit dessus : docks liés, retour à Windows.
- Le fond d'écran n'est jamais modifié : Wallpaper Engine continue de le gérer.

## Installer

Lancer `Icynook_x.y.z_x64-setup.exe`. L'installation se fait pour ton compte, sans droits d'administrateur. Windows peut afficher un avertissement, car l'installateur n'est pas signé.

**Mettre à jour :** rien à télécharger. Icynook cherche les nouvelles versions toutes les six heures et l'indique par un point rose sur le flocon ; Réglages > Mises à jour les installe en un clic, ou les laisse s'installer seules. Tant que le dépôt est privé, il faut [GitHub CLI](https://cli.github.com) connecté à un compte qui y a accès.

Les nouveautés de chaque version sont dans [CHANGELOG.md](CHANGELOG.md).

**Désinstaller :** Paramètres > Applications > Icynook. Le bureau Windows est rétabli et le lancement au démarrage retiré. Tes réglages sont gardés, sauf si tu coches la suppression des données.

## En cas de problème

Si la barre des tâches n'est pas revenue :

```powershell
& "$env:LOCALAPPDATA\Icynook\icynook.exe" --restore
```

## Fabriquer l'installateur

Il faut Rust, Node et les Build Tools de Visual Studio.

```powershell
node icynook/release.mjs
```

Avant : changer `version` dans `Cargo.toml` et écrire ses notes dans `CHANGELOG.md`. Avec `--publier`, la version est aussi créée sur GitHub.

L'installateur est signé avec `~/.tauri/icynook.key`. **Cette clé n'est pas dans le dépôt et doit être sauvegardée** : sans elle, les copies installées refuseront toute mise à jour.

Le résultat est dans `icynook/src-tauri/target/release/bundle/nsis/`.

Vérifications : `icynook.exe --check` contrôle les règles sans toucher au bureau, `--selftest` masque et rend dix fois la barre des tâches.

La suite est dans [TODO.md](TODO.md), le détail des choix dans [PLAN.md](PLAN.md).
