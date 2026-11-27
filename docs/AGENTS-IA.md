# Utiliser Agenda avec un agent IA (MCP, CLI, ou fichiers directs)

Agenda a été conçu dès le départ pour qu'un agent IA (Claude Code, Claude Desktop,
Cursor, OpenCode, Hermes, scripts maison…) puisse lire et modifier votre emploi
du temps **sans clé API cloud, sans OAuth et sans risque de casser vos données**.

## Trois façons de brancher un agent

1. **Serveur MCP natif (`agenda mcp`) — recommandé** : 17 outils JSON-RPC 2.0 sur
   `stdio`, aucun réseau requis, un seul binaire statique (`~1,6 Mo`).
2. **CLI avec `--json`** : `agenda --json brief|list|search|free|add|done|call …`
   (pour tout agent qui dispose d'un terminal).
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

## Les 17 outils MCP exposés

| Outil | Rôle |
|---|---|
| `agenda_brief` | Résumé compact (~500 tokens) : aujourd'hui, 7 jours, tâches en retard/à venir, conflits |
| `agenda_list` | Occurrences développées (répétitions RRULE) + tâches à échéance sur une période |
| `agenda_free` | Créneaux libres entre deux dates dans une plage horaire (`min_minutes`, `day_start`, `day_end`) |
| `agenda_search` | Recherche plein texte insensible aux accents |
| `agenda_calendars` | Liste des calendriers (noms, couleurs, rappels par défaut, abonnements) |
| `agenda_tasks` | Liste des tâches (filtrables par statut ou toutes) |
| `agenda_get` | Un élément complet (champs, corps Markdown, révision `rev`) |
| `agenda_add` | Création en français naturel (« Dentiste vendredi 14h-15h @Cabinet #santé ») |
| `agenda_add_event` | Création d'événement avec champs explicites |
| `agenda_add_task` | Création de tâche avec champs explicites (`due`, `status`, `priority`, `calendar`, `repeat`, `alarm`) |
| `agenda_update` | Modification partielle avec fusion à trois voies (`null` supprime un champ) |
| `agenda_move` | Déplacer/redimensionner un événement ou une seule occurrence (`scope: "one" \| "all"`) |
| `agenda_complete_task` | Terminer ou rouvrir une tâche (fait avancer les tâches répétées) |
| `agenda_delete` | Déplacer vers `.trash/`, ou supprimer une seule occurrence (`occurrence`) |
| `agenda_conflicts` | Lister les conflits Syncthing ou de fusion champ par champ |
| `agenda_undo` / `agenda_redo` | Annuler ou rétablir la dernière opération |

## Garde-fous pour les agents

- **Aucune suppression définitive** : tout passe dans `.trash/` et reste annulable via `agenda_undo`.
- **Anti-évasion de dossier** : les identifiants sont validés (`events/`, `tasks/`, `calendars/`, pas de `..`).
- **Modifications concurrentes** : si vous modifiez un fichier sur votre téléphone pendant que l'agent modifie un autre champ, les deux changements sont fusionnés ; en cas de conflit sur le même champ, la version externe est gardée et la proposition de l'agent est placée en fichier de conflit visible dans l'app.
- **Zéro accès réseau** : `agenda mcp` ne touche qu'au dossier passé à `--dir` et à son journal d'annulation local (`~/.local/state/agenda/`).
