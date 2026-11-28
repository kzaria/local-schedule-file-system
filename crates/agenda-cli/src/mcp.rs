//! `agenda mcp` : serveur MCP (Model Context Protocol) sur stdio.
//! Messages JSON-RPC 2.0, un par ligne.

use crate::Ctx;
use agenda_core::json::Json;
use std::io::{BufRead, Write};

const INSTRUCTIONS: &str = "Agenda et tâches de l'utilisateur, stockés en fichiers Markdown + YAML (briques élémentaires composables). \
Commencez par agenda_brief (situation), agenda_calendars (calendriers) et agenda_folders (arborescence des dossiers). \
Les dates s'écrivent AAAA-MM-JJ ou AAAA-MM-JJ HH:MM (heure locale). \
agenda_add accepte une phrase en français avec URL, @lieu, #tags, +calendrier, !priorité (« Visio vendredi 14h https://meet.example.org/abc #projet »). \
Chaque élément peut combiner librement : sous-dossier (folder), URL (url), hiérarchie (parent), liens (links), échéances (due, scheduled, defer, estimate) et champs YAML libres (interrogeables via agenda_query + where). \
Les identifiants sont des chemins (events/2026-10/dentiste.md, tasks/cours/maths/dm.md). \
Utilisez agenda_refile pour déplacer/renommer un fichier (met à jour parent/links automatiquement), et agenda_batch pour exécuter plusieurs créations/liens atomiquement (chaînage $0, $1… + 1 seul agenda_undo). \
Rien n'est effacé : les suppressions vont dans .trash/ et agenda_undo annule la dernière opération.";

fn prop(t: &str, d: &str) -> Json {
    Json::obj().set("type", t).set("description", d)
}

fn arr(d: &str) -> Json {
    Json::obj().set("type", "array").set("items", Json::obj().set("type", "string")).set("description", d)
}

fn schema(props: Vec<(&'static str, Json)>, required: &[&str]) -> Json {
    let mut p = Json::obj();
    for (k, v) in props {
        p.insert(k, v);
    }
    Json::obj()
        .set("type", "object")
        .set("properties", p)
        .set("required", required.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

fn tools() -> Vec<(&'static str, &'static str, Json)> {
    let date = "AAAA-MM-JJ ou AAAA-MM-JJ HH:MM";
    vec![
        (
            "agenda_brief",
            "Résumé de la situation (~450 tokens) : aujourd'hui, jours à venir, tâches en retard/à échéance, conflits.",
            schema(
                vec![
                    ("days", prop("integer", "horizon en jours (défaut 7)")),
                    ("ids", prop("boolean", "inclure les identifiants [id] sur chaque ligne")),
                ],
                &[],
            ),
        ),
        (
            "agenda_list",
            "Événements (occurrences, répétitions développées) et tâches sur une période (dates relatives acceptées : today, next-week, +7d…).",
            schema(
                vec![
                    ("from", prop("string", "AAAA-MM-JJ, today, this-week, next-week, this-month, +7d…")),
                    ("to", prop("string", &format!("{date} ou période/date relative (date seule : incluse)"))),
                    ("days", prop("integer", "si « to » absent (défaut 7)")),
                    ("calendars", arr("filtrer par calendriers")),
                    ("include_subscriptions", prop("boolean", "inclure les abonnements (défaut true)")),
                    ("fields", arr("projection : ne renvoyer que ces champs (ou [\"all\"])")),
                    ("omit_empty", prop("boolean", "omettre les champs vides/null")),
                ],
                &[],
            ),
        ),
        (
            "agenda_search",
            "Recherche plein texte insensible aux accents (avec tolérance 1 faute sur mots ≥ 4 lettres).",
            schema(
                vec![
                    ("query", prop("string", "mots à chercher")),
                    ("limit", prop("integer", "nombre maximal de résultats (défaut 50)")),
                    ("offset", prop("integer", "décalage de pagination")),
                    ("fuzzy", prop("boolean", "tolérance 1 faute (défaut true)")),
                    ("fields", arr("projection : ne renvoyer que ces champs")),
                    ("omit_empty", prop("boolean", "omettre les champs vides/null")),
                ],
                &["query"],
            ),
        ),
        (
            "agenda_free",
            "Créneaux libres entre deux dates, dans une plage horaire quotidienne.",
            schema(
                vec![
                    ("from", prop("string", date)),
                    ("to", prop("string", date)),
                    ("min_minutes", prop("integer", "durée minimale (défaut 30)")),
                    ("day_start", prop("string", "HH:MM (défaut 08:00)")),
                    ("day_end", prop("string", "HH:MM (défaut 20:00)")),
                ],
                &[],
            ),
        ),
        (
            "agenda_calendars",
            "Liste les calendriers disponibles (nom, titre, couleur, rappels par défaut, abonnements en lecture seule).",
            schema(vec![], &[]),
        ),
        (
            "agenda_folders",
            "Arborescence des dossiers sous events/ et tasks/ avec le nombre d'éléments et de tâches ouvertes.",
            schema(vec![], &[]),
        ),
        (
            "agenda_query",
            "Requête composable unifiée (événements + abonnements + tâches) : période, occurrences développées, dossier, calendrier, tags, statut, priorité, parent, URL, échéances, recherche, champs YAML libres (where), comptage, regroupement et projection (fields).",
            schema(
                vec![
                    ("kind", prop("string", "all (défaut), event ou task")),
                    ("from", prop("string", "début de période (AAAA-MM-JJ, today, this-week, next-week, this-month, +7d…)")),
                    ("to", prop("string", "fin de période (incluse si date/période)")),
                    ("days", prop("integer", "horizon en jours depuis from")),
                    ("expand", prop("boolean", "développer les répétitions (défaut true si from/to/days)")),
                    ("include_subscriptions", prop("boolean", "inclure les abonnements (défaut true)")),
                    ("folder", prop("string", "préfixe de dossier, ex. « cours/maths » ou « tasks/projets »")),
                    ("calendars", arr("filtrer par calendriers")),
                    ("tags", arr("mots-clés tous requis (insensible aux accents)")),
                    ("status", arr("statuts acceptés, ex. [\"todo\", \"doing\"]")),
                    ("priority", arr("priorités acceptées : high, medium, low")),
                    ("parent", prop("string", "identifiant parent exact, ou « none » pour les éléments racines")),
                    ("has_url", prop("boolean", "true : avec URL, false : sans URL")),
                    ("has_due", prop("boolean", "true : avec échéance due, false : sans")),
                    ("due_before", prop("string", "échéance <= date (absolue ou relative : yesterday, next-week…)")),
                    ("due_after", prop("string", "échéance >= date")),
                    ("scheduled_before", prop("string", "planifié <= date")),
                    ("scheduled_after", prop("string", "planifié >= date")),
                    ("actionable", prop("boolean", "true : tâches ouvertes non différées (defer <= aujourd'hui)")),
                    ("include_deferred", prop("boolean", "inclure les tâches différées (défaut true, false si actionable)")),
                    ("q", prop("string", "recherche plein texte optionnelle")),
                    ("fuzzy", prop("boolean", "tolérance 1 faute sur q (défaut false)")),
                    (
                        "where",
                        Json::obj()
                            .set("type", "object")
                            .set("description", "filtre exact sur n'importe quel champ YAML libre (null = champ absent)"),
                    ),
                    ("sort", prop("string", "due, scheduled, start, priority, title ou id")),
                    ("offset", prop("integer", "décalage de pagination")),
                    ("limit", prop("integer", "nombre maximal de résultats (défaut 100)")),
                    ("count_only", prop("boolean", "renvoyer uniquement {count}")),
                    ("group_by", prop("string", "regrouper par : status, folder, calendar, priority, kind ou date")),
                    ("fields", arr("ne renvoyer que ces champs (ex. [\"title\",\"due\"], [\"all\"] ou champs YAML libres)")),
                    ("omit_empty", prop("boolean", "omettre les champs vides/null (recommandé pour économiser des tokens)")),
                ],
                &[],
            ),
        ),
        (
            "agenda_add",
            "Ajoute un événement ou une tâche décrit en français naturel (comprend URL, @lieu, #tags, +calendrier, !priorité). Renvoie l'identifiant et un résumé à vérifier.",
            schema(
                vec![
                    (
                        "text",
                        prop(
                            "string",
                            "ex. « Visio vendredi 14h https://meet.example.org/abc #projet », « Rapport demain !haute »",
                        ),
                    ),
                    ("folder", prop("string", "sous-dossier cible optionnel (ex. « cours/maths »)")),
                ],
                &["text"],
            ),
        ),
        (
            "agenda_add_event",
            "Ajoute un événement avec des champs explicites (URL, dossier, parent, liens, champs YAML libres).",
            schema(
                vec![
                    ("title", prop("string", "titre")),
                    ("start", prop("string", &format!("{date} ; date seule = journée entière"))),
                    ("end", prop("string", "fin ; journée entière : dernier jour inclus")),
                    ("folder", prop("string", "sous-dossier sous events/ (défaut AAAA-MM)")),
                    ("location", prop("string", "lieu")),
                    ("url", prop("string", "URL principale (visio, lien web, fichier…)")),
                    ("parent", prop("string", "identifiant d'un élément parent (projet, événement…)")),
                    ("links", arr("liens vers d'autres éléments, fichiers ou URLs")),
                    ("calendar", prop("string", "nom du calendrier (voir agenda_calendars)")),
                    ("tags", arr("mots-clés")),
                    ("repeat", prop("string", "RRULE, ex. FREQ=WEEKLY;BYDAY=TU")),
                    ("alarm", arr("rappels avant le début, ex. [\"15m\", \"1d\"]")),
                    ("notes", prop("string", "notes Markdown")),
                    (
                        "extra",
                        Json::obj().set("type", "object").set("description", "champs YAML libres supplémentaires"),
                    ),
                ],
                &["title", "start"],
            ),
        ),
        (
            "agenda_add_task",
            "Ajoute une tâche avec des champs explicites (échéance, planification, report, durée estimée, URL, dossier, parent, liens).",
            schema(
                vec![
                    ("title", prop("string", "titre")),
                    ("due", prop("string", &format!("échéance ferme ({date})"))),
                    ("scheduled", prop("string", &format!("date/heure prévue pour y travailler ({date})"))),
                    ("defer", prop("string", &format!("ne pas montrer avant ({date})"))),
                    ("estimate", prop("string", "durée estimée, ex. 30m, 1h30")),
                    ("folder", prop("string", "sous-dossier sous tasks/ (ex. « cours/maths »)")),
                    ("status", prop("string", "todo (défaut), doing, waiting, done, cancelled")),
                    ("priority", prop("string", "high, medium ou low")),
                    ("url", prop("string", "URL principale (sujet, doc, ticket…)")),
                    ("parent", prop("string", "identifiant d'un élément parent (projet, jalon, cours…)")),
                    ("links", arr("liens vers d'autres éléments, fichiers ou URLs")),
                    ("calendar", prop("string", "nom du calendrier")),
                    ("tags", arr("mots-clés")),
                    ("repeat", prop("string", "RRULE : terminer la tâche la reporte")),
                    ("alarm", arr("rappels avant l'échéance, ex. [\"1h\"]")),
                    ("notes", prop("string", "notes Markdown")),
                    (
                        "extra",
                        Json::obj().set("type", "object").set("description", "champs YAML libres supplémentaires"),
                    ),
                ],
                &["title"],
            ),
        ),
        (
            "agenda_get",
            "Élément complet ou projeté (fields: [\"status\",\"due\"] ou [\"all\"]).",
            schema(
                vec![
                    ("id", prop("string", "identifiant (chemin)")),
                    ("fields", arr("ne renvoyer que ces champs (défaut : tous hors duplication raw)")),
                    ("omit_empty", prop("boolean", "omettre les champs vides/null")),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_update",
            "Modifie des champs d'un élément. Fusion avec les modifications concurrentes : en cas de désaccord, la version déjà sur disque est gardée et un conflit est signalé.",
            schema(
                vec![
                    ("id", prop("string", "identifiant")),
                    (
                        "fields",
                        Json::obj()
                            .set("type", "object")
                            .set("description", "champs à changer (null supprime), « body » pour les notes"),
                    ),
                    ("rev", prop("string", "révision lue (facultatif)")),
                ],
                &["id", "fields"],
            ),
        ),
        (
            "agenda_move",
            "Déplace ou redimensionne un événement. Pour une série répétée, scope=\"one\" détache uniquement l'occurrence indiquée ; scope=\"all\" décale toute la série.",
            schema(
                vec![
                    ("id", prop("string", "identifiant de l'événement")),
                    ("start", prop("string", &format!("nouveau début ({date})"))),
                    ("end", prop("string", "nouvelle fin (facultatif : conserve la durée)")),
                    ("occurrence", prop("string", "clé d'occurrence (champ « occurrence » de agenda_list)")),
                    ("scope", prop("string", "one (défaut) ou all")),
                ],
                &["id", "start"],
            ),
        ),
        (
            "agenda_complete_task",
            "Termine une tâche (ou la rouvre avec done=false). Une tâche répétée passe à l'échéance suivante.",
            schema(
                vec![
                    ("id", prop("string", "identifiant")),
                    ("done", prop("boolean", "défaut true")),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_delete",
            "Met un élément à la corbeille (.trash/), ou supprime une seule occurrence d'une série.",
            schema(
                vec![
                    ("id", prop("string", "identifiant")),
                    (
                        "occurrence",
                        prop("string", "occurrence à supprimer (champ « occurrence » de agenda_list)"),
                    ),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_refile",
            "Déplace et/ou renomme un fichier dans un autre sous-dossier (préserve tout le contenu, met à jour les références parent/links, annulable en 1 agenda_undo).",
            schema(
                vec![
                    ("id", prop("string", "identifiant actuel du fichier")),
                    ("folder", prop("string", "sous-dossier cible (ex. « projets/app », ou \"\" pour la racine)")),
                    ("name", prop("string", "nouveau nom de fichier (sans .md)")),
                    ("update_refs", prop("boolean", "mettre à jour parent/links qui pointent vers ce fichier (défaut true)")),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_batch",
            "Exécute plusieurs opérations d'écriture atomiquement (un seul agenda_undo, rollback complet en cas d'erreur). Utilisez \"$0\", \"$1\"… pour référencer l'id créé par une étape précédente.",
            schema(
                vec![
                    (
                        "ops",
                        Json::obj()
                            .set("type", "array")
                            .set("items", Json::obj().set("type", "object"))
                            .set("description", "liste d'opérations {op: create|add|update|move|delete|task_done|refile|calendar_save, ...}"),
                    ),
                    ("label", prop("string", "libellé pour l'historique undo")),
                ],
                &["ops"],
            ),
        ),
        (
            "agenda_tasks",
            "Liste des tâches ouvertes (ou filtrées par statut, dossier, calendrier, tag, parent).",
            schema(
                vec![
                    ("status", prop("string", "filtrer par statut : todo, doing, waiting, done, cancelled")),
                    ("folder", prop("string", "filtrer par sous-dossier")),
                    ("calendar", prop("string", "filtrer par calendrier")),
                    ("tag", prop("string", "filtrer par tag")),
                    ("parent", prop("string", "filtrer par parent (ou « none »)")),
                    ("include_done", prop("boolean", "inclure les tâches terminées")),
                    ("include_deferred", prop("boolean", "inclure les tâches différées (défaut true)")),
                ],
                &[],
            ),
        ),
        (
            "agenda_conflicts",
            "Liste les conflits de synchronisation (Syncthing ou fusion concurrente) avec les différences champ par champ.",
            schema(vec![], &[]),
        ),
        (
            "agenda_undo",
            "Annule la dernière opération effectuée sur l'agenda (si le fichier n'a pas été modifié ailleurs entre-temps).",
            schema(vec![], &[]),
        ),
        (
            "agenda_redo",
            "Rétablit la dernière opération annulée.",
            schema(vec![], &[]),
        ),
    ]
}

fn call_tool(ctx: &Ctx, name: &str, a: &Json) -> Result<String, String> {
    let api = |m: &str, p: Json| ctx.api.call_json(m, &p);
    let copy = |keys: &[(&str, &str)]| {
        let mut p = Json::obj();
        for (from, to) in keys {
            if !a.get(from).is_null() {
                p.insert(to, a.get(from).clone());
            }
        }
        p
    };
    let v = match name {
        "agenda_brief" => {
            return api("brief", copy(&[("days", "days"), ("ids", "ids")]))
                .map(|v| v.get("text").str_or("").to_string());
        }
        "agenda_list" => api(
            "list",
            copy(&[
                ("from", "from"),
                ("to", "to"),
                ("days", "days"),
                ("calendars", "calendars"),
                ("include_subscriptions", "include_subscriptions"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ])
            .set("tasks", true),
        )?,
        "agenda_search" => api(
            "search",
            copy(&[
                ("query", "q"),
                ("limit", "limit"),
                ("offset", "offset"),
                ("fuzzy", "fuzzy"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ]),
        )?,
        "agenda_free" => api(
            "free",
            copy(&[
                ("from", "from"),
                ("to", "to"),
                ("min_minutes", "min"),
                ("day_start", "day_start"),
                ("day_end", "day_end"),
            ]),
        )?,
        "agenda_calendars" => api("calendars", Json::obj())?,
        "agenda_folders" => api("folders", Json::obj())?,
        "agenda_query" => api(
            "query",
            copy(&[
                ("kind", "kind"),
                ("from", "from"),
                ("to", "to"),
                ("days", "days"),
                ("expand", "expand"),
                ("include_subscriptions", "include_subscriptions"),
                ("folder", "folder"),
                ("calendars", "calendars"),
                ("tags", "tags"),
                ("status", "status"),
                ("priority", "priority"),
                ("parent", "parent"),
                ("has_url", "has_url"),
                ("has_due", "has_due"),
                ("due_before", "due_before"),
                ("due_after", "due_after"),
                ("scheduled_before", "scheduled_before"),
                ("scheduled_after", "scheduled_after"),
                ("actionable", "actionable"),
                ("include_deferred", "include_deferred"),
                ("q", "q"),
                ("fuzzy", "fuzzy"),
                ("where", "where"),
                ("sort", "sort"),
                ("offset", "offset"),
                ("limit", "limit"),
                ("count_only", "count_only"),
                ("group_by", "group_by"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ]),
        )?,
        "agenda_add" => api("add", copy(&[("text", "text"), ("folder", "folder")]))?,
        "agenda_add_event" | "agenda_add_task" => {
            let mut f = Json::obj();
            for (k, v) in a.as_obj() {
                if k == "extra" {
                    for (ek, ev) in v.as_obj() {
                        f.insert(ek, ev.clone());
                    }
                    continue;
                }
                let key = if k == "notes" { "body" } else { k.as_ref() };
                f.insert(key, v.clone());
            }
            api(
                "create",
                Json::obj().set("kind", if name == "agenda_add_event" { "event" } else { "task" }).set("fields", f),
            )?
        }
        "agenda_get" => {
            let mut p = copy(&[("id", "id"), ("fields", "fields"), ("omit_empty", "omit_empty")]);
            if p.get("fields").is_null() {
                p.insert("fields", vec!["all"]);
                if p.get("omit_empty").is_null() {
                    p.insert("omit_empty", true);
                }
            }
            api("get", p)?
        }
        "agenda_update" => {
            api("update", copy(&[("id", "id"), ("fields", "fields"), ("rev", "rev"), ("dry_run", "dry_run")]))?
        }
        "agenda_move" => api(
            "move",
            copy(&[("id", "id"), ("start", "start"), ("end", "end"), ("occurrence", "occurrence"), ("scope", "scope")]),
        )?,
        "agenda_refile" => api(
            "refile",
            copy(&[
                ("id", "id"),
                ("folder", "folder"),
                ("name", "name"),
                ("update_refs", "update_refs"),
                ("dry_run", "dry_run"),
            ]),
        )?,
        "agenda_batch" => api("batch", copy(&[("ops", "ops"), ("label", "label"), ("dry_run", "dry_run")]))?,
        "agenda_complete_task" => api("task_done", copy(&[("id", "id"), ("done", "done")]))?,
        "agenda_delete" => api("delete", copy(&[("id", "id"), ("occurrence", "occurrence"), ("dry_run", "dry_run")]))?,
        "agenda_tasks" => api(
            "tasks",
            copy(&[
                ("status", "status"),
                ("folder", "folder"),
                ("calendar", "calendar"),
                ("tag", "tag"),
                ("parent", "parent"),
                ("include_done", "include_done"),
                ("include_deferred", "include_deferred"),
                ("limit", "limit"),
                ("offset", "offset"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ]),
        )?,
        "agenda_conflicts" => api("conflicts", Json::obj())?,
        "agenda_undo" => api("undo", Json::obj())?,
        "agenda_redo" => api("redo", Json::obj())?,
        _ => return Err(format!("outil inconnu : {name}")),
    };
    Ok(v.to_compact())
}

fn reply(out: &mut impl Write, id: &Json, result: Json) {
    let msg = Json::obj().set("jsonrpc", "2.0").set("id", id.clone()).set("result", result);
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

fn error(out: &mut impl Write, id: &Json, code: i64, m: &str) {
    let msg = Json::obj()
        .set("jsonrpc", "2.0")
        .set("id", id.clone())
        .set("error", Json::obj().set("code", code).set("message", m));
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

pub fn handle(ctx: &Ctx, line: &str, out: &mut impl Write) {
    let msg = match Json::parse(line) {
        Ok(m) => m,
        Err(e) => return error(out, &Json::Null, -32700, &e),
    };
    let id = msg.get("id").clone();
    let is_notification = !msg.has("id");
    let method = msg.get("method").str_or("");
    let params = msg.get("params");
    match method {
        "initialize" => {
            let pv = params.get("protocolVersion").as_str().unwrap_or("2025-06-18").to_string();
            reply(
                out,
                &id,
                Json::obj()
                    .set("protocolVersion", pv)
                    .set("capabilities", Json::obj().set("tools", Json::obj().set("listChanged", false)))
                    .set("serverInfo", Json::obj().set("name", "agenda").set("version", agenda_core::VERSION))
                    .set("instructions", INSTRUCTIONS),
            );
        }
        "ping" => reply(out, &id, Json::obj()),
        "tools/list" => {
            let list: Vec<Json> = tools()
                .into_iter()
                .map(|(n, d, s)| Json::obj().set("name", n).set("description", d).set("inputSchema", s))
                .collect();
            reply(out, &id, Json::obj().set("tools", list));
        }
        "tools/call" => {
            let name = params.get("name").str_or("");
            let args = params.get("arguments");
            let (text, is_err) = match call_tool(ctx, name, args) {
                Ok(t) => (t, false),
                Err(e) => (e, true),
            };
            reply(
                out,
                &id,
                Json::obj()
                    .set("content", vec![Json::obj().set("type", "text").set("text", text)])
                    .set("isError", is_err),
            );
        }
        "resources/list" => reply(out, &id, Json::obj().set("resources", Json::Arr(vec![]))),
        "prompts/list" => reply(out, &id, Json::obj().set("prompts", Json::Arr(vec![]))),
        _ if is_notification => {}
        m => error(out, &id, -32601, &format!("méthode inconnue : {m}")),
    }
}

pub fn run(ctx: &Ctx) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        handle(ctx, &line, &mut out);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocole_mcp() {
        let dir = std::env::temp_dir().join(format!("agenda-mcp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = Ctx {
            api: agenda_core::Api::new(),
            fmt: crate::Format::Text,
            pretty: false,
            fields: None,
            omit_empty: None,
            dir: dir.clone(),
        };
        ctx.api.open_dir(&dir, true).unwrap();
        let run = |l: &str| {
            let mut out = Vec::new();
            handle(&ctx, l, &mut out);
            String::from_utf8(out).unwrap()
        };
        let r = run(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
        assert!(r.contains("\"protocolVersion\":\"2025-06-18\"") && r.contains("\"tools\""));
        assert_eq!(run(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), "");
        let r = run(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        assert!(
            r.contains("agenda_brief")
                && r.contains("agenda_add_event")
                && r.contains("agenda_calendars")
                && r.contains("agenda_folders")
                && r.contains("agenda_query")
                && r.contains("agenda_refile")
                && r.contains("agenda_batch")
                && r.contains("agenda_move")
                && r.contains("agenda_undo")
                && r.contains("agenda_conflicts")
        );
        let r = run(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"agenda_add","arguments":{"text":"Rapport demain !haute https://example.org/rapport","folder":"projets/q4"}}}"#,
        );
        assert!(r.contains("tasks/projets/q4/rapport.md") && r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"agenda_add_event","arguments":{"title":"Réunion","start":"2026-10-02 10:00","url":"https://meet.example.org/r","notes":"ordre du jour"}}}"#,
        );
        assert!(r.contains("events/2026-10/reunion.md"), "{r}");
        let raw = std::fs::read_to_string(dir.join("events/2026-10/reunion.md")).unwrap();
        assert!(raw.ends_with("---\nordre du jour\n") && raw.contains("https://meet.example.org/r"));
        let r = run(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"agenda_move","arguments":{"id":"events/2026-10/reunion.md","start":"2026-10-02 14:00"}}}"#,
        );
        assert!(r.contains("\"isError\":false"), "{r}");
        let r = run(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"agenda_undo","arguments":{}}}"#);
        assert!(r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"agenda_calendars","arguments":{}}}"#,
        );
        assert!(r.contains("perso") && r.contains("\"isError\":false"), "{r}");
        let r =
            run(r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"agenda_folders","arguments":{}}}"#);
        assert!(r.contains("tasks/projets/q4") && r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"agenda_query","arguments":{"has_url":true}}}"#,
        );
        assert!(r.contains("tasks/projets/q4/rapport.md") && r.contains("events/2026-10/reunion.md"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"agenda_batch","arguments":{"ops":[{"op":"create","kind":"task","fields":{"title":"Parent","folder":"projets/q4"}},{"op":"create","kind":"task","fields":{"title":"Enfant","folder":"projets/q4","parent":"$0"}}]}}}"#,
        );
        assert!(r.contains(r#"\"count\":2"#) && r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"agenda_refile","arguments":{"id":"tasks/projets/q4/parent.md","folder":"archives"}}}"#,
        );
        assert!(r.contains("tasks/archives/parent.md") && r.contains(r#"\"updated_refs\":1"#), "{r}");
        let r =
            run(r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"agenda_brief","arguments":{}}}"#);
        assert!(r.contains("Rapport"));
        let r = run(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"agenda_get","arguments":{"id":"../../etc/passwd"}}}"#,
        );
        assert!(r.contains("\"isError\":true"));
        let r = run(r#"{"jsonrpc":"2.0","id":10,"method":"nope"}"#);
        assert!(r.contains("-32601"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
