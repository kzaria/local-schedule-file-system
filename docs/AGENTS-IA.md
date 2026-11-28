# Utiliser Agenda avec un agent IA (MCP, CLI, ou fichiers directs)

Agenda a été conçu dès le départ pour qu'un agent IA (Claude Code, Claude Desktop,
Cursor, OpenCode, Hermes, scripts maison…) puisse lire et modifier votre emploi
du temps **sans clé API cloud, sans OAuth et sans risque de casser vos données**.

## Trois façons de brancher un agent

1. **Serveur MCP natif (`agenda mcp`) — recommandé** : 21 outils JSON-RPC 2.0 sur
   `stdio`, aucun réseau requis, un seul binaire statique (`~1,6 Mo`).
2. **CLI modulaire AI-native (recommandé si l'agent a un terminal — le plus économe en tokens)** :
   - Choisir exactement les champs (`--fields status,due`, `--fields title,coef`, `--fields all`) et le format (`--format tsv|jsonl|json|count|text`, `--omit-empty`).
   - Unifier tâches, événements et abonnements dans `agenda query` avec dates relatives (`today`, `tomorrow`, `yesterday`, `this-week`, `next-week`, `this-month`, `+7d`, `2026-12`), `--expand`, `--count`, `--group-by`.
   - Découverte ultra-courte : `agenda schema` (~300 tokens) et `agenda help <commande>` (~320 tokens) au lieu du schéma MCP complet.
   - Exemples :
     ```sh
     agenda show csnj --fields status,due --format json
     agenda query --kind task --actionable --fields title,due --format tsv
     agenda query --kind task --from next-week --fields all --format json
     agenda query --from next-week --expand --fields kind,start,due,title,location --format tsv
     agenda query --kind task --actionable --due-before yesterday --count
     agenda brief --ids
     agenda batch --dry-run '[{"op":"create","kind":"task","fields":{"title":"A"}}]'
     ```
3. **Fichiers Markdown directs** : le format complet est copié à la racine du
   dossier dans [`AGENDA.md`](AGENDA.md). L'agent peut lire/écrire les `.md`
   directement, l'application détecte les changements en direct (`inotify`) et
   préserve tous les champs YAML inconnus à l'octet près.

---

## Configuration MCP prête à copier-coller

Remplacez `/chemin/vers/agenda` par votre dossier et `Europe/Paris` par votre fuseau.

### Claude Desktop / Cursor / Windsurf (`mcpServers`)

```json
{
  "mcpServers": {
    "agenda": {
      "command": "/usr/local/bin/agenda",
      "args": ["--dir", "/chemin/vers/agenda", "mcp"],
      "env": {
        "TZ": "Europe/Paris"
      }
    }
  }
}
```

### Claude Code

```sh
claude mcp add agenda -e TZ=Europe/Paris -- /usr/local/bin/agenda --dir /chemin/vers/agenda mcp
```

### OpenCode (`opencode.json`)

```json
{
  "mcp": {
    "agenda": {
      "type": "local",
      "command": ["/usr/local/bin/agenda", "--dir", "/chemin/vers/agenda", "mcp"],
      "environment": {
        "TZ": "Europe/Paris"
      }
    }
  }
}
```

### Hermes (`~/.hermes/config.yaml`)

Voir aussi le skill complet : [`docs/hermes-skill.md`](hermes-skill.md).

```yaml
mcp_servers:
  agenda:
    command: /usr/local/bin/agenda
    args: ["--dir", "/chemin/vers/agenda", "mcp"]
    env:
      TZ: Europe/Paris
```

---

## Les 21 outils MCP exposés

| Outil | Rôle |
|---|---|
| `agenda_brief` | Résumé compact (~500 tokens) : aujourd'hui, 7 jours, tâches en retard/à venir/planifiées aujourd'hui (tâches `defer` masquées), conflits |
| `agenda_list` | Occurrences développées (répétitions RRULE) + tâches à échéance ou planifiées sur une période |
| `agenda_query` | **Brique de requête composable** : croise `kind`, `folder`, `calendars`, `tags`, `status`, `priority`, `parent`, `has_url`, `due_*`, `scheduled_*`, `actionable`, recherche `q` et champs YAML libres (`where`) |
| `agenda_folders` | Arborescence complète des sous-dossiers sous `events/` et `tasks/` avec compteurs |
| `agenda_free` | Créneaux libres entre deux dates dans une plage horaire (`min_minutes`, `day_start`, `day_end`) |
| `agenda_search` | Recherche plein texte insensible aux accents (titre, lieu, URL, dossier, tags, liens, notes) |
| `agenda_calendars` | Liste des calendriers (noms, couleurs, rappels par défaut, abonnements) |
| `agenda_tasks` | Liste des tâches (filtrables par `status`, `folder`, `calendar`, `tag`, `parent`, `include_deferred`) |
| `agenda_get` | Un élément complet (champs, corps Markdown, champs libres `extra`, révision `rev`) |
| `agenda_add` | Création en français naturel avec extraction automatique des URLs (« Visio vendredi 14h https://meet.example.org/a #projet ») + `folder` optionnel |
| `agenda_add_event` | Création d'événement avec champs explicites (`folder`, `url`, `parent`, `links`, `extra`…) |
| `agenda_add_task` | Création de tâche avec champs explicites (`due`, `scheduled`, `defer`, `estimate`, `folder`, `url`, `parent`, `links`, `extra`…) |
| `agenda_update` | Modification partielle avec fusion à trois voies (`null` supprime un champ) |
| `agenda_move` | Déplacer/redimensionner un événement ou une seule occurrence (`scope: "one" \| "all"`) |
| `agenda_refile` | Déplacer/renommer un fichier dans un autre sous-dossier et mettre à jour automatiquement `parent`/`links` (annulable en 1 `agenda_undo`) |
| `agenda_batch` | Exécuter un lot d'opérations d'écriture atomiquement : 1 seul `agenda_undo`, rollback complet si une étape échoue, chaînage d'IDs par `"$0"`, `"$1"`… |
| `agenda_complete_task` | Terminer ou rouvrir une tâche (fait avancer les tâches répétées) |
| `agenda_delete` | Déplacer vers `.trash/`, ou supprimer une seule occurrence (`occurrence`) |
| `agenda_conflicts` | Lister les conflits Syncthing ou de fusion champ par champ |
| `agenda_undo` / `agenda_redo` | Annuler ou rétablir la dernière opération |

## Composer son propre système (briques élémentaires)

Agenda n'impose ni « projets », ni « sprints », ni « GTD », ni « Kanban » en dur. Un agent ou un humain compose son système en empilant les mêmes primitives :

- **Projets & sous-tâches** : `folder: "projets/app"` + `parent: "tasks/projets/app/jalon.md"` + `agenda_batch` avec `"parent": "$0"` → un appel crée tout l'arbre atomiquement.
- **GTD / Tickler / Time-blocking** : `defer` masque une tâche avant sa date de démarrage, `scheduled` fixe le jour où y travailler, `due` porte la date limite ferme, `estimate` donne l'effort → `agenda_query` avec `actionable: true`.
- **Workflow scolaire / Kanban / CRM** : ajoutez n'importe quel champ YAML libre (`matiere: maths`, `coef: 3`, `etape: revue`) et interrogez via `agenda_query` avec `where: {"matiere": "maths", "coef": "3"}`.
- **Réorganisation sans casser les liens** : `agenda_refile` déplace un fichier dans un autre sous-dossier et réécrit automatiquement tous les `parent` et `links` qui pointaient dessus.

## Garde-fous pour les agents

- **Aucune suppression définitive** : tout passe dans `.trash/` et reste annulable via `agenda_undo`.
- **Anti-évasion de dossier** : les identifiants sont validés (`events/`, `tasks/`, `calendars/`, pas de `..`).
- **Modifications concurrentes** : si vous modifiez un fichier sur votre téléphone pendant que l'agent modifie un autre champ, les deux changements sont fusionnés ; en cas de conflit sur le même champ, la version externe est gardée et la proposition de l'agent est placée en fichier de conflit visible dans l'app.
- **Zéro accès réseau** : `agenda mcp` ne touche qu'au dossier passé à `--dir` et à son journal d'annulation local (`~/.local/state/agenda/`).
