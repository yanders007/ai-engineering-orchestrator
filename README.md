# AI Engineering Orchestrator

> **État du document : spécification consolidée — implémentation non fournie.**
>
> Ce README rassemble exclusivement les décisions et exigences présentes dans l'historique de conception disponible. Il distingue les choix d'architecture retenus pour guider le produit des éléments qui ne sont pas encore documentés par du code. Il ne prétend pas qu'une fonctionnalité, un schéma de base de données, un script ou une règle de sécurité a déjà été implémenté lorsque cela n'est pas vérifiable.

## Sommaire

- [Présentation](#présentation)
- [État du projet et niveau de preuve](#état-du-projet-et-niveau-de-preuve)
- [PRD — Product Requirements](#prd--product-requirements)
- [Expérience du graphe](#expérience-du-graphe)
- [Architecture cible](#architecture-cible)
- [Stack Overview](#stack-overview)
- [Sécurité et Threat Model](#sécurité-et-threat-model)
- [Architecture essentielle — MVP](#architecture-essentielle--mvp)
- [Setup Guide](#setup-guide)
- [Configuration d'environnement](#configuration-denvironnement)
- [Schéma de données](#schéma-de-données)
- [Agent & Contributor Rules](#agent--contributor-rules)
- [`.env.example`](#envexample)
- [`.gitignore`](#gitignore)
- [Éléments restant à spécifier](#éléments-restant-à-spécifier)

---

## Présentation

AI Engineering Orchestrator est un projet de plateforme d'orchestration d'agents IA destinée en priorité à l'ingénierie logicielle.

L'objectif est de permettre à un utilisateur de décrire un projet, puis de laisser la plateforme organiser le travail d'une équipe d'agents IA : décomposer le projet en tâches, choisir des agents compatibles, leur attribuer des missions, suivre leur progression et contrôler l'intégration des résultats.

Le produit ne doit pas être un simple agrégateur de modèles ou une interface de chat multi-modèles. Sa responsabilité centrale est la **gestion du travail collectif des agents**.

Principe directeur :

> L'utilisateur gère son projet ; la plateforme organise et supervise les agents qui travaillent dessus.

Le graphe de tâches inspiré d'Obsidian constitue le centre de l'expérience produit. Il représente les éléments du projet, leurs relations, leurs dépendances et leur état d'avancement.

## État du projet et niveau de preuve

Les éléments ci-dessous sont classés selon ce qui est effectivement établi dans l'historique :

| Élément | État documenté |
|---|---|
| Objectif du produit | Défini |
| Orchestration multi-agents | Définie comme objectif central |
| Graphe de tâches de type Obsidian | Validé fonctionnellement et visuellement |
| Couleurs des statuts | Validées |
| Conservation des tâches terminées | Décision retenue : conserver et marquer `Completed` |
| Architecture hybride interne/externe | Décision d'architecture retenue |
| Stack Tauri / React / Python / PostgreSQL | Stack choisie comme base de conception |
| Code source de cette plateforme | Non fourni dans l'historique disponible |
| Scripts de setup et de lancement | Non documentés |
| Schéma SQL réel | Non documenté |
| Variables d'environnement requises par le code | Non vérifiables sans code |
| Tests et résultats d'exécution | Non documentés |

Les noms de modules et composants de ce document décrivent l'architecture cible du produit. Ils ne doivent pas être interprétés comme la preuve que ces modules existent déjà dans un dépôt.

---

## PRD — Product Requirements

### 1. Problème

Un développeur qui utilise plusieurs agents IA doit généralement :

- choisir manuellement l'agent adapté à chaque tâche ;
- transmettre le contexte du projet à différents agents ;
- répartir et suivre les missions ;
- récupérer les livrables ;
- gérer les dépendances et les conflits de modifications ;
- vérifier que les résultats individuels fonctionnent ensemble.

La plateforme vise à centraliser cette coordination et à réduire le travail manuel de supervision.

### 2. Objectifs produit

1. Connecter plusieurs agents IA au moyen d'adaptateurs.
2. Décomposer une demande de projet en tâches structurées.
3. Représenter les tâches et leurs dépendances dans un graphe interactif.
4. Affecter les tâches aux agents selon leurs capacités et leur disponibilité.
5. Permettre l'exécution parallèle des tâches indépendantes.
6. Suivre les états et les résultats des agents.
7. contrôler les résultats avant leur intégration au projet.
8. Donner à l'utilisateur une lecture de la taille, de la charge et de la complexité du projet.

### 3. Utilisateurs et user stories

Les user stories suivantes sont des exigences de conception, et non des fonctionnalités dont l'implémentation est attestée.

**En tant que développeur :**

- Je veux décrire mon projet afin que la plateforme puisse en analyser le périmètre.
- Je veux voir les tâches sous forme de graphe afin de comprendre la structure du projet.
- Je veux identifier les dépendances afin de savoir quelles tâches peuvent être exécutées en parallèle.
- Je veux voir quel agent est responsable de chaque tâche.
- Je veux suivre l'avancement sans devoir interroger chaque agent séparément.
- Je veux consulter les tâches terminées afin de conserver une trace du travail réalisé.
- Je veux pouvoir examiner les résultats avant leur intégration.
- Je veux comprendre la taille et la complexité de mon projet.

**En tant qu'administrateur du projet :**

- Je veux connecter des agents compatibles par les interfaces qu'ils exposent.
- Je veux connaître les capacités des agents afin de permettre une attribution pertinente.
- Je veux pouvoir superviser, interrompre ou réorganiser le travail.
- Je veux conserver un contrôle humain sur les validations importantes.

**En tant qu'agent :**

- Je veux recevoir une tâche clairement définie, avec ses critères d'acceptation et le contexte nécessaire.
- Je veux accéder aux ressources utiles à ma mission.
- Je veux signaler ma progression et soumettre un résultat.
- Je veux signaler un blocage plutôt que déclarer une tâche terminée à tort.

### 4. Critères d'acceptation fonctionnels

Les critères suivants traduisent les décisions de conception validées :

- Une demande de projet peut être décomposée en éléments et tâches liés.
- Le graphe représente les relations et les dépendances entre les éléments.
- Une tâche possède un état visible.
- Une tâche terminée reste conservée dans l'historique ; elle n'est pas supprimée.
- Une tâche ne devient verte qu'après validation de son résultat, pas sur la seule déclaration de l'agent.
- Les agents reçoivent les tâches qui leur sont attribuées et le contexte nécessaire.
- Les tâches indépendantes peuvent être exécutées en parallèle.
- Une tâche dépendante ne doit pas être considérée comme prête tant que ses prérequis ne sont pas satisfaits.
- Les résultats sont contrôlés avant leur intégration.
- L'utilisateur conserve la possibilité de superviser le processus.

### 5. Indicateurs de compréhension du projet

La plateforme doit pouvoir présenter, lorsque les données nécessaires sont disponibles :

- le nombre de tâches ;
- la profondeur des dépendances ;
- le chemin critique ;
- la charge par agent ;
- le nombre de tâches bloquées ;
- la complexité d'intégration ;
- une estimation de l'effort.

La taille et la complexité ne doivent pas être confondues. Un grand nombre de tâches indépendantes peut être plus simple à coordonner qu'un petit nombre de tâches fortement interdépendantes.

Aucune formule de calcul ou pondération de ces indicateurs n'a encore été définie.

---

## Expérience du graphe

### 1. Rôle

Le graphe est le centre de l'expérience de supervision. Il ne sert pas uniquement à afficher une liste de tâches : il représente la structure du projet et les relations entre ses éléments.

### 2. Types de nœuds prévus

- **Project nodes** : projet et grandes parties du projet.
- **Task nodes** : unités de travail à réaliser.
- **Agent nodes** : agents responsables ou contributeurs.
- **Resource nodes** : fichiers, spécifications, API et livrables liés au travail.

Les connexions représentent les relations et dépendances entre ces éléments.

### 3. États et couleurs validés

| Couleur | État | Signification |
|---|---|---|
| Vert | `Completed` | Tâche terminée et validée |
| Orange | `In Progress` | Un agent travaille sur la tâche |
| Rouge | `Blocked` | La tâche est bloquée et nécessite une résolution |
| Gris | En attente / non commencée | La tâche n'a pas commencé ou attend ses prérequis |

La règle explicite validée est : **vert pour terminé, orange pour en cours, rouge pour bloqué**. Le gris est réservé aux tâches qui ne sont pas dans l'un de ces trois états.

Une tâche terminée ne doit pas être supprimée du graphe. Elle passe à l'état `Completed` et reste consultable. L'interface pourra proposer de masquer les tâches terminées sans effacer leur historique.

### 4. Direction visuelle

- fond noir profond ;
- particules et nœuds principalement blancs ou gris ;
- connexions fines ;
- couleurs de statut limitées et cohérentes ;
- esthétique technique et minimaliste inspirée d'Obsidian ;
- animations discrètes ;
- typographie lisible.

### 5. Interactions prévues

- zoom avant et arrière ;
- déplacement de la vue ;
- sélection d'un nœud ;
- affichage des détails d'une tâche ;
- filtrage par agent, état ou module ;
- affichage ou masquage des tâches terminées ;
- consultation des dépendances ;
- accès à l'historique, aux fichiers et aux résultats liés à une tâche.

Le graphe doit éviter de repositionner continuellement les éléments pendant que l'utilisateur le consulte. La stratégie précise de disposition automatique reste à définir.

---

## Architecture cible

### 1. Principe général

L'architecture retenue est **hybride** :

1. un environnement d'exécution interne contrôlé par la plateforme ;
2. des connecteurs vers des agents et environnements externes compatibles.

La plateforme ne doit pas dépendre d'un seul fournisseur. Elle doit pouvoir intégrer de nouveaux agents au moyen d'adaptateurs, sans réécrire le moteur d'orchestration.

Cette compatibilité reste conditionnée aux interfaces réellement exposées par chaque outil. Une application propriétaire qui ne fournit aucune interface exploitable ne doit pas être déclarée compatible artificiellement.

### 2. Modules fonctionnels

| Module | Responsabilité cible |
|---|---|
| Command Center | Vue globale des projets et de l'activité |
| Graph Workspace | Graphe interactif des tâches et dépendances |
| Agent Manager | Connexion, configuration et supervision des agents |
| Orchestration Engine | Décomposition, planification et distribution des tâches |
| Execution Environments | Espaces d'exécution isolés |
| Integration Engine | Vérification, fusion et intégration des résultats |
| Project Intelligence | Indicateurs de charge, de progression et de complexité |
| Settings & Integrations | Fournisseurs, connecteurs, paramètres et permissions |

### 3. Cycle d'orchestration cible

1. L'utilisateur décrit son projet.
2. L'Orchestrator analyse la demande et identifie les livrables.
3. Le système crée les nœuds et les dépendances du graphe.
4. Le système identifie les agents compatibles avec les tâches.
5. Les tâches prêtes sont attribuées aux agents.
6. Les agents travaillent dans des environnements isolés lorsque leurs missions impliquent des modifications.
7. Les agents transmettent leur progression et leurs résultats.
8. Les résultats sont vérifiés selon les critères d'acceptation.
9. Les tâches validées passent à `Completed`.
10. Les tâches dépendantes deviennent éligibles lorsque leurs prérequis sont satisfaits.
11. Les résultats validés sont intégrés au projet.

Un agent peut déclarer son travail terminé, mais il ne peut pas s'auto-attribuer la validation finale. La validation est une responsabilité distincte.

### 4. Adaptateurs d'agents

Les familles d'intégration envisagées sont :

- API natives des fournisseurs ;
- CLI pour les agents exécutables en ligne de commande ;
- MCP pour les outils et échanges de contexte ;
- extensions ou intégrations IDE lorsqu'elles sont disponibles ;
- adaptateurs spécifiques pour les environnements qui proposent une interface d'intégration exploitable.

Chaque adaptateur devra traduire les capacités de son agent vers une interface commune de la plateforme. Le contrat exact de cette interface n'est pas encore spécifié.

### 5. Isolation et intégration du code

Les agents qui modifient un même projet ne doivent pas travailler dans un espace partagé non contrôlé.

L'architecture cible prévoit :

- des environnements de travail isolés ;
- l'utilisation de Git ;
- des branches ou worktrees distincts lorsque cela convient ;
- une validation avant fusion ;
- une gestion explicite des conflits ;
- des tests avant intégration.

Les règles exactes de création, de nommage et de fusion des branches restent à définir dans l'implémentation.

---

## Stack Overview

La stack retenue comme base de conception est la suivante. Aucun fichier de dépendances ou code source n'étant fourni, les versions exactes et la compatibilité effective ne sont pas attestées.

| Couche | Technologie retenue | Rôle |
|---|---|---|
| Application desktop | Tauri 2 | Conteneur desktop |
| Interface | React + TypeScript | Interface utilisateur |
| Graphe | React Flow | Nœuds, connexions et interactions |
| Backend | Python + FastAPI | API et services applicatifs |
| Communication temps réel | WebSocket | Échanges de progression et d'état |
| Base de données | PostgreSQL | Persistance des données |
| Isolation d'exécution | Docker | Environnements isolés |
| Versionnement | Git | Historique et intégration du code |

### Limites de cette déclaration

- Les versions précises de React, TypeScript, Python, FastAPI et PostgreSQL ne sont pas établies.
- Aucun gestionnaire de paquets frontend ou Python n'a été confirmé.
- Aucun outil de migration de base de données n'a été choisi.
- Aucun système d'authentification n'a été spécifié.
- Aucun service de déploiement n'a été choisi.
- Aucun framework d'orchestration multi-agents externe n'a été retenu comme dépendance obligatoire.

---

## Sécurité et Threat Model

Cette section décrit les risques découlant de l'architecture cible et les contrôles à prévoir. Elle ne constitue pas un audit de sécurité d'une implémentation existante.

### 1. Principes de sécurité retenus dans la conception

- Isoler les environnements d'exécution des agents.
- Ne pas laisser deux agents écraser librement les modifications l'un de l'autre.
- Contrôler les résultats avant intégration.
- Conserver une supervision humaine.
- N'intégrer que des agents disposant d'une interface réellement exploitable.
- Ne pas considérer la déclaration d'un agent comme une preuve suffisante de validation.

Les mécanismes précis de gestion des secrets, d'authentification, d'autorisation et de journalisation ne sont pas encore spécifiés.

### 2. Menaces et mesures à prévoir

| Menace | Risque | Contrôle à prévoir |
|---|---|---|
| Agent compromis ou défaillant | Résultat incorrect ou comportement inattendu | Exécution isolée, permissions limitées et validation indépendante |
| Conflit entre agents | Écrasement ou incohérence du code | Espaces isolés, branches/worktrees et contrôle de fusion |
| Dépendance malveillante | Exécution de code non fiable | Contrôle des dépendances et environnement d'exécution restreint |
| Fuite de secrets | Exposition de clés ou identifiants | Gestion dédiée des secrets, masquage des valeurs et permissions minimales |
| Tâche mal spécifiée | Livrable incorrect ou incomplet | Critères d'acceptation et validation |
| Agent déclarant à tort une tâche terminée | Graphe affichant un état trompeur | État `Completed` réservé aux résultats validés |
| Connecteur externe compromis | Accès ou action non souhaitée | Authentification, permissions minimales et contrôle des actions |
| Déni de service ou consommation excessive | Indisponibilité ou coût excessif | Limites d'exécution, quotas et contrôle de concurrence |
| Données de projet exposées | Fuite de code ou de documents | Contrôle d'accès, isolation et politique de conservation à définir |

### 3. Questions de sécurité encore ouvertes

Les éléments suivants ne sont pas définis par l'historique disponible :

- modèle d'authentification des utilisateurs ;
- rôles et permissions ;
- stockage et chiffrement des secrets ;
- chiffrement des données au repos ;
- politique réseau des conteneurs ;
- limites CPU, mémoire, durée et concurrence ;
- politique de conservation des journaux ;
- validation des entrées et sorties des connecteurs ;
- politique de mise à jour des dépendances ;
- sauvegarde et restauration de la base de données.

Aucune affirmation de conformité, de chiffrement effectif ou de sécurité auditée ne doit être faite avant implémentation et vérification.

---

## Architecture essentielle — MVP

Le MVP doit prouver la valeur centrale du produit avant d'étendre le nombre d'agents et les fonctionnalités secondaires.

### Périmètre minimal retenu

1. Connecter au moins deux agents différents au moyen de leurs interfaces disponibles.
2. Recevoir une demande de projet.
3. Décomposer cette demande en tâches et dépendances.
4. Afficher les tâches dans un graphe interactif.
5. Attribuer des tâches aux agents.
6. Exécuter en parallèle les tâches indépendantes.
7. Recevoir les états et résultats des agents.
8. Conserver les tâches terminées et les afficher en vert après validation.
9. Afficher les tâches en cours en orange et les tâches bloquées en rouge.
10. Vérifier les résultats avant intégration.

### Hors périmètre du premier MVP

Les éléments suivants ne sont pas nécessaires pour démontrer le cœur du produit et ne doivent pas retarder le prototype :

- marketplace publique d'agents ;
- catalogue communautaire de connecteurs ;
- indicateurs avancés de performance ;
- calcul sophistiqué d'un score de complexité ;
- orchestration de nombreux fournisseurs dès la première version ;
- extension à des domaines autres que l'ingénierie logicielle.

### Définition de réussite du MVP

Le prototype est concluant lorsqu'une demande de projet peut être transformée en graphe de tâches, distribuée à au moins deux agents distincts, exécutée, suivie, puis validée et intégrée sans perdre l'historique des tâches.

---

## Setup Guide

### État des instructions d'installation

Aucun dépôt source, fichier de dépendances, script de lancement, fichier Docker Compose, migration SQL ou configuration Tauri n'est présent dans les éléments disponibles pour cette rédaction.

Il est donc impossible de fournir honnêtement des commandes exactes de configuration ou de lancement. Les commandes ci-dessous ne sont volontairement pas inventées.

### Prérequis technologiques de la stack cible

L'environnement de développement devra prendre en charge :

- Tauri 2 et ses prérequis système ;
- React et TypeScript ;
- Python et FastAPI ;
- PostgreSQL ;
- Docker ;
- Git.

Les versions minimales, les outils d'installation et les commandes de démarrage doivent être fixés à partir des fichiers réels du dépôt.

### Procédure à documenter lorsque le dépôt sera disponible

1. Récupérer le dépôt Git.
2. Installer les dépendances frontend à partir du manifeste réellement présent.
3. Installer les dépendances Python à partir du fichier de dépendances réellement présent.
4. Configurer PostgreSQL selon la configuration effective du projet.
5. Créer le fichier d'environnement à partir des variables effectivement lues par le code.
6. Appliquer les migrations réellement présentes.
7. Démarrer le backend avec le script ou la commande définie par le projet.
8. Démarrer l'application desktop avec la commande définie par sa configuration Tauri.
9. Exécuter les tests réellement disponibles.

**Ne pas utiliser cette liste comme une procédure exécutable :** elle décrit les étapes à documenter, pas des scripts existants.

---

## Configuration d'environnement

Aucun nom de variable d'environnement n'est confirmé par du code disponible. Par conséquent, ce README ne déclare aucune variable comme obligatoire.

Les futures variables devront être ajoutées à `.env.example` uniquement après vérification de leur lecture effective par le code. Les valeurs secrètes ne doivent jamais être commitées.

## Schéma de données

Aucun schéma PostgreSQL réel, fichier de migration, modèle ORM ou définition de table n'a été fourni.

Il serait incorrect de présenter des tables, colonnes, clés étrangères ou index comme le schéma exact de la base de données.

Les informations métier que la persistance devra probablement représenter découlent des exigences fonctionnelles — projets, tâches, dépendances, agents, ressources, résultats et états — mais leur traduction en tables et relations reste à concevoir et à valider. Cette liste n'est pas un schéma SQL.

---

## Agent & Contributor Rules

Les règles suivantes découlent du workflow produit décidé. Elles constituent les règles de collaboration à appliquer lors de l'implémentation.

### 1. Règles pour les agents

- Un agent reçoit une mission délimitée.
- Chaque mission doit contenir son objectif, son contexte, ses ressources et ses critères d'acceptation.
- Un agent ne doit travailler que sur les tâches qui lui sont attribuées et les ressources nécessaires.
- Les tâches indépendantes peuvent être exécutées en parallèle.
- Les tâches dépendantes attendent la satisfaction de leurs prérequis.
- Un agent doit signaler un blocage lorsqu'il ne peut pas poursuivre.
- Un agent doit transmettre son résultat et les éléments permettant de le vérifier.
- Un agent peut signaler la fin de son travail, mais ne peut pas s'auto-valider.
- Une tâche terminée reste dans le graphe et dans l'historique.

### 2. Règles d'intégration

- Les modifications simultanées doivent être isolées.
- Les résultats doivent être contrôlés avant fusion.
- Les conflits doivent être résolus explicitement.
- Les tests pertinents doivent être exécutés avant validation.
- Une intégration ne doit pas être considérée comme réussie sur la seule base d'un message de l'agent.

### 3. Règles pour les contributeurs humains

- Préserver la séparation entre orchestration, connecteurs, exécution et interface.
- Ne pas déclarer une intégration compatible sans interface technique vérifiée.
- Ne pas ajouter une variable d'environnement au modèle sans confirmer qu'elle est lue par le code.
- Ne pas documenter un script, une commande ou une table qui n'existe pas.
- Préserver les tâches terminées et leur historique.
- Respecter les trois couleurs de statut validées : vert, orange et rouge.
- Distinguer clairement les fonctionnalités implémentées des éléments planifiés.

Aucune convention de nommage, stratégie de branches Git, format de commit ou politique de revue de pull request n'a été définie dans l'historique disponible.

---

## `.env.example`

Aucune variable d'environnement réellement requise par le code n'est connue à ce stade. Le fichier reste donc volontairement sans variable déclarée.

```dotenv
# Aucune variable d'environnement n'a pu être confirmée à partir du code disponible.
# Ajouter ici uniquement les noms effectivement lus par l'implémentation.
```

## `.gitignore`

Le fichier suivant est un modèle d'exclusion adapté à la stack cible retenue (Tauri, React/TypeScript, Python, PostgreSQL et Docker). Il ne prétend pas refléter un `.gitignore` déjà utilisé dans un dépôt.

```gitignore
# Secrets et fichiers d'environnement
.env
.env.*
!.env.example

# Node.js / React / TypeScript
node_modules/
dist/
build/
coverage/
*.tsbuildinfo
npm-debug.log*
yarn-debug.log*
pnpm-debug.log*

# Tauri / Rust
src-tauri/target/
src-tauri/gen/
*.rs.bk

# Python
__pycache__/
*.py[cod]
*$py.class
.Python
.venv/
venv/
env/
ENV/
.pytest_cache/
.mypy_cache/
.ruff_cache/
.coverage
htmlcov/

# Environnements locaux et bases de données
*.sqlite
*.sqlite3
*.db
data/
postgres-data/

# Docker
.docker/

# Journaux et fichiers temporaires
*.log
logs/
tmp/
temp/

# Système et éditeurs
.DS_Store
Thumbs.db
.idea/
.vscode/
*.swp
*.swo

# Fichiers locaux de configuration
*.local
```

Les règles relatives aux fichiers générés Tauri, aux données locales et aux répertoires de build devront être ajustées selon les chemins réellement employés par le dépôt. Les fichiers de verrouillage des dépendances ne doivent pas être ignorés par défaut : ils contribuent à la reproductibilité des installations.

---

## Éléments restant à spécifier

Pour transformer ce document de conception en documentation exacte d'une implémentation, les éléments suivants sont nécessaires :

1. **Code source du dépôt** : arborescence, modules et points d'entrée réels.
2. **Dépendances** : manifestes frontend et Python, versions et fichiers de verrouillage.
3. **Scripts** : commandes de développement, de build, de test et de lancement.
4. **Base de données** : migrations, modèles et contraintes réels.
5. **Configuration** : noms des variables d'environnement réellement utilisées.
6. **Sécurité** : authentification, permissions, secrets, isolation effective et limites d'exécution.
7. **Tests** : tests présents, commandes et résultats vérifiés.
8. **Gouvernance** : conventions de commits, branches et pull requests si elles sont adoptées.

Tant que ces éléments ne sont pas disponibles, les sections correspondantes restent explicitement non spécifiées plutôt que d'être complétées par des suppositions.

---

## Résumé

AI Engineering Orchestrator vise à transformer plusieurs agents IA indépendants en une équipe de travail coordonnée. Son élément central est un graphe de projet vivant, inspiré d'Obsidian, qui expose les tâches, les dépendances et les responsabilités.

Les états visuels validés sont :

- **Vert** : terminé et validé ;
- **Orange** : en cours ;
- **Rouge** : bloqué ;
- **Gris** : en attente ou non commencé.

L'architecture cible combine un moteur d'orchestration central, des environnements internes isolés et des connecteurs vers les agents externes compatibles. Le MVP doit démontrer la décomposition d'un projet, l'attribution à au moins deux agents, l'exécution, le suivi, la validation et l'intégration des résultats.

Ce document constitue la référence de conception disponible à ce stade. Il devra être complété à partir du dépôt réel pour devenir une documentation d'installation et d'exploitation exacte.
