---
title: Architecture
sidebar_label: Vue d’ensemble
slug: /architecture
---

# Architecture

Cette page est la vue d’ensemble de l’assemblage du code de CityLoom. La section Architecture de la barre latérale
contiendra d’autres pages à côté d’elle. Un chemin qui commence par le dossier d’une tranche (`street/…`) est dans la
caisse de cette tranche, `crates/…/cityloom_<tranche>/src/<tranche>/`; `sync/…` est dans `crates/util/storage/src/sync/`; les modules utilitaires sont dans `crates/util/`; `lib.rs`, les gardes et `across/` sont dans `crates/editor/cityloom_editor/src/`. Quand une tranche a une caisse de modèle (voir
[Caisses de modèle](#caisses-de-modèle)), ses dossiers `model/`, `draw/` et `i18n/` sont dans
`crates/…/cityloom_<tranche>_model/src/<tranche>/`.

Les [diagrammes C4](c4.md) dessinent l’ensemble du système : son contexte, ses conteneurs, ses composants et son déploiement.

## Tranches verticales

Le code est organisé par fonctionnalité, une caisse par tranche, et non par couche (voir [Caisses](#caisses)). Le nouveau
code va dans la tranche qui possède la fonctionnalité.

| Tranche                  | Contenu                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `account/`               | La page Compte : connexions associées, lieu de conservation du travail, suppression du compte.                                                                                                                                                                                                                                                                                                                  |
| `archive/`               | L’archive de conception : exportation et importation des modifications, des règles de zone et de la présentation d’un projet, photos comprises, dans un seul fichier.                                                                                                                                                                                                                                           |
| `city/`                  | La ville : sa disposition, son stockage, sa projection sur la Terre, le document des modifications et l’importation d’un réseau.                                                                                                                                                                                                                                                                                |
| `junction/`              | L’éditeur de jonction, avec sa géométrie, son dessin en 2,5D, ses arrêts et ses feux, et sa moitié de la page de comparaison.                                                                                                                                                                                                                                                                                   |
| `map/`                   | La carte de la ville dessinée par MapLibre, le panneau Règles de zone, les vérifications du réseau, les données du rapport de revue de conception et la ville de la page À propos.                                                                                                                                                                                                                              |
| `place/`                 | L’origine d’une ville : les lieux où un projet peut être créé et leur recherche, l’index des tuiles, ainsi que l’obtention et le découpage des routes du lieu sur lequel s’ouvre un projet, des tuiles ou du serveur.                                                                                                                                                                                           |
| `presentation/`          | Le mode présentation : la présentation du projet (ses mots, ses lieux et ses photos), son stockage et son panneau sur la carte.                                                                                                                                                                                                                                                                                 |
| `presentation_street/`   | Un module d’extension de la présentation : ce que montre l’étape d’une rue.                                                                                                                                                                                                                                                                                                                                     |
| `presentation_junction/` | Un module d’extension de la présentation : ce que montre l’étape d’une jonction.                                                                                                                                                                                                                                                                                                                                |
| `presentation_screen/`   | Un module d’extension de la présentation : le plein écran de `present.html` et son usage hors ligne.                                                                                                                                                                                                                                                                                                            |
| `reporting/`             | Le module d’extension des rapports : le rapport d’examen de l’aménagement d’une carte.                                                                                                                                                                                                                                                                                                                          |
| `project/`               | Les projets : la liste de la page d’accueil, le projet dans lequel une page est ouverte (`context.rs`), les copies des aménagements partagés (`copies.rs`), le déplacement du travail d’avant les projets (`migrate.rs`) et l’obtention des routes d’une page avant qu’elle ouvre la ville (`loading.rs`).                                                                                                      |
| `restriction/`           | Les règles déclarées sur une zone de la carte.                                                                                                                                                                                                                                                                                                                                                                  |
| `share/`                 | Le partage d’un projet par un lien : le format de partage, la page de partage (créer les liens d’un projet, en ouvrir un) et ses appels au serveur.                                                                                                                                                                                                                                                             |
| `crates/util/`           | Les utilitaires pour le catalogue, les unités, les ports, la zone d’une ville et les régions métropolitaines (`area.rs`), traductions, `Said`, le cadre de la page de comparaison (`compare.rs`, `compare_view.rs`), les scénarios d’un lieu (`scenarios.rs`), le stockage d’un projet (`scoped.rs`) et les commandes désactivées d’une page en lecture seule (`locked.rs`). Ils ne dépendent d’aucune tranche. |
| `across/`                | Des tests seulement : ceux d’une tranche basse qui ont besoin d’une tranche plus haute ou de ce que `lib.rs` assemble.                                                                                                                                                                                                                                                                                          |
| `shell/`                 | Ce que partagent toutes les pages : le menu des réglages, les panneaux des détails et des notes, le changement de langue, le menu Se connecter (`session.rs`), le menu Partager de l’en-tête (`share.rs`) et la transformation de la copie d’un aménagement partagé en projet de la personne.                                                                                                                   |
| `standards/`             | Les profils de normes : des seuils locaux que les vérifications des pages de rue, de jonction et de carte, et le rapport, lisent à la place des seuils de base.                                                                                                                                                                                                                                                 |
| `standard_qc_mtq/`       | Un module d’extension de norme : la norme de conception du Québec (MTQ).                                                                                                                                                                                                                                                                                                                                        |
| `standard_qc_mtl/`       | Un module d’extension de norme : la norme de conception de Montréal.                                                                                                                                                                                                                                                                                                                                            |
| `street/`                | L’éditeur de rue, et sa moitié de la page de comparaison.                                                                                                                                                                                                                                                                                                                                                       |
| `sync/`                  | Conserve le travail d’une personne connectée sur le serveur, quand elle l’a choisi, et le fusionne entre ses appareils.                                                                                                                                                                                                                                                                                         |
| `timeline/`              | Les jalons d’un projet et leur page, `timeline.html`.                                                                                                                                                                                                                                                                                                                                                           |
| `transit/`               | Les autobus de la zone d’un projet : les données calculées pour chaque rue et jonction (lignes, fréquences, temps de parcours, arrêts), rattachées aux routes de la zone. Ainsi que le module d’extension du transport collectif : la déclaration de sa page de carte, `transit.html`, et ses textes.                                                                                                           |
| `cycling/`               | Le module d’extension du vélo : la déclaration de sa page de carte, `cycling.html`, et ses textes.                                                                                                                                                                                                                                                                                                              |

Une tranche peut utiliser le `model` d’une autre tranche, les modules ouverts à toute tranche (`city::store`,
`city::projection`, `city::edits`, `restriction::store` et
`sync::hub`) et les caisses utilitaires. Gardez privés les modèles de vue, les vues et les textes. Exposez les interfaces
dont les autres tranches ont besoin.
Les caisses utilitaires n’utilisent aucune tranche. `lib.rs` est la racine de composition : il peut utiliser toute tranche, et une page
faite de plusieurs tranches y est assemblée (voir [Pages et points d’entrée](#pages-et-points-dentrée)).

Pour ajouter une dépendance, inscrivez la tranche qui fournit la bibliothèque sous celle qui l’utilise
dans `DEPENDS` de `bazel/slices.bzl`. Donnez la raison et ajoutez la cible au `BUILD.bazel` de la tranche
qui l’utilise. La tranche qui fournit la bibliothèque doit précéder l’autre dans `ORDER` et respecter les
règles des modules d’extension. Si une tranche a besoin d’une fonction d’une tranche plus haute, définissez
un port dans la tranche inférieure et fournissez son implémentation à la racine de composition.

Par exemple, `sync::model` n’utilise aucune autre tranche, seulement les caisses utilitaires et le
`hub` de sa propre tranche; les magasins et les éditeurs l’utilisent (`Id`, `Kind`, `Change`, `Origin`, `Report`,
`mark`). La synchronisation elle-même n’utilise aucune
tranche : elle lit et écrit chaque sorte d’enregistrement par un port (`sync::source`), que la tranche qui garde ces
enregistrements implémente dans son `records.rs`; `lib.rs` réunit les sources. Les tranches de la rue, de la jonction, de la ville et de la carte utilisent
`standards::model`.

## Caisses

Chaque tranche est une caisse, `cityloom_<tranche>`, dont le code est dans `crates/…/cityloom_<tranche>/src/<tranche>/`.
Les caisses utilitaires de `crates/util/` sont accessibles à chaque tranche. `cityloom_editor`, la racine de composition, est au-dessus de
toutes : elle seule construit le module WebAssembly de l’éditeur, et elle contient `lib.rs`, les gardes, les tests de
`across/` et la version du produit. `EDITOR_CRATES`, dans `bazel/slices.bzl`, nomme ces caisses.

Les tranches ont un ordre, et une caisse ne dépend que de celles qui la précèdent : `sync`, `standards`, `standard_qc_mtq`, `standard_qc_mtl`, `shell`,
`street`, `junction`, `cycling`, `city`, `restriction`, `timeline`, `place`, `transit`, `project`, `archive`, `share`,
`account`, `map`, `presentation`, `presentation_junction`, `presentation_screen`, `presentation_street`, `reporting`.

Trois choses tiennent les frontières :

- Le compilateur refuse un cycle entre caisses et l’usage de ce qu’une autre caisse garde privé. Les modules `vm` et
  `view` d’une tranche sont privés à sa caisse; ce dont d’autres caisses ont besoin est réexporté par son nom.
- [`bazel/slices.bzl`](https://github.com/alandovskis/cityloom/blob/main/bazel/slices.bzl) traduit
  `DEPENDS` en règles de visibilité des cibles. Bazel refuse une dépendance interdite à l’analyse,
  même pour un test. Parmi les bibliothèques de l’éditeur, une caisse de modèle ne peut utiliser que des modèles.
- [`layer_guard.rs`](https://github.com/alandovskis/cityloom/blob/main/crates/editor/cityloom_editor/src/layer_guard.rs)
  vérifie les couches dans chaque tranche. La visibilité de Bazel s’applique aux paquets. La visibilité
  de Rust et la revue de code déterminent les éléments utilisables dans une bibliothèque accessible.

Un test d’une caisse plus haute peut avoir besoin de ce qu’une tranche garde privé. Chaque tranche a donc une
bibliothèque `testing`, construite avec la fonctionnalité `testing`, qui rend visibles son `vm`, sa `view` et ses aides de
test. Seuls les tests et les autres bibliothèques `testing` peuvent en dépendre : les règles des caisses la refusent dans
ce qui est livré. [Tester la caisse d’une tranche](../testing/index.md#tester-la-caisse-dune-tranche) dit où se trouvent ces tests.

Les dépendances entre les caisses des tranches, nommées ici sans `cityloom_` (une flèche se lit « dépend de »). Celle qui
découle d’autres dépendances n’est pas tracée, et chacune peut aussi dépendre des caisses utilitaires :

```mermaid
flowchart LR
  standards --> sync
  standard_qc_mtq --> standards
  standard_qc_mtl --> standards
  shell --> sync
  street --> shell
  street --> standards
  junction --> street
  city --> junction
  restriction --> city
  presentation --> project
  presentation_street --> presentation
  presentation_junction --> presentation
  presentation_screen --> presentation
  place --> city
  transit --> city
  timeline --> restriction
  project --> place
  project --> timeline
  archive --> project
  share --> archive
  account --> archive
  map --> project
  reporting --> map
```

### Caisses de modèle

Le serveur construit le rapport de revue de conception : ce que le rapport lit se compile donc sans navigateur. Une
tranche dont il a besoin est divisée en deux : `cityloom_<tranche>_model` contient son modèle, ses textes et ses
fonctions de dessin pures, et `cityloom_<tranche>` son modèle de vue et ses vues, qui réexporte les modules de la caisse
de modèle sous les mêmes chemins. `standards`, `street`, `junction`, `city`, `restriction`,
`map` et `reporting` en ont une. Une caisse de modèle ne nomme ni Leptos, ni `web_sys`, ni aucune autre crate du
navigateur (`bazel/slices.bzl` refuse la dépendance) et ne dépend de la caisse de vues d’aucune tranche. Son dossier
`draw/` contient les fonctions de dessin : elles utilisent le modèle et les caisses utilitaires, et le modèle ne les utilise pas.
`cityloom_reporting_model` construit un rapport à partir des documents qu’un navigateur garde
(`reporting/from_documents.rs`); un test le tient égal au rapport que donne la carte.

Dans `crates/util/storage/`, la cible `model` fournit `cityloom_storage_model` et la cible `web` réexporte ses modules de synchronisation dans `cityloom_storage::sync`. Les cibles `store` et `server` compilent le stockage Postgres pour le serveur et le travailleur.

### Modules d’extension

Un module d’extension est une fonctionnalité que le noyau n’a pas à connaître par son nom. Chacun implémente le trait `Plugin`
(de `cityloom_plugin` : son identifiant, sa sorte et ses textes). C’est la compilation qui les
énumère : `bazel/registry.bzl` écrit la caisse `cityloom_registry` d’après `PLUGINS` et `PLUGIN_PLACES` de
`bazel/slices.bzl`, de sorte qu’un nouveau module n’exige aucune liste dans `cityloom_editor`, et l’éditeur reste un seul
module WebAssembly. L’éditeur les lit au moyen d’un
`PluginRegistry`, qui les garde dans l’ordre et refuse un deuxième module d’extension du même identifiant.

Chaque type de module d’extension a son contrat dans sa propre bibliothèque, dans `crates/editor/plugins/`. Un module
d’extension de page (`PagePlugin`, de `cityloom_page_plugin`) a une page : un fichier de `web/`. Un module d’extension de
carte (`MapPlugin`, de `cityloom_map_plugin`) déclare une page, ses objectifs, ses vérifications, son titre et la présence
de la section « Est-ce que ça fonctionne? ». Il exécute ses vérifications sur l’index commun du réseau. Le registre associe
chaque module de déplacement à son module de carte. La page des rues (`map.html`) utilise `cityloom_street_map`, celle du
transport collectif `cityloom_transit_map` et celle du vélo `cityloom_cycling_map`. La carte et le rapport du serveur exécutent
les trois séries de vérifications dans le même ordre. Chaque page affiche les vérifications de son module.
`cityloom_editor` énumère les modules de page, que seuls les tests lisent.

Il y a quatre sortes de modules :

| Sorte       | Modules                                                               | Peut dépendre de                                             |
| ----------- | --------------------------------------------------------------------- | ------------------------------------------------------------ |
| Déplacement | `street` et `junction` (**streets**, rues), `transit`, `cycling`      | le noyau et les modules de sa propre catégorie               |
| Sortie      | `presentation`, `reporting`                                           | le noyau et tout module de déplacement                       |
| Extension   | `presentation_street`, `presentation_junction`, `presentation_screen` | ce dont son hôte peut dépendre, et son hôte, la présentation |
| Norme       | `standard_qc_mtq`, `standard_qc_mtl`                                  | le noyau                                                     |

`bazel/slices.bzl` tient les règles. Seul `cityloom_editor` dépend d’un module de norme, d’une extension, son hôte compris, ou d’un module de
sortie (à part ses extensions), et une caisse qui n’est pas un module d’extension, le noyau, ne dépend d’aucun. Le noyau
ne respecte pas encore cette dernière règle pour les modules de déplacement : `CORE_STILL_USES` énumère les paires qui
restent à retirer, et cette liste ne fait que diminuer.

Le noyau joint un module de sortie par des ports qu’il déclare et par ce que `cityloom_editor` lui remet : la carte prête
au rapport ce qu’elle a calculé (`map::model::report_input`) et affiche le panneau de la présentation par
`PresentationPanel`; un projet, ses copies et ses archives emportent une présentation par
`project::model::TravellingDocument`. La présentation a deux ports à elle, que ses extensions implémentent : l’étape
(`presentation::step::StepKind` : ce que montre une sorte de lieu) et le format (`presentation::format::Format` : la façon
dont la présentation est livrée).

Un module de norme est une norme de conception : un `standards::shipped::Shipped` avec les valeurs qu’elle établit à la
place des valeurs intégrées, chacune avec l’endroit où elle a été vérifiée, les provinces où un nouveau projet commence
avec elle, et son nom. La tranche `standards` n’en contient aucune : `cityloom_editor` les enregistre au chargement du
module. Les valeurs intégrées ne sont pas une norme et restent dans la tranche.

## Couches dans une tranche

Une tranche contient, selon ses besoins, ces couches :

- Le modèle : les règles d’édition et les calculs purs sur le domaine, sans Leptos et sans texte. Dans les tranches de
  la rue et de la jonction, il n’a aucun DOM, aucun signal et aucune entrée-sortie. Une modification renvoie un `bool`,
  et un refus en donne la raison.
- Le modèle de vue : il expose des accesseurs réactifs prêts à présenter et reçoit des commandes. Il n’atteint le
  navigateur que par les [ports](#ports).
- Les vues : des vues Leptos qui se lient à un modèle de vue et lui transmettent les événements. Elles ne décident de
  rien.

Dans les trois plus grandes tranches, `street/`, `junction/` et `map/`, chaque couche est un dossier : `model/`, `vm/`
et `view/`. Seuls `mod.rs` (les points d’entrée), `i18n/` et `CLAUDE.md` restent à la racine de la tranche;
`layout_guard.rs` échoue sinon. Dans les tranches de la rue et de la jonction, `vm/` contient aussi les mots destinés à
un lecteur d’écran (`text.rs`), les machines à états du clavier (`keys.rs`) et la poignée que prennent les vues
(`watch.rs`); dans la tranche de la carte, il contient les modèles de vue secondaires, la caméra, le rapport et ce qui
est construit pour la carte. `view/` contient les vues Leptos, le dessin SVG et les tests des composants
(`view/tests.rs`).

[`layer_guard.rs`](https://github.com/alandovskis/cityloom/blob/main/crates/editor/cityloom_editor/src/layer_guard.rs) tient aussi les couches. Dans `street/`, `junction/` et `map/`, le modèle n’utilise ni le
modèle de vue ni les vues de sa tranche, le modèle de vue n’utilise pas les vues, et aucun des deux ne prend la tranche
entière. Dans toute tranche, le modèle (`model.rs`, `model/`) ne nomme ni Leptos ni les crates du navigateur
(`web_sys`, `js_sys`, `gloo`, `wasm_bindgen` et leurs familles). Le modèle de vue (`vm.rs`, `vm/`) ne nomme ni les
crates du navigateur, même par Leptos, ni `document()` et `window()` de Leptos. Le tableau `EXCEPTIONS` de la garde
laisse passer un manquement, avec sa raison.

Les autres tranches gardent leurs fichiers côte à côte à leur racine : `model.rs`, `vm.rs`, `view.rs`, `text.rs`,
`tests.rs` et `i18n/`, selon leurs besoins. Le shell garde son `vm.rs`, ses vues Leptos et `tests.rs` côte à côte.

Le dessin est produit par des fonctions pures qui renvoient des chaînes SVG, placées avec `inner_html`
(`street/draw/iso/`, `junction/draw/iso/`, et `map/view/svg.rs` pour la seule ville de la page À propos). La logique du
pointeur et du clavier est faite de machines à états pures et testées. La page Carte fait exception : elle dessine avec
MapLibre, sans SVG.

## Pages et points d’entrée

Chaque page de `web/` a un script qui charge le module de l’éditeur et appelle son point d’entrée :

| Page                | Script        | Point d’entrée                                                                                   |
| ------------------- | ------------- | ------------------------------------------------------------------------------------------------ |
| `index.html`        | `home.js`     | `mount_projects` (`lib.rs`) : les projets de la personne.                                        |
| `about.html`        | `about.js`    | `mount_about` (`lib.rs`), puis `prepare_city` et `mount_city` : À propos de CityLoom.            |
| `map.html`          | `map.js`      | `mount_map` (`lib.rs`).                                                                          |
| `street.html`       | `app.js`      | `open_street` (`lib.rs`), `mount_street_page` (`street/mod.rs`) et `mount_standards` (`lib.rs`). |
| `intersection.html` | `junction.js` | `enter_junction`, `open_junction` (`lib.rs`) et `mount_page` (`junction/mod.rs`).                |
| `account.html`      | `account.js`  | `mount_account` (`lib.rs`).                                                                      |
| `timeline.html`     | `timeline.js` | `mount_timeline` (`lib.rs`) : les jalons d’un projet.                                            |
| `share.html`        | `share.js`    | `mount_share` (`lib.rs`) : les liens de partage d’un projet, ou un lien de partage qu’on ouvre.  |
| `compare.html`      | `compare.js`  | `mount_compare` (`lib.rs`) : deux conceptions d’une même rue ou jonction.                        |
| `present.html`      | `present.js`  | `prepare_present`, puis `mount_present` (`lib.rs`) : la présentation du projet, en plein écran.  |

`credits.html` ne charge aucun module. Chaque script, sauf `present.js` (la présentation n’a pas de barre supérieure), monte ensuite le shell (`mount_shell`). Sa cible est un
`shell::Target`, que mettent en œuvre `StreetVm`, `JunctionVm` et `MapVm`; la page À propos lui donne le `MapVm` de sa
ville. Les pages d’accueil, de la chronologie, du partage et Compte, et une jonction qui ne peut pas être dessinée, lui
donnent un `shell::Bare`; la page de comparaison lui donne un `CompareTarget` qui en enveloppe un. Les pages qui ouvrent la
ville (`about.js`, `map.js`, `app.js`, `junction.js`, `compare.js` et `present.js`) appellent `prepare_city` (`lib.rs`, qui exécute `project/loading.rs`; `present.js` appelle `prepare_present`, dans `lib.rs`, qui fait de même dans la langue de la présentation) avant de
l’ouvrir : cette fonction obtient les routes de la zone où la personne travaille, à moins qu’elles ne soient déjà
conservées.

`lib.rs` est la racine de composition, où les tranches peuvent se rencontrer. La page d’accueil est
`project::mount_list`, à qui l’on remet `share::links::ProjectShares` de la tranche du partage comme
`project::model::ProjectLinks`, pour que les liens de partage d’un projet prennent fin avant lui. La page À propos
exécute `project::migrate::move_legacy_work`, puis `map::mount_about`; ainsi, la tranche des projets n’utilise la page
d’aucune autre tranche. Les pages de la chronologie, du partage et de
comparaison y sont aussi assemblées, et `i18n_for` y inscrit les messages de chaque tranche.

Une page qui n’est dans aucun projet et qui synchronise exécute d’abord `project::migrate::move_legacy_work`, qui
déplace le travail d’avant les projets dans le premier projet : la page d’accueil (par `ProjectsVm::new_with`), la page
À propos, la page Compte (`lib.rs`, `mount_account`) et la page de partage quand elle ouvre un lien.

Une page d’un projet s’ouvre dans celui-ci (`project::context::open_page`) : le projet que son adresse nomme avec
`?project=<id>`, sinon celui ouvert en dernier. S’il n’y en a aucun, la page va à `index.html?missing=1`. Les liens
vers les pages d’un projet portent `project=<id>` (`cityloom_util_ports_model::project_id::link`).

Un projet s’ouvre en lecture seule quand son adresse contient `&view=1`, ou quand c’est la copie d’un aménagement
partagé (`project::context::read_only`). Le stockage de la page refuse alors toute écriture de l’aménagement
(`ScopedStorage::only_to_read`, que signale `Storage::read_only`), le `read_only()` de chaque modèle de vue refuse les
modifications, et la barre du haut du shell l’indique. Les liens entre les pages d’un projet gardent `view=1`.

La page de comparaison, `compare.html?street=<edge>` ou `compare.html?junction=<node>`, s’ouvre par le lien Comparer du
panneau des scénarios d’une rue ou d’une jonction. Elle montre côte à côte deux conceptions du lieu (la référence ou un
scénario), avec ce qui diffère dans la seconde. Elle est en lecture seule : `mount_compare` ne fait que consulter le
projet (`project::context::peek`) et n’écrit rien. La tranche de la rue ou de la jonction dessine sa moitié
(`mount_compare_street`, `mount_compare_junction`) dans le cadre de `crates/util/cityloom_util_design/src/compare_view.rs`.

La page de partage, `share.html?project=<id>`, crée les liens de partage d’un projet : la tranche `share/` compose un
instantané du projet et l’envoie à `/api/share` sur le serveur. Un lien, `share.html#<token>`, ouvre un aménagement
partagé : la page récupère l’instantané, le conserve comme une copie (`project::copies`) qui n’est jamais synchronisée
et n’est pas un projet de la personne, et ouvre sa carte en lecture seule. `share.html?present=1#<token>` ouvre plutôt la présentation de la copie
(`present.html`), quand l’instantané en contient une. [Partager un aménagement](../../user-guide/sharing.md)
indique ce qui est conservé, pour qui et pendant combien de temps.

## Ports

Un modèle de vue n’atteint le navigateur que par des ports. Ce sont les champs de `Ports`, dans `crates/util/cityloom_util_ports_model/src/ports.rs` :

- `Navigator` : ouvre une autre page du site.
- `PdfWriter` : écrit la revue de conception en PDF.
- `Downloads` : donne à une personne un fichier à garder.
- `Fetcher` : demande quelque chose à un serveur (HTTP).
- `Announcer` : dit quelque chose à une personne qui ne voit pas la page.
- `Storage` : conserve des chaînes d’une visite à l’autre.
- `Scheduler` : exécute quelque chose après un délai.
- `Mapper` : la carte sur laquelle la page montre la ville.
- `Page` : la page elle-même : son adresse, la langue du navigateur, le presse-papiers.
- `Account` : le compte de la personne sur le serveur.
- `WorkSync` : le travail de la personne sur le serveur.
- `ArchiveFiles` : une archive de conception remise sous forme de fichier, et un fichier choisi.
- `ShareApi` : les aménagements partagés du serveur (`/api/share`).

`crates/util/cityloom_util_ports_model/src/ports.rs` contient aussi leurs doublures, et `test_ports()` et `test_ports_with_time()` en donnent un ensemble :
c’est ainsi que les modèles de vue sont testés en natif, sans navigateur. `crates/util/cityloom_util_browser/src/platform.rs` en est le côté
navigateur : `browser_ports()` et `browser_ports_in(project)`, dont le stockage est celui du projet.

## Traduction

Le modèle ne contient jamais de texte. Il exprime les choses par des données `Said` (une clé de message et des
arguments) que la langue courante met en mots; un historique suit donc un changement de langue. Chaque tranche qui
possède des messages a `i18n/en.ftl` et `i18n/fr.ftl` (Fluent), et un test échoue quand les deux diffèrent. Les termes
français sont dans `Documentation/glossary-fr-ca.md`.

## Modules WebAssembly

Le navigateur exécute deux modules WebAssembly, tous deux pilotés par `wasm-bindgen` :

- l’éditeur, `cityloom_editor`, que charge chaque page sauf `credits.html`;
- le générateur de PDF, `cityloom_report_pdf`, chargé seulement la première fois qu’un rapport est demandé, pour que sa
  lourde dépendance (krilla) reste hors du module de l’éditeur. L’éditeur lui remet le rapport sous forme de données
  simples (`cityloom_report`).

Le réseau de rues d’une ville préparée l’est à l’avance, et non dans le navigateur : `cityloom_streetmodel_builder` importe une
seule fois toute la région métropolitaine et découpe le réseau (`cityloom_streetsmodel`) en tuiles JSON que l’éditeur
télécharge et dans lesquelles il découpe un lieu. Les rues d’une autre ville sont importées par le serveur à la première
demande, avec le même importateur. L’importateur a son propre lecteur de fichiers et ses propres règles pour les voies et
pour la rencontre des rues. Il est derrière la fonctionnalité `import` de `cityloom_streetmodel_builder`, que le serveur
utilise, et n’atteint jamais le navigateur. Le serveur, `cityloom_api`, et le travailleur, `cityloom_worker`, ne sont pas construits en WebAssembly; ce qu’ils partagent, la base de données, ses migrations, le chiffrement et les règles sur ce qui est conservé, est dans `cityloom_storage`.
Les données cyclables ont deux caisses à elles, dans `crates/cycling/` : `cityloom_cyclemodel` et `cityloom_cyclemodel_builder`, toutes deux vides pour
l’instant.
Les données de transport en commun ont deux caisses à elles, dans `crates/transit/` : `cityloom_transitmodel` (les flux
et leurs versions tels qu’ils sont conservés, le réseau de transport en commun lu d’un flux, les trajets d’autobus que cartographie OpenStreetMap, les trajets utilisés pour les vérifications du réseau et les fréquences affichées sur la carte) et
`cityloom_transitmodel_builder` (qui va chercher les flux et transforme aussi un flux GTFS en ce réseau). Après avoir récupéré les flux, le passage
hebdomadaire du travailleur charge chaque réseau, son horaire d’autobus, dans
[les tables de l’horaire de transport en commun](./data-model-server.md#les-flux-de-transport-en-commun).
[Organisation du dépôt](../project-layout.md#les-caisses) énumère toutes les caisses.

Comment les caisses dépendent les unes des autres, hors de leurs tests (une flèche se lit « dépend de ») :

```mermaid
flowchart LR
  subgraph browser [Dans le navigateur]
    editor[cityloom_editor]
    slices["les 17 caisses des tranches"]
    shared[crates/util]
    plugin[cityloom_plugin]
    registry[cityloom_registry]
    pageplugin[cityloom_page_plugin]
    mapplugin[cityloom_map_plugin]
    i18n[cityloom_i18n]
    pdf[cityloom_report_pdf]
  end
  ui[cityloom_ui]
  report[cityloom_report]
  model[cityloom_streetsmodel]
  builder[cityloom_streetmodel_builder]
  server[cityloom_api]
  worker[cityloom_worker]
  store[cityloom_storage]
  transit[cityloom_transitmodel]
  fetcher[cityloom_transitmodel_builder]
  cycle[cityloom_cyclemodel]
  cyclebuilder[cityloom_cyclemodel_builder]
  editor --> slices
  editor --> shared
  editor --> model
  slices --> shared
  slices --> ui
  slices --> model
  slices --> transit
  slices --> report
  editor --> plugin
  slices --> plugin
  shared --> plugin
  shared --> i18n
  i18n --> plugin
  editor --> mapplugin
  editor --> pageplugin
  slices --> mapplugin
  slices --> pageplugin
  editor --> registry
  registry --> slices
  registry --> mapplugin
  mapplugin --> plugin
  pageplugin --> plugin
  shared --> model
  shared --> report

  pdf --> report
  builder -. fonctionnalité import .-> model
  server -- fonctionnalité import --> builder
  server --> model
  server --> store
  worker --> store
  transit --> model
  fetcher --> transit
  cyclebuilder --> cycle
  store --> transit
  store --> fetcher
  store -- fonctionnalité import --> builder
  worker --> transit
  worker --> fetcher
```

La carte des rues (`street/model/map.rs`) transforme le réseau en rues et en connexions. La ville fournit les règles
de jonction dans `city/import.rs`. Une rencontre de trois à cinq branches devient une jonction si l’éditeur peut la dessiner.

## Comptes et serveur

On peut se connecter avec OpenStreetMap, Google, Microsoft ou Apple (OpenID Connect, code d’autorisation avec PKCE).
Une identité est le fournisseur et son sujet; un courriel ne sert jamais à trouver un compte ni à en joindre deux. Les
fournisseurs s’associent à la main, depuis la page Compte.

Tout ce que le serveur conserve sur une personne est chiffré : chaque champ est scellé avec AES-256-GCM sous une clé
propre à cette personne, elle-même scellée sous une clé maîtresse que détient l’environnement du serveur, et liée à sa
table, à sa colonne et à sa ligne. Les identités se retrouvent par un HMAC du fournisseur et du sujet. La suppression
d’un compte en retire aussitôt les lignes; les copies dans les sauvegardes disparaissent à l’expiration de celles-ci.
Sans connexion, le site fonctionne exactement comme avant, et il fonctionne encore quand le volet des comptes du
serveur est indisponible.

Le serveur conserve aussi les aménagements partagés à `/api/share` : l’instantané qu’ouvre un lien de partage, conservé
90 jours, comme l’explique [Partager un aménagement](../../user-guide/sharing.md).

Il fournit aussi les rues d’un lieu à `/api/area`, que n’importe qui peut demander sans se connecter : la première
demande importe les chemins et conserve le lieu, et rien de la personne qui fait la demande n’est conservé ni, quand la
demande réussit, journalisé.

À `/api/transit`, il fournit à n’importe qui les renseignements sur le transport en commun que le travailleur a calculés
pour les rues d’une tuile de métropole ou d’un tel lieu. Une position n’est jamais journalisée.

## Modifications dans le nuage

Une personne qui a choisi « Stocker mon travail sur le serveur » voit le travail de chacun de ses projets conservé sous
son compte : les projets eux-mêmes, leurs modifications de rues et de jonctions, leurs règles de zone, leur
présentation et ses photos, leur zone choisie et leurs jalons. Chaque appareil sur lequel elle se connecte les reçoit. Le stockage du navigateur reste la
copie de travail : les éditeurs fonctionnent hors ligne et rattrapent leur retard au retour du réseau. Chaque lieu est
un enregistrement dont la révision vient du compteur du compte; un appareil demande ce qui dépasse la dernière révision
qu’il a vue et envoie ce qu’il a modifié. Quand deux appareils ont modifié le même lieu, la modification la plus
récente l’emporte sur les deux, et l’appareil dont la modification a perdu le dit. Une rue ou une jonction n’y perd
rien : le serveur rend une modification faite sans avoir vu la sienne, et l’appareil fusionne les deux
(`city/merge.rs`). Ce qu’un seul des deux a modifié est pris de lui, et quand les deux ont modifié le même aménagement,
la version qui a perdu est conservée comme scénario du lieu. Deux onglets d’un même navigateur font de même : une page
enregistre par rapport à l’aménagement qu’elle a ouvert (`CityStore::write_street_over`) et montre ce qu’un autre onglet
enregistre. Le contenu des enregistrements est
chiffré comme tout ce que le serveur conserve, lié à son genre, à sa clé et à son compte; les clés des lieux
(identifiants OpenStreetMap), les identifiants de règles, de projets et de photos et l’heure des modifications ne le sont pas, parce que le
serveur les compare et les trie. Cesser le stockage supprime la copie sur le serveur et garde celle du navigateur;
supprimer le compte supprime aussi la copie sur le serveur. Les préférences (thème, langue, panneaux) restent propres à
chaque appareil.

## JavaScript

La logique appartient à Rust. Les scripts de page dans `web/` (`home.js`, `about.js`, `map.js`, `app.js` pour la page de
la rue, `junction.js`, `account.js`, `timeline.js`, `share.js`, `compare.js` et `present.js`) servent au démarrage : ils chargent le
module, appellent `mount_*` et montent le shell. Les scripts de la rue, de la jonction et de la comparaison préparent
aussi les motifs de hachures; ceux de la rue et de la jonction enregistrent les modifications de la page à `pagehide`,
et `map.js` crée la carte (`present.js`, les deux cartes de la présentation). `boot.js` affiche un avis quand le module d’une page ne peut pas être chargé ou démarré,
`city.js` lit pour quel lieu une page a été ouverte, et `report.js` charge le générateur de PDF. La seule exception à la
règle est `web/mapcanvas.js`, l’adaptateur qui possède la carte MapLibre; `web/sw.js`, le service worker hors ligne,
en est une seconde, et ne fait que répondre aux requêtes à partir des caches que le module remplit
([Sans connexion](runtime.md#sans-connexion)).

## Modèle de données

[Modèle de données : les projets et ce que garde le navigateur](data-model-projects.md) dit de quoi un projet est fait
et ce que contient chaque clé du stockage du navigateur, comment les modifications sont conservées, ce que porte
l’archive de conception et comment le travail d’avant les projets a été déplacé dans le premier projet.
