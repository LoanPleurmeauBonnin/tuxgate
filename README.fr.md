# Tuxgate

*English: [README.md](README.md). Le reste de la documentation est en anglais.*

Un compagnon non officiel pour les jeux Riot Games sous Linux. Tuxgate diagnostique votre système, indique quels jeux peuvent y fonctionner et pourquoi, et vous aide à redémarrer sous Windows quand un jeu l'exige.

> **Tuxgate ne fait pas fonctionner les jeux protégés par Vanguard sous Linux, et rien ne le permet aujourd'hui.**
> Riot Vanguard n'existe pas pour Linux. Tuxgate n'installe, n'émule, ne contourne et ne trompe aucun anti-cheat, et ne le fera jamais.

Tuxgate est un projet indépendant. Il n'est ni affilié à Riot Games ou à CachyOS, ni approuvé ou soutenu par eux. Il n'utilise aucun logo, fichier ou contenu de Riot.

## Ce qu'il fait

| Commande | Rôle |
|---|---|
| `tuxgate doctor` | Diagnostic complet : distribution, noyau, carte graphique et pilotes, Vulkan, Wine, Proton, Secure Boot, TPM, IOMMU, durcissement du noyau, virtualisation, chargeur d'amorçage |
| `tuxgate status` | La même chose en huit lignes |
| `tuxgate games` | Les jeux Riot et leur état documenté sous Linux |
| `tuxgate check valorant` | Pourquoi un jeu est bloqué ou non, avec les sources et les alternatives légitimes |
| `tuxgate report` | Un rapport local en texte, Markdown ou JSON, anonymisé par défaut |
| `tuxgate windows detect` | Recherche une installation Windows existante, en lecture seule |
| `tuxgate windows reboot` | Redémarre une fois sous Windows, après affichage du plan et saisie d'une confirmation |

S'y ajoutent `tuxgate games record` et `tuxgate games history` pour conserver vos propres essais et repérer les régressions, `tuxgate sources`, `tuxgate probes`, et l'option `--json` sur chaque commande.

## Ce qu'il ne fait pas

- Il n'installe ni n'active Vanguard. Cette commande n'existe pas.
- Il ne masque pas une machine virtuelle, ne simule ni TPM ni Secure Boot, et ne modifie aucun fichier de Riot.
- Il n'envoie rien nulle part. Le programme ne contient aucun code réseau.
- Il n'a pas besoin des droits root, n'installe aucun service et ne change jamais durablement votre configuration de démarrage.

## L'état réel

| Jeu | Sous Linux aujourd'hui | Raison |
|---|---|---|
| VALORANT | Bloqué | Exige Riot Vanguard, qui n'existe que pour Windows |
| League of Legends | Bloqué | Vanguard obligatoire depuis 2024 ; Riot a indiqué ne pas prendre Linux en charge |
| Teamfight Tactics (PC) | Bloqué | Passe par le client League of Legends |
| 2XKO | Bloqué | Exige Vanguard |
| Legends of Runeterra | Retours communautaires partagés | Aucune exigence Vanguard trouvée ; non pris en charge par Riot ; régression signalée depuis octobre 2026 |

Ces états sont **documentés à partir de sources, et non testés par ce projet**. Chacun cite ses sources : lancez `tuxgate check <jeu>`.

La seule façon de jouer à un jeu protégé par Vanguard sur une machine qui tourne sous Linux est le double démarrage avec Windows. Tuxgate rend cela moins pénible ; il ne le remplace pas.

Le raisonnement complet, appuyé sur 35 sources classées par fiabilité, se trouve dans [RESEARCH.md](RESEARCH.md).

## « Détection locale » ne veut pas dire « validation »

Tuxgate indique si Secure Boot est actif, si un TPM 2.0 existe, si l'IOMMU fonctionne, etc. Ce sont des observations faites sur votre machine. Ce n'est **pas** une attestation, et aucun anti-cheat ne les reconnaît. Chaque ligne concernée le rappelle.

Chaque résultat porte l'un de ces cinq états :

| État | Signification |
|---|---|
| detected | Recherché et trouvé |
| not detected | Recherché ; absent ou désactivé |
| unverifiable | Impossible à vérifier (droits, outil manquant) |
| not applicable | Sans objet sur ce système |
| blocked (external) | Décidé par un éditeur, pas par cette machine |

« Detected » est un constat, pas un compliment : un hyperviseur détecté est une mauvaise nouvelle.

### La vue « démarrage attesté »

En octobre 2026, Epic a annoncé Easy Anti-Cheat Linux v2, qui n'accepte un système Linux que si sa chaîne de démarrage est vérifiable, et CachyOS fournit un noyau signé à cet effet. `tuxgate doctor` montre quelles propriétés de ce modèle sont observables sur votre machine. C'est une information. Ce n'est pas une validation par Epic, et cela n'a aucun effet sur Riot Vanguard.

## Installation

Tuxgate est développé pour CachyOS et Arch Linux.

```sh
git clone https://github.com/LoanPleurmeauBonnin/tuxgate.git
cd tuxgate
./packaging/arch/make-source.sh
cd packaging/arch && makepkg -si
```

Il n'existe pour l'instant ni paquet AUR ni dépôt pacman. Voir [INSTALLATION.md](INSTALLATION.md) pour le détail, les mises à jour et la désinstallation, et [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md) pour ce qui est prévu.

## Confidentialité et sécurité

- Aucune télémétrie, aucun accès réseau, aucun compte, aucun identifiant Riot lu ou stocké.
- Les rapports restent sur votre disque et sont anonymisés par défaut : chemins personnels, UUID et adresses MAC sont retirés. Le nom d'hôte, les numéros de série et les identifiants de disque ne sont jamais collectés.
- Une seule opération peut demander les droits d'administration : la sélection de l'entrée de démarrage ponctuelle lors de `tuxgate windows reboot`, sur les systèmes sans systemd-boot. La commande exacte est affichée avant, et rien ne se passe tant que vous n'avez pas saisi `reboot to windows`.

Détails : [SECURITY.md](SECURITY.md).

## Limites connues

- **Pas encore validé sur du matériel réel par les mainteneurs.** La suite de tests s'exécute sur des machines simulées ; le paquet est construit, installé, mis à jour et désinstallé par la CI dans des conteneurs Arch Linux et CachyOS. Voir [docs/TESTING.md](docs/TESTING.md).
- Aucun jeu n'a été testé. Un état peut changer à chaque mise à jour du client.
- La détection de Windows nécessite l'UEFI. En BIOS hérité, le résultat est « unverifiable ».
- `windows reboot` gère systemd-boot et `BootNext` UEFI. Si Windows n'a pas d'entrée dans le firmware et que vous n'utilisez pas systemd-boot, choisissez-le dans votre menu de démarrage.
- Seule l'architecture x86_64 est empaquetée.

## Feuille de route

- Validation sur du matériel CachyOS réel avec les quatre chargeurs d'amorçage.
- Première version étiquetée et paquets AUR `tuxgate` et `tuxgate-git`.
- Lecture des registres PCR du TPM et du journal de démarrage, à titre d'information.
- Mise à jour communautaire de la base de jeux, avec les mêmes règles de sourçage.

Dépend de Riot, et non de ce projet : toute prise en charge de Vanguard sous Linux. Si Riot l'annonce un jour, Tuxgate en documentera les exigences et les vérifiera. Il ne peut pas la créer.

## Licence

GPL-3.0-or-later. Voir [LICENSE](LICENSE).

VALORANT, League of Legends, Teamfight Tactics, Legends of Runeterra, 2XKO, Wild Rift et Riot Vanguard sont des marques de Riot Games, Inc. Elles ne sont citées ici que pour décrire la compatibilité.
