# Mode Mac pour Windows : plan

Ce plan décrit la 0.1.0. La suite est dans [TODO.md](TODO.md).

## 1. Le résultat visé

Une petite application Windows qui ajoute un dock et une barre de menus en verre sur chacun de tes deux écrans, et qui masque les barres des tâches. Un interrupteur ou un raccourci rend le bureau Windows d'origine.

Trois règles guident tout le reste :

1. **Rien n'est remplacé.** L'application se pose par-dessus Windows. Elle ne modifie aucun fichier système et n'injecte rien dans l'Explorateur ni dans les jeux.
2. **Tout est restauré**, même si l'application plante.
3. **Tout se règle** depuis une seule fenêtre, avec effet immédiat.

## 2. Configuration visée

Windows 11, un ou plusieurs écrans, avec ou sans Wallpaper Engine.

## 3. Quelle approche

| Approche | Avantages | Inconvénients |
|---|---|---|
| **Windhawk** (mod « macOS Style Dock ») | Gratuit, prêt tout de suite | S'injecte par défaut dans presque tous les processus. Sa documentation dit que les jeux le supportent souvent mal à cause des anti-triche, et exclut d'office des dossiers comme Battle.net. Compatibilité 26H2 non confirmée |
| **Seelen UI** | Gratuit, open source, dock et barre déjà faits, multi-écran | Bien plus large que ton besoin (tuiles, widgets, menu Démarrer). Licence AGPL-3.0 : du code repris impose la même licence si tu distribues |
| **Application maison** (Rust + Tauri) | Exactement ton rendu, sans injection, retour arrière maîtrisé | À écrire et à maintenir |

**Recommandation : l'application maison.** Le retour arrière et la personnalisation sont tes deux exigences, et c'est l'approche qui les maîtrise le mieux. Tauri permet aussi de reprendre le HTML et le CSS de la maquette.

Avant de coder, essaie Seelen UI une soirée. S'il te suffit, le projet n'a pas lieu d'être.

## 4. Le rendu

Valeurs de départ, toutes modifiables dans la maquette :

| Élément | Valeur | Réglage |
|---|---|---|
| Icônes du dock | 52 px, espacées de 8 px | 36 à 64 px |
| Grossissement au survol | 160 %, dégressif sur environ 2,5 icônes de chaque côté | 100 à 200 % |
| Verre | Flou natif de Windows, 30 % d’opacité sur le dock, coins de 20 px | 10 à 90 % par dock, « Verre partout » pour les barres et les réglages |
| Position | Bas | Gauche, bas, droite |
| Forme des icônes | Douce | Douce, ronde, carrée |
| Barre du haut | 28 px : application active, Aller, Fenêtre, réseau, volume, date | Affichée ou non |
| Thème | Clair | Clair, sombre |

Le flou laisse passer les couleurs de Wallpaper Engine et des fenêtres derrière. Son intensité est fixée par Windows : on règle la teinte et l’opacité.

Trois ambiances changent un dock d’un coup :

- **Complète** : dock en bas avec loupe, et barre du haut.
- **Discrète** : petit dock à gauche, sans loupe.
- **Jeu** : dock masqué automatiquement, sans barre du haut.

Les icônes seront celles de tes applications, recadrées à la forme choisie. Les icônes et fonds d'écran d'Apple sont protégés, donc la maquette utilise des dessins originaux.

## 5. Deux écrans, deux docks

| | Docks liés | Docks séparés |
|---|---|---|
| Icônes et réglages | Identiques, une modification s’applique aux deux | Propres à chaque écran : icônes, taille, position, forme, opacité, ambiance, barre du haut |
| Dans les réglages | « Pour les deux écrans » | Un choix « Écran 1 / Écran 2 », et le dock concerné est entouré |

- **Changer d’avis ne perd rien.** Les réglages communs et ceux de chaque écran sont enregistrés à part. Lier puis séparer redonne les deux docks d’avant.
- **Un dock par écran, à la carte.** Chacun peut être éteint.
- **Applications ouvertes** : chaque dock montre celles de son écran, ou toutes.
- **La loupe** ne s’ouvre que sur le dock survolé.
- **Un écran débranché** : son dock disparaît, ses réglages restent. Ils sont rattachés à l’écran lui-même, pas au numéro 1 ou 2, que Windows peut inverser.

```json
{
  "lies": false,
  "toutes": false,
  "theme": "clair",
  "verre_partout": true,
  "icones_bureau": true,
  "commun": { "taille": 52, "loupe": 160, "position": "bas", "verre": 30, "epingles": ["..."] },
  "ecrans": {
    "<identifiant écran 1>": { "dock": true, "taille": 52, "position": "bas", "epingles": ["..."] },
    "<identifiant écran 2>": { "dock": true, "taille": 42, "position": "gauche", "epingles": ["..."] }
  }
}
```

## 6. Architecture

Un seul exécutable, avec un processus gardien.

```text
mode-mac.exe
├─ par écran : fenêtre Verre    native, sous les icônes, floutée par Windows
├─ par écran : fenêtre Dock     icônes et loupe, ne prend jamais le focus
├─ par écran : fenêtre Barre    réserve 28 px en haut
├─ fenêtre Réglages             ouverte à la demande
└─ mode-mac.exe --watch         gardien : raccourci d'urgence et restauration
```

```text
mode-mac/
├─ src-tauri/src/main.rs    fenêtres par écran, clics, démarrage
├─ src-tauri/src/glass.rs   le verre
├─ src-tauri/src/shell.rs   sauvegarder, masquer, restaurer, gardien
├─ src-tauri/src/dock.rs    un dock par écran, contenu et clics
├─ src-tauri/src/apps.rs    applications ouvertes, icônes, lancement
├─ src-tauri/src/config.rs  réglages communs et par écran
├─ src-tauri/src/bar.rs     actions de la barre du haut
├─ src-tauri/src/status.rs  volume et réseau
├─ src-tauri/src/settings.rs fenêtre des réglages, lancement au démarrage
├─ src-tauri/installer.nsh  fermeture propre avant installation et désinstallation
└─ ui/                      dock.html, bar.html, settings.html, icone.js
```

| Besoin | Mécanisme Windows |
|---|---|
| Libérer la place des barres des tâches | `SHAppBarMessage(ABM_SETSTATE)` en masquage automatique, puis `ShowWindow` sur `Shell_TrayWnd` et `Shell_SecondaryTrayWnd` |
| Flou aux coins arrondis | `Windows.UI.Composition` : `CreateHostBackdropBrush` et un découpage arrondi |
| Réserver la place du dock et de la barre du haut | Appbar : `ABM_NEW`, `ABM_QUERYPOS`, `ABM_SETPOS` |
| S'effacer devant un jeu en plein écran | La fenêtre la plus en avant de l'écran le remplit sans être simplement agrandie |
| Suivre les fenêtres et leur écran | `EnumWindows` et `MonitorFromWindow`, trois fois par seconde |
| Lire les icônes | `IShellItemImageFactory` |
| Volume, réseau, notifications | Ouvrir les panneaux de Windows (`Win+A`, `Win+N`) au lieu de les refaire |

## 7. Le retour arrière

**À l'activation**, dans cet ordre :

1. Lire l'état actuel : barres des tâches et icônes du bureau.
2. L'écrire dans `%APPDATA%\ModeMac\snapshot.json`. Si l'écriture échoue, on s'arrête là.
3. Lancer le gardien et vérifier qu’il a bien obtenu le raccourci. Sinon, on s'arrête là.
4. Masquer les barres des tâches et afficher les docks.

**À la désactivation** : restaurer depuis le fichier, vérifier, puis le supprimer.

| Situation | Ce qui te ramène à Windows |
|---|---|
| Usage normal | Raccourci, interrupteur des réglages, clic droit sur la dernière icône du dock, menu en haut à gauche |
| Dock figé | `Ctrl + Alt + Maj + M`, écouté par le gardien et non par le dock |
| Plantage du dock | Le gardien détecte l'arrêt et restaure |
| Terminal fermé, application tuée avec ses descendants | Le gardien n'en dépend pas : il survit et restaure |
| Arrêt normal du PC | L'état d'origine est rendu avant la fermeture de Windows |
| Coupure de courant | Au lancement suivant, un `snapshot.json` encore présent déclenche la restauration |
| Tout a échoué | `mode-mac.exe --restore` |
| Désinstallation | Restaure, puis supprime l'entrée de démarrage. Les réglages partent si tu le demandes |

Le masquage de la barre disparaît au redémarrage de l'Explorateur. Le masquage *automatique*, lui, est mémorisé par Windows : c'est pour lui que la sauvegarde est indispensable.

## 8. Les étapes

Chaque étape se termine par un test. On ne passe à la suivante que s'il réussit.

### Étape 0 : lever les doutes (terminée)

Le code est dans `mode-mac/`. Il affiche un dock vide par écran.

| Question | Réponse |
|---|---|
| Un dock sur chaque écran | **Oui** |
| Flou avec des coins de 20 px | **Oui**, après abandon de l’acrylique simple, qui donne des coins carrés |
| Flou conservé sans le focus | **Oui** |
| Coût au repos, pour deux docks vides | **196 Mo** de mémoire, moins de **1 %** d’un cœur |
| Restauration depuis la sauvegarde | **Oui**, testée à vide |
| Le gardien réagit à l’arrêt du dock | **Oui**, testé à vide |
| Les barres se masquent et reviennent sur les deux écrans | **Oui**, validé sur ton bureau |
| Démarrer, `Win+A` et `Win+N` s’ouvrent barres masquées | **Oui**, validé sur ton bureau |
| Loupe fluide à 144 Hz et à 60 Hz, verre synchronisé | **Oui**, validé sur ton bureau |
| Les clics hors du dock atteignent la fenêtre derrière | **Oui**, validé sur ton bureau |
| Verre correct devant Wallpaper Engine | **Oui**, validé sur ton bureau |

### Étape 1 : la bascule sûre (terminée)

L'application démarre en mode Mac. Le raccourci fonctionne dans les deux sens, une icône est présente près de l'horloge, et un second lancement est ignoré.

| Test | Résultat |
|---|---|
| Dix bascules de suite (`--selftest`) | État final identique au départ |
| Raccourci, dans les deux sens | Oui |
| Application tuée | Les barres reviennent |
| Dock figé, puis raccourci | L'application est arrêtée, les barres reviennent |
| Gardien tué | Les barres reviennent, l'application se ferme avec un message |
| Arrêt de Windows, simulé | L'état d'origine est rendu avant la fermeture |
| Barre ramenée par l'Explorateur, simulé | Elle est masquée à nouveau |
| Coût au repos | 0 à 1 % d'un cœur, hors affichage des pages |

Reste à vérifier : un vrai redémarrage de l'Explorateur, un vrai arrêt du PC, et le message quand le raccourci est déjà pris.

À l'activation, les barres mettent environ une seconde à disparaître. C'est le temps que l'Explorateur met à les escamoter : surveiller plus souvent n'y change rien.

### Étape 2 : les deux docks (code terminé, à valider à l'usage)

Au premier lancement, chaque dock reprend les applications épinglées dans la barre des tâches.

| Fonction | Détail |
|---|---|
| Clic | Ouvre l'application, la met devant, la réduit si elle y est déjà, ou passe à sa fenêtre suivante |
| Clic droit | Garder dans le dock, détacher, nouvelle fenêtre, fermer |
| Clic droit sur la dernière icône | Docks liés, applications des deux écrans, revenir à Windows |
| Point sous l'icône | Application ouverte ; allongé pour celle qui est devant |
| Fenêtres agrandies | Elles s'arrêtent avant le dock |
| Plein écran | Le dock de cet écran s'efface, l'autre reste |
| Trop d'icônes | Elles rétrécissent au lieu de sortir de l'écran |

Taille, loupe, opacité, position et forme sont déjà lues dans `%APPDATA%\ModeMac\config.json`. Leur fenêtre de réglages arrive à l'étape 4.

Testé sur les deux écrans, en pilotant les pages des docks. Coût mesuré : environ 1 % d'un cœur et 233 Mo de mémoire.

Reste à vérifier : débrancher puis rebrancher un écran pour de vrai, et un vrai jeu en plein écran.

**Fini quand** tu passes une journée sans avoir besoin de la barre des tâches, et que débrancher puis rebrancher un écran redonne le bon dock.

### Étape 3 : la barre du haut (code terminé, à valider à l'usage)

Une barre de verre de 28 px en haut de chaque écran, avec ses propres menus.

| Élément | Détail |
|---|---|
| Logo | Menu Démarrer, icônes de notification, docks liés, applications des deux écrans, revenir à Windows, quitter |
| Nom en gras | L'application la plus en avant **de cet écran** : nouvelle fenêtre, masquer, tout fermer |
| Aller | Bureau, Documents, Téléchargements, Images, Ce PC, Corbeille |
| Fenêtre | Réduire, agrandir ou rétablir, fermer |
| Flèche | Rend la barre Windows principale 5 secondes, ou plus si la souris est dessus |
| Réseau et son | Affichent l'état, et ouvrent les réglages rapides de Windows |
| Date | Ouvre les notifications et le calendrier |

`barre` et `nom` dans `config.json` masquent la barre ou le nom de l'application, par écran ou pour les deux.

Testé sur les deux écrans : une fenêtre agrandie s'arrête sous la barre, et une fenêtre plein écran masque barre et dock de son écran seulement. Coût mesuré, docks compris : environ 1 % d'un cœur et 311 Mo de mémoire.

Deux défauts de la bascule trouvés et corrigés pendant cette étape :

- **Fermer le terminal qui a lancé l'application** tuait aussi le gardien, et la barre des tâches restait en masquage automatique. Le gardien est maintenant indépendant.
- **Éteindre le mode juste après l'avoir allumé** pouvait laisser la barre principale masquée. Les barres sont maintenant surveillées 5 secondes après chaque retour à Windows.

À l'allumage, les barres Windows clignotent environ 3 secondes avant de disparaître : c'est l'animation de l'Explorateur.

**Fini quand** une fenêtre agrandie s'arrête sous la barre, et qu'un jeu en plein écran masque tout.

### Étape 4 : les réglages (code terminé, à valider à l'usage)

La fenêtre s'ouvre depuis la dernière icône du dock, le logo de la barre du haut ou l'icône de notification. Tout s'applique aussitôt.

| Rubrique | Réglages |
|---|---|
| Général | Mode Mac, lancer au démarrage (éteint par défaut) |
| Écrans | Docks liés ou séparés, dock allumé ou non, applications de son écran ou toutes |
| Dock | Ambiance, taille, grossissement, opacité, position, masquage automatique |
| Applications | Forme des icônes, Téléchargements et Corbeille, applications gardées et leur ordre |
| Barre du haut | Affichée ou non, nom de l'application active |
| Apparence | Thème clair ou sombre, verre partout, icônes du bureau |
| Restauration | Ce qui est remis en place, et le retour à Windows |

- **Le dock qu'on règle est entouré**, et un dock masqué automatiquement reste visible pendant ce temps.
- **Lier les docks garde une copie de chacun** : les séparer rend les deux d'avant.
- **Les icônes du bureau** suivent la même règle que les barres : état sauvegardé avant, rendu ensuite, même si l'application est tuée.
- **Un fichier de réglages abîmé** est mis de côté (`config.json.abime`) et les valeurs par défaut sont chargées.

Testé sur les deux écrans, chaque réglage compris. Coût mesuré, réglages fermés : entre 1 et 2 % d'un cœur et 293 Mo de mémoire.

Un vrai jeu en plein écran a bien masqué le dock et la barre de son écran, et laissé l'autre intact.

Reste à vérifier :

- un vrai redémarrage de Windows avec le lancement au démarrage. L'inscription et son retrait sont testés ;
- l'effacement en plein écran pendant qu'un jeu se charge, voir l'étape 5.

**Fini quand** chaque réglage s'applique sans redémarrage, et qu'un fichier abîmé recharge les valeurs par défaut.

### Étape 5 : l'installation (terminée, à valider à l'usage)

Un installateur de 2 Mo, pour un seul compte et sans droits d'administrateur. Le mode d'emploi est dans [README.md](README.md).

Tauri ferme une application en tuant tous ses processus, gardien compris : le bureau resterait à moitié transformé. L'installateur demande donc d'abord à Mode Mac de quitter (`--quit`), et attend que le bureau soit rétabli.

Relancer Mode Mac quand il tourne déjà ouvre ses réglages.

| Test, mode éteint | Résultat |
|---|---|
| Installer | Programme, raccourcis et entrée dans la liste des applications |
| Mettre à jour | Réglages et lancement au démarrage gardés |
| Désinstaller | Tout est retiré, sauf les réglages |
| Désinstaller avec les données | Réglages et cache retirés aussi |

| Test, mode allumé | Résultat |
|---|---|
| Relancer l'application | Ses réglages s'ouvrent, sans deuxième copie |
| Mettre à jour | Mode Mac quitte, Windows est rétabli, 7 s |
| Désinstaller | Windows est rétabli, tout est retiré, 7 s |
| Fermeture demandée à une application figée | Elle est arrêtée, Windows est rétabli, 21 s |

Reste à vérifier :

- un vrai redémarrage de Windows avec le lancement au démarrage ;
- l'effacement en plein écran pendant qu'un jeu se charge. Le raté vu une fois n'a pas pu être reproduit : 4 essais sur 4 réussis avec le processeur chargé, avant comme après la correction.

**Fini quand** installer puis désinstaller laisse Windows dans son état de départ.

## 9. Les risques

| Risque | Réponse |
|---|---|
| La loupe déborde du dock, alors que le verre doit rester dedans | Réglé : deux fenêtres superposées. Si le verre traîne derrière la loupe, on fixe sa largeur au maximum |
| Mémoire : 196 Mo avant même les barres du haut | Une seule page par écran pour le dock et la barre, à mesurer à l’étape 3 |
| La zone transparente du dock bloque les clics | La fenêtre est traversante hors du dock ; à confirmer à la souris |
| L'Explorateur redémarre et sa barre revient | Vérification environ trois fois par seconde, et la barre est remasquée |
| Une mise à jour de Windows change la barre des tâches | Si elle est introuvable, le mode refuse de s'activer |
| Les fenêtres lancées en administrateur ne répondent pas toujours au dock | Limite acceptée, pour ne pas lancer le dock en administrateur |

## 10. Hors du projet

- **Les menus Fichier, Édition, etc. en haut de l'écran.** Les applications Windows n'exposent pas de menu commun comme sur Mac. La barre propose des actions qui marchent partout.
- **Les boutons rouge, jaune et vert sur toutes les fenêtres.** Il faudrait injecter du code dans chaque application.
- **Launchpad, Mission Control, Spotlight.** `Win`, `Win+Tab` et la recherche Windows couvrent le besoin.
- **Aperçu des fenêtres au survol.** À ajouter après l'étape 4 s'il te manque.

## 11. Décisions prises

- Un dock par écran, liés ou séparés au choix.
- Wallpaper Engine gère toujours les fonds d’écran.
- Le verre est l’identité visuelle du mode.

## Sources

- [Windhawk : injection et jeux](https://github.com/ramensoftware/windhawk/wiki/Injection-targets-and-critical-system-processes)
- [Windhawk : macOS Style Dock](https://windhawk.net/mods/macos-style-dock)
- [Seelen UI](https://github.com/eythaann/Seelen-UI)
- [ABM_SETSTATE](https://learn.microsoft.com/en-us/windows/win32/shell/abm-setstate) et [ABM_NEW](https://learn.microsoft.com/en-us/windows/win32/shell/abm-new)
