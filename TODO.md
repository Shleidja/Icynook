# La suite : plan et liste

La 0.1.0 est la base. On reste en 0.x jusqu'à ce que tout soit bien débogué ; la 1.0 sortira quand tu en seras contente. Chaque version est utilisable seule et finit par une release.

## Les règles

1. **Un bouton par chose, à un seul endroit.**
2. **Tout se place et se dimensionne.** Position, taille, forme, couleur, visibilité.
3. **Nos panneaux restent simples.** Chacun finit par un lien vers le réglage complet de Windows.
4. **Tout bouge en douceur**, avec un réglage pour accélérer ou couper les animations.
5. **Revenir à Windows reste toujours possible**, et Wallpaper Engine garde le fond d'écran.

| Chose | Son seul endroit |
|---|---|
| Applications, réglages, veille, arrêt | Menu démarrer, sur Icy |
| Recherche | Avec Icy, avec l'heure, dans le dock ou sur le bureau, au choix |
| Son, réseau, luminosité, musique | Une icône chacun, à côté de l'heure |
| Date, calendrier, notifications | L'heure, au bout du verre |
| Applications gardées et ouvertes | Dock, à gauche du séparateur |
| Explorateur, dossiers choisis, corbeille | Dock, à droite du séparateur |

Ce qui disparaît : l'icône Réglages du dock, le menu « Aller » et les réglages en double du menu en haut à gauche.

## Version 0.7 : tout au centre

- [x] Sans barre du haut au départ : tout dans un seul verre, collé au dock.
- [x] Disposition choisie sur des dessins, avec la place de chaque élément au même endroit.
- [x] Réglages passés en revue : un seul endroit par chose, ce qui n'a pas d'effet se replie.
- [x] Langue en liste déroulante, avec les drapeaux.
- [x] Animations : dock, menus, réglages.
- [ ] Vitesse des animations réglable (douces, rapides, aucune).

## Version 0.2 : le dock et l'apparence

**Corrections**

- [x] **Icônes du bureau décalées.** La barre du haut et le dock réservent 112 px de hauteur, contre 48 px pour la barre de Windows. Il ne reste que 9 rangées d'icônes au lieu de 10, et Windows pousse celles de la dernière rangée plus loin. À faire : noter la place de chaque icône avant l'allumage, la garder pendant le mode, la remettre à l'extinction.
- [ ] Dock affiché devant un jeu qui se charge. Vu une fois, une cause probable est corrigée.
- [ ] Clignotement des barres Windows à l'allumage : ramené de 1,5 à 0,9 seconde au total, reste à le supprimer.
- [x] Lancement au démarrage perdu si on désinstalle l'ancienne version pendant une mise à jour.
- [x] Fermeture d'une application figée : 21 secondes, à raccourcir.

**Dock**

- [x] Agrandissement plus doux : 125 % au lieu de 160 % sur l'icône survolée, et environ 106 % sur ses deux voisines. Les suivantes ne bougent plus.
- [x] Choisir combien de voisines grandissent, de 0 à 3.
- [x] Partie droite : Explorateur et Corbeille toujours là, et les dossiers de ton choix entre les deux.
- [x] Régler au pixel près : taille des icônes, espace, épaisseur du bord, arrondi.
- [x] Se cacher quand il ne sert pas : le dock descend, et les fenêtres agrandies récupèrent sa place. Il remonte à l'approche de la souris.
- [x] Régler le délai, la distance d'approche, et s'il remonte par-dessus la fenêtre ou si elle lui rend sa place.

**Barre du haut**

- [x] Forme au choix : éléments flottants, chacun à sa place, ou barre complète d'un bord à l'autre.
- [x] Régler sa hauteur, la taille du texte et celle des icônes.
- [x] Réglages accessibles seulement en haut à gauche.

**Apparence**

- [x] Fond au choix : verre, totalement transparent ou plein.
- [x] Thème sombre appliqué partout.
- [x] Couleur principale au choix.

**Identité**

- [x] Nom : **Icynook**, à la place de « Mode Mac » partout : programme, installateur, dossier de réglages, textes.
- [x] Logo : Icy, le flocon penché. C'est lui qui sert pour l'installateur et l'icône du programme, qui ne changent pas.
- [x] Icy vivant, dans la barre du haut et les réglages : 27 costumes selon la date, dessinés dans le design. Saisons, fêtes, fiertés et visibilités avec leur drapeau, anniversaire.
- [x] Son expression suit l'heure, quel que soit le costume : pas bien réveillé, en forme, fatigué, endormi. Seule exception, le Souvenir trans, toujours calme.
- [x] Réglages : figer un costume ou une expression, garder seulement les saisons, ou tout couper. La date d'anniversaire reste sur le PC.
- [x] Reprendre les réglages de la 0.1 au premier lancement.

**Mises à jour** (0.2.0)

- [x] Icynook cherche ses nouvelles versions, vérifie leur signature et les installe en un clic, ou tout seul pendant une absence.
- [x] Notes de chaque version dans l'application, sur GitHub et dans `CHANGELOG.md`.

**Langues**

- [x] Sortir tous les textes du code dans un fichier par langue : français et anglais pour commencer.
- [x] Suivre la langue de Windows, avec un choix dans les réglages.
- [x] Dates et heures au format de la langue choisie.
- [x] Installateur dans les deux langues.

## Version 0.3 : le son et la musique

- [x] Une seule fenêtre de panneau par écran, réutilisée par tous les panneaux, pour limiter la mémoire.
- [x] Menus reliés à la barre par défaut, ou détachés : relié, le panneau prolonge la barre avec un raccord arrondi et se déroule. Vaut pour la barre complète et les éléments flottants.
- [x] Panneau Son sur le modèle d'EarTrumpet : volume général, volume et coupure de chaque application, rangées par sortie audio.
- [x] Changer de sortie, et envoyer une application vers une autre sortie.
- [x] Musique en cours : pochette, titre, artiste, avancement, commandes. Spotify d'abord, les autres lecteurs suivent.
- [x] Placer la musique dans la barre ou dans le dock, ou la masquer. Le widget sur le bureau vient avec la 0.6.
- [ ] Essayer le changement de sortie avec deux sorties audio : le PC de test n'en a qu'une.

## Version 0.4 : le menu démarrer et la recherche

- [x] Menu démarrer : applications épinglées, liste complète, réglages, verrouiller, veille, redémarrer, éteindre.
- [x] Recherche d'applications, de fichiers et de réglages, avec un renvoi vers le Web.
- [x] Place de la recherche au choix : à gauche, au centre ou à droite de la barre, dans le dock, ou masquée. Sur le bureau : avec les widgets de la 0.6.
- [ ] Essayer pour de vrai verrouiller, mettre en veille, redémarrer et éteindre.
- [x] Raccourci clavier pour la recherche.
- [x] Touche Windows qui ouvre notre menu : en option, éteinte par défaut.

## Version 0.5 : réseau, écran, calendrier et notifications

- [x] Réseau : Ethernet, Wi-Fi, Bluetooth. Ce que le PC n'a pas n'apparaît pas.
- [x] Luminosité de chaque écran.
- [x] Calendrier du mois.
- [x] Icy suit la météo : soleil, pluie, neige, canicule. Éteint au départ, car il faut donner une ville et interroger un service en ligne.
- [x] Notifications : liste, effacer une, tout effacer, ouvrir l'application.

- [ ] Essayer les interrupteurs Wi-Fi et Bluetooth, et la luminosité sur un portable.

## Version 0.6 : tout placer, et passer en public

**Dock seul, sans barre du haut** (demandé le 27 décembre 2026)

- [x] Icy, la recherche, le son, le réseau, la luminosité, la musique, l'heure et les notifications rejoignent le dock. Les panneaux s'ouvrent vers le haut.
- [ ] Confirmer l'idée : la 0.6 suit « en trois parties ». Les deux autres, tout dans le dock ou tout dans Icy, restent dans le design.
- [ ] Déposer une application à la souris sur le dock : la règle est vérifiée, pas le geste.
- [x] En attendant, Icy rejoint le dock dès que la barre du haut est coupée : clic pour les réglages, clic droit pour le menu.

- [x] Choisir la place de chaque élément : gauche, centre, droite ou masqué.
- [x] Enregistrer ses propres ambiances.
- [x] Glisser les icônes du dock, y déposer une application ou un dossier.
- [x] Prévenir quand une nouvelle version est disponible.
- [x] Retirer de l'historique l'adresse e-mail et la description de l'ordinateur, étiquettes comprises.
- [x] Choisir une licence : MIT.
- [ ] Ajouter des captures d'écran.
- [ ] Décider si on signe l'installateur. C'est payant.

## Ce que Windows permet

**Limites à connaître**

- **Les bulles de Windows restent.** On peut refaire la liste des notifications, mais pas la petite bulle qui apparaît, ni l'indicateur des touches de volume.
- **Les icônes près de l'horloge** n'ont pas d'accès officiel. La flèche continue de montrer celles de Windows.
- **Envoyer une application vers une autre sortie audio** passe par une fonction non documentée de Windows. Une mise à jour peut la casser ; le volume par application n'est pas concerné.
- **La touche Windows** demande d'écouter le clavier, ce que certains anti-triche peuvent mal prendre. D'où l'option éteinte par défaut.
- **La mémoire** : 291 Mo en 0.2, 232 Mo en 0.6. On la mesure à chaque version.

## À vérifier sur ton PC

- [ ] Passer une journée avec la 0.1.0.
- [ ] Redémarrer Windows avec « Lancer au démarrage ».
- [ ] Débrancher puis rebrancher un écran.
- [ ] Redémarrer l'Explorateur pendant que le mode est allumé.
- [ ] Un écran réglé à 125 % ou 150 %.

## Idées pour plus tard

- Aperçu des fenêtres au survol du dock.
- Icône qui rebondit pendant l'ouverture d'une application.
- Pastille de notification sur les icônes du dock.
- Raccourci de secours au choix.
