# Arena Returns Launcher · Launcher2

Application de bureau Tauri 2 avec Svelte 5, TypeScript et Rust. Le client Java, les manifestes et les objets du CDN restent inchangés. Cette application se construit depuis la racine de `Launcher2`, indépendamment d’Electron.

![Accueil sous Linux](docs/arene-linux.png)

## Développement

Installer Node 24, [rustup](https://rustup.rs/) et les [prérequis Tauri de la plateforme](https://v2.tauri.app/start/prerequisites/). Sous Linux, prévoir WebKitGTK 4.1 et GTK 3.

Le fichier `rust-toolchain.toml` fixe la version de Rust pour le développement, la CI et le build AppImage. La valeur `rust-version` de `src-tauri/Cargo.toml` indique le minimum requis par le projet.

```sh
npm ci
npm run tauri dev
```

`npm run dev` affiche seulement l’interface dans un navigateur. Les transferts et Java nécessitent l’application de bureau. Un build local sans configuration de publication vérifie et installe les mises à jour **du jeu**. L’auto-update **du launcher** reste désactivé tant que le paquet n’intègre pas sa clé publique et son flux de versions.

## Installation du jeu

Le launcher réutilise le dossier `ArenaReturnsClient` existant. Le bouton **Jouer** redevient disponible après le démarrage de Java et permet de lancer un autre client. Le launcher ne recherche pas les processus du jeu. Avant une mise à jour ou une réparation, fermer les clients ouverts et l’ancien launcher Electron pour éviter de remplacer des fichiers en cours d’utilisation.

Sous Linux, un processus détaché lance Java pour éviter que KDE Plasma attribue le son du jeu au launcher. Si `setsid` est disponible, Java démarre aussi dans sa propre session. Fermer le launcher laisse le jeu tourner et Java continue d’écrire dans `java.log`.

| OS | Dossier parent |
| --- | --- |
| Windows | `%APPDATA%` |
| macOS | `~/Library/Application Support` |
| Linux | `$XDG_CONFIG_HOME` ou `~/.config` |

- Au premier démarrage sur une installation Electron, **Vérifier** contrôle les empreintes des fichiers présents et crée l’index. Le launcher lit les réglages de `settings_v2.json` quand ils existent. Les arguments de développement importés restent inactifs jusqu’à l’activation explicite du mode développeur.
- Le canal fournit la version et le manifeste combine les fichiers communs avec ceux de la plateforme. Au démarrage et avant de lancer Java, le launcher compare la taille et la date de modification des fichiers avec l’index. Un écart rend le bouton **Vérifier** disponible si la version est à jour. La vérification recalcule les empreintes des fichiers modifiés et réutilise les autres. **Réparer** recalcule toutes les empreintes, même si les métadonnées sont identiques.
- Le launcher consulte la version du canal toutes les dix minutes depuis Jeu ou Twitch, sans lancer de téléchargement. Le minuteur repart après la fermeture des paramètres ou la fin d’une opération, y compris après une pause. Une réponse tardive est ignorée si une opération a démarré entre-temps. En cas d’échec réseau, le dernier état connu reste affiché. **Jouer** vérifie toujours la version avant de démarrer Java.
- Si le CDN du jeu est indisponible, **Jouer quand même** permet de tenter de lancer une installation déjà indexée pour le canal et la plateforme en cours. Le launcher interroge de nouveau le CDN pendant trois secondes au maximum. Si la panne persiste, il recalcule les empreintes des fichiers indexés avant de démarrer Java. Une mise à jour annoncée par le CDN reste obligatoire. La connexion aux serveurs du jeu reste nécessaire pour jouer en ligne.
- Trois transferts simultanés par défaut. Chaque contenu distinct est téléchargé une fois et vérifié par MD5 pendant l’écriture. Cette empreinte historique sert à détecter une corruption accidentelle. Le manifeste du jeu repose sur la confiance accordée au CDN HTTPS.
- La barre mesure les fichiers ou contenus terminés. Le débit cumule les octets reçus par les téléchargements simultanés sur une fenêtre glissante d’environ cinq secondes. La première estimation apparaît après au moins une seconde de données. Le calcul se poursuit entre les fichiers et redémarre à la reprise après une pause. Le manifeste ne contient pas les tailles des fichiers.
- **Pause** conserve les fichiers entièrement validés. Un fichier interrompu recommence depuis le début. Après fermeture, relancer l’installation ou la réparation permet de réutiliser ces fichiers. En cas de blocage réseau, une lecture en cours peut prendre jusqu’à 20 secondes avant de rendre la main.
- Le dossier frère `ArenaReturnsLauncher2` contient les préférences, l’index, les téléchargements et le journal de restauration. Garder de l’espace pour la copie de travail et les nouvelles données. Après interruption pendant le remplacement des fichiers, le prochain démarrage restaure les originaux avant d’autoriser le lancement.
- Le nettoyage ne concerne que les chemins gérés par l’index précédent. Les sauvegardes, replays et autres fichiers personnels restent à leur place.
- Le jeu utilise son JRE, le classpath et les arguments adaptés à chaque OS. En mode développeur, une configuration séparée ajoute les proxys locaux et staging si nécessaire. Pour un autre fichier, préciser `CONFIGURATION_FILE=...`. Les champs d’arguments acceptent des guillemets. Ne saisir que des options de confiance.

## Paramètres

Dans **Téléchargement**, le curseur **Téléchargements concurrents** règle le nombre maximal de fichiers du jeu téléchargés en parallèle, de 1 à 10. La valeur enregistrée s’applique à la prochaine installation, mise à jour, réparation ou reprise.

Le curseur limite la mémoire maximale du tas Java à 80 % de la mémoire physique, arrondis au Go le plus proche, avec un plafond de 6 Go et un minimum de 1 Go. Le launcher ajuste automatiquement les anciennes valeurs hors limites. En fermant un panneau modifié, choisir **Sauvegarder** ou **Annuler les modifications**. La croix et la touche Échap de la confirmation permettent de reprendre la saisie.

## Mode développeur

Depuis **Jeu** ou **Twitch**, une fois la vérification terminée, taper `devmode` au clavier. Confirmer avec **Oui** pour afficher le bouton **`</>`** à côté de la roue dentée, puis ouvrir le panneau avec ce bouton. **Enregistrer** applique les réglages pour la session. À chaque redémarrage, le canal de production est actif, le bouton est masqué et les options de développement enregistrées restent inactives. **Désactiver le mode développeur** rétablit le canal de production et conserve les valeurs pour une activation ultérieure.

Le panneau permet de choisir le canal CDN, de forcer une version, de compléter les arguments Java et de rechercher les options déclarées dans `game/args`. Le launcher lit ce fichier sans le modifier. Si les options sont indisponibles ou si la saisie ne peut pas être représentée par le formulaire, le champ libre conserve la ligne d’arguments complète.

## Diagnostics et assistance

Dans **Paramètres → Diagnostics**, choisir le journal correspondant au problème. Les chemins ci-dessous sont relatifs au dossier parent indiqué dans le tableau des plateformes.

| Bouton | Fichier | Quand le demander |
| --- | --- | --- |
| Logs launcher | `ArenaReturnsLauncher2/logs/launcher.log` | L’installation, une réparation, une mise à jour ou le lancement échoue. |
| Logs client | `ArenaReturnsClient/game/logs/dofusarena-daily.log` | Le jeu a démarré puis rencontré un problème. Le client gère ses propres archives. |
| Sortie Java | `ArenaReturnsLauncher2/java.log` | Java se ferme avant que le jeu écrive son journal. Récupérer le fichier avant de relancer le jeu, car il est réécrit à chaque lancement. |

Le journal du launcher utilise l’heure UTC. Il indique la version du launcher, le système, l’architecture, les versions du jeu, le canal, la mémoire réservée, les étapes de vérification et de transfert, les erreurs, les restaurations et la sortie de Java si le launcher est encore ouvert. À 2 Mio, il conserve une seule archive `launcher.previous.log`. Les journaux sont locaux. Aucune transmission automatique au support.

Demander au joueur l’heure du problème avec son fuseau horaire et l’extrait correspondant. Relire les fichiers avant partage, en particulier la sortie Java et les logs du client. Ne pas transmettre le dossier complet de travail ni `settings.json`, qui peut contenir des arguments personnalisés.

## Onglet Twitch

Les vues Jeu et Twitch partagent la barre de progression, les commandes et les alertes. Le changement de vue laisse la vérification ou le transfert en cours se poursuivre. On peut mettre en pause dans une vue et reprendre dans l’autre.

Le launcher interroge LauncherAPI au démarrage puis toutes les minutes, y compris depuis Jeu. La pastille rouge indique le nombre de directs. Elle disparaît si aucune chaîne ne diffuse ou si l’API est indisponible. Dans ce dernier cas, la dernière liste reste consultable avec un avertissement. Les miniatures ne sont chargées que dans la vue Twitch. Les chaînes sont classées par audience. La sélection est conservée tant que la chaîne reste en ligne. Les miniatures proviennent du CDN Twitch et le bouton « Regarder sur Twitch » ouvre la chaîne dans le navigateur par défaut.

[Pastille sur l’accueil](docs/twitch-pastille.png) · [Aperçu avec des chaînes fictives](docs/twitch-apercu.png) · [Vue sans direct sous Linux](docs/twitch-linux.png)

## Accueil et actualités

La fenêtre se redimensionne depuis ses bords et ses coins, avec un minimum de 850 × 560. La barre du haut permet de déplacer la fenêtre, d’ouvrir Twitch et de régler les paramètres.

L’application charge les trois derniers articles publiés au démarrage puis toutes les dix minutes, même sur Twitch. Si la fenêtre réduite a suspendu le minuteur, le launcher rattrape le rafraîchissement à sa réouverture. Toute la carte à la une ouvre le même article sur le site officiel. Le lien « Toutes les actualités » sous la liste mène aux archives.

Le launcher ne contient aucun article préinstallé. Si Strapi est inaccessible, il garde les dernières actualités en cache. En l’absence de cache utilisable, un panneau « Actualités indisponibles » permet de réessayer immédiatement sans bloquer le jeu. Une réponse valide sans publication laisse le lien vers les archives accessible.

### Accès à Strapi

Le launcher interroge directement Strapi avec le jeton public du site et de l’ancien launcher. La requête récupère les trois derniers articles par date de publication, avec leur couverture. Le jeton intégré est récupérable dans les exécutables. Dans Strapi, limiter ses droits à la lecture des articles publics et des couvertures nécessaires. Aucune route supplémentaire dans LauncherAPI n’est requise.

Pour tester un autre jeton en local, définir `ARENA_STRAPI_TOKEN` dans l’environnement du processus. Cette valeur est lue à l’exécution. Pour tester la lecture réelle avec le jeton intégré, lancer `cargo test --manifest-path src-tauri/Cargo.toml live_news -- --ignored` sans cette variable.

## Tests

```sh
npm run build
npm test
cd src-tauri
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Les tests Rust utilisent un serveur HTTP local et des fichiers temporaires. Pour vérifier le contrat Windows x64, Linux x64, Mac Intel et Apple Silicon, fournir le chemin d’un manifeste téléchargé dans `ARENA_TEST_MANIFEST`. Le test optionnel suivant effectue une installation Linux, Windows ou macOS complète dans un dossier temporaire puis endommage et répare un fichier de cette copie. Il télécharge plusieurs centaines de Mo sans exécuter Java.

```sh
cargo test --locked live_install_and_repair -- --ignored --nocapture
```

## Paquets locaux

Depuis la racine, sur le système correspondant, exécuter la commande adaptée.

```sh
# Windows x64
npm run tauri build -- --bundles nsis

# Linux x86-64, avec Docker
npm run build:appimage

# Sur macOS, produire un seul DMG Intel + Apple Silicon
rustup target add x86_64-apple-darwin aarch64-apple-darwin
npm run tauri build -- --target universal-apple-darwin --bundles app,dmg
```

Un lancement manuel du workflow GitHub Actions sur une branche produit les trois paquets de test sans activer le canal de publication. Les téléchargements d’artefacts GitHub peuvent nécessiter de restaurer le droit d’exécution sur l’AppImage.

### AppImage Linux x86-64

Pour partager une version locale, utiliser **`dist-linux/ArenaReturnsLauncher-<version>-x86_64.AppImage`**. La commande `npm run build:appimage` utilise Docker, Bash et Node.js sur Linux. Elle construit le binaire et rassemble les bibliothèques dans un environnement Ubuntu 22.04 x86-64 générique. Le cache local est dans `src-tauri/target/appimage-build`. Le script affiche l’empreinte SHA-256 du paquet. Le canal de mise à jour du launcher reste désactivé sur cette version locale.

Une compilation Tauri directe sur une distribution optimisée comme CachyOS peut embarquer une GLib qui exige AVX-512 et provoquer un `SIGILL` sur un autre PC. Changer les options de compilation de Rust seul laisse ces bibliothèques inchangées. Le workflow de publication utilise déjà Ubuntu 22.04.

La cible est Linux x86-64 Intel et AMD avec glibc 2.35 ou ultérieure. Les machines ARM64 nécessitent un autre binaire. Si le transfert a retiré le droit d’exécution, le rétablir avec `chmod +x ArenaReturnsLauncher-<version>-x86_64.AppImage` en remplaçant `<version>` par le numéro de version.

## Publication et auto-update

Le code et les releases restent dans le dépôt privé [ArenaReturns/LauncherRust](https://github.com/ArenaReturns/LauncherRust). Les joueurs interrogent le flux public `https://launcher.cdn.arenareturns.com/launcher/latest.json`. Le préfixe `launcher/` est réservé à l’application de bureau. Les canaux de jeu `production.json` et `staging.json`, les manifestes, les objets du client et les flux Electron restent indépendants.

### Démarrage

![Splash du launcher, téléchargement simulé](docs/splash-linux.png)

Le logo et le fond du splash s’affichent dès le chargement du HTML, avant le démarrage de Svelte. Le splash vérifie la version du launcher avant de contrôler le jeu. Une version plus récente se télécharge automatiquement. Tauri vérifie la signature et la version signée du paquet avant son installation et redémarre le launcher. La progression utilise les octets reçus, avec un pourcentage si la taille est connue. La fermeture de la fenêtre est bloquée pendant le remplacement.

La requête initiale expire après six secondes. Si la vérification ou le téléchargement échoue, l’application garde la version courante et poursuit le contrôle du jeu. On peut réessayer depuis les paramètres. Une opération du jeu ou un transfert en pause empêche le déclenchement manuel.

| Plateforme | Première installation | Mises à jour |
| --- | --- | --- |
| Windows x64 | Exécuter le programme NSIS pour l’utilisateur courant. | NSIS en mode `quiet`, avec redémarrage automatique. Les protections système peuvent toujours intervenir. Les versions portables de test restent hors de ce circuit. |
| macOS Intel et Apple Silicon | Copier l’application du DMG universel dans Applications. | Archive universelle `.app.tar.gz`, remplacement du bundle et relance. Le système peut demander une autorisation d’écriture. |
| Linux x86-64 | Rendre l’AppImage exécutable et la conserver dans un dossier accessible en écriture. | Remplacement de l’AppImage à son emplacement actuel et relance. |

### Configuration GitHub Actions

1. Générer une paire de clés avec [Tauri Updater](https://v2.tauri.app/plugin/updater/). Conserver la clé privée hors du dépôt avec une sauvegarde sécurisée. Définir la variable GitHub `TAURI_SIGNING_PUBLIC_KEY` et les secrets `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Les valeurs sont les contenus des fichiers, pas leurs chemins.
2. Sur macOS, les builds locaux, de test et de publication utilisent la [signature ad hoc de Tauri](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing) avec `bundle.macOS.signingIdentity` réglé sur `"-"`. Aucun certificat ni secret Apple n’est requis. La CI vérifie les architectures Intel et Apple Silicon ainsi que la signature du bundle. L’application n’est pas notariée. À la première ouverture, macOS peut demander une autorisation dans **Réglages Système → Confidentialité et sécurité**. La signature Tauri de l’archive de mise à jour reste obligatoire.
3. Pour la signature Authenticode facultative via PFX, ajouter la variable `WINDOWS_CERTIFICATE_THUMBPRINT` et les secrets `WINDOWS_CERTIFICATE` (PFX en base64) et `WINDOWS_CERTIFICATE_PASSWORD`. La signature Tauri des mises à jour reste obligatoire sur chaque OS.
4. Configurer l’environnement GitHub `launcher-production` du dépôt LauncherRust. Comme pour le déploiement du jeu, définir les variables `S3_ENDPOINT` (HTTPS), `S3_BUCKET` et éventuellement `S3_REGION` (par défaut `auto`), ainsi que les secrets `S3_ACCESS_KEY` et `S3_SECRET_KEY`. Utiliser des droits limités au préfixe `launcher/` si le fournisseur le permet. Aucune clé S3 ou GitHub n’est intégrée à l’application.
5. Le domaine `launcher.cdn.arenareturns.com` doit servir ce préfixe en lecture publique, sans réécriture des binaires. Respecter la revalidation de `launcher/latest.json` et ne pas conserver ses réponses 404 en cache. Les fichiers versionnés sont immuables.

### Mise en ligne

1. Aligner les versions de `package.json`, de `src-tauri/Cargo.toml` et des fichiers de verrouillage. Pousser le tag correspondant, par exemple `v4.0.0`. Le [workflow de build](.github/workflows/build.yml) vérifie la version, construit et signe les paquets, puis crée une release privée en brouillon.
2. Contrôler les paquets et publier le brouillon en release stable depuis GitHub. Les préversions restent exclues. Le [workflow de publication](.github/workflows/publish.yml) copie les quatre paquets sous `launcher/4.0.0/`, relit chaque fichier via le CDN et compare son SHA-256. Il écrit `launcher/latest.json` en dernier, avec les signatures. Les deux architectures Mac utilisent la même archive.
3. En cas d’échec avant la mise à jour du manifeste, le flux précédent reste actif. Corriger la cause et relancer le job de publication. Après publication, attribuer un nouveau numéro à toute correction. Un client déjà à jour refuse les retours à une version plus ancienne.
4. Tester une transition A → B sur Windows, macOS Intel et Apple Silicon, puis Linux. Vérifier également une coupure réseau, le refus d’une signature invalide et le lancement du jeu.
5. Les anciennes installations Electron et les builds de test sans clé nécessitent une première installation du launcher signé. Le dossier du jeu est réutilisé. Les routes actuelles de LauncherAPI pointent toujours sur le dépôt de l’ancien launcher. La bascule des liens du site reste indépendante. Pour Mac, distribuer le DMG aux nouveaux joueurs, jamais l’archive de mise à jour.

## Ressources

Le fond, le logo et les icônes proviennent du launcher fourni. La police de titre Copperplate provient des ressources du site Tifoux. Les autres éléments utilisent Nunito Sans et Lucide. Ces ressources graphiques conservent leurs licences respectives.
