# Utiliser Agenda avec un agent IA

La documentation complète des agents IA (installation autonome, CLI AI-native, 21 outils MCP, recettes de workflows) est maintenue en anglais dans **[`docs/AI-AGENTS.md`](AI-AGENTS.md)** et le guide autonome dans **[`llms.txt`](../llms.txt)**.

Installation autonome en une commande (vérification SHA-256 + sortie JSON) :

```sh
curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
  sh -s -- --non-interactive --json --dir ~/agenda
```

Skill réutilisable pour agents : [`docs/agent-skill.md`](agent-skill.md).
