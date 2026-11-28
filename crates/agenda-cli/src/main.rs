//! `agenda` : CLI modulaire AI-native, serveur HTTP (`serve`), serveur MCP (`mcp`) et rappels (`remind`).

mod fetch;
mod mcp;
mod remind;
mod serve;

use agenda_core::date::{human_date, When};
use agenda_core::json::Json;
use agenda_core::Api;
use std::io::Read as _;
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "agenda — agenda et tâches local-first, CLI modulaire (humains & agents IA)

Usage : agenda [--dir DOSSIER] [--format text|tsv|jsonl|json|count] [--fields F1,F2|all] <commande> [options]

Consulter
  brief [--days N] [--ids]   résumé court (~450 tokens ; --ids ajoute les identifiants)
  today | week               aujourd'hui ou 7 jours (raccourcis de list)
  list [--from D] [--to D] [--days N] [--calendar C] [--limit N] [--no-tasks] [--no-subs]
  query [FILTRES…] [TEXTE]   brique unifiée : événements + abonnements + tâches
                               --kind all|event|task, --from/--to/--days (dates relatives :
                               today, tomorrow, yesterday, this-week, next-week, this-month, +7d, 2026-12),
                               --expand/--no-expand, --no-subs, --folder, --calendar, --tag, --status,
                               --priority, --parent, --has-url, --has-due, --actionable, --no-deferred,
                               --due-before/--due-after, --scheduled-before/--scheduled-after,
                               --where CHAMP=VAL, --fuzzy, --sort, --offset, --limit, --group-by, --count
  tasks [--all] [--folder D] [--calendar C] [--tag T] [--status S] [--parent ID] [--no-deferred] [--limit N]
  search TEXTE [--limit N] [--offset N] [--no-fuzzy]
  show ID                    un élément (avec --fields f1,f2 : uniquement ces champs ; --fields all : tout)
  folders | calendars        arborescence des dossiers / liste des calendriers
  free [--from D] [--to D] [--min 30] [--day-start 08:00] [--day-end 20:00]
  conflicts                  conflits de synchronisation

Modifier
  add TEXTE [--folder D] [--dry-run]   langage naturel (URL, @lieu, #tag, +cal, !prio, ~durée)
  set ID CHAMP=VALEUR… [--dry-run]     modifier des champs (VALEUR vide : supprimer)
  mv ID [--folder D] [--name N] [--no-refs] [--dry-run]   déplacer/renommer avec maj des liens
  done ID | undone ID                  terminer / rouvrir une tâche
  rm ID [--dry-run]                    mettre à la corbeille
  batch [JSON | -] [--label L] [--dry-run]   lot atomique (chaînage $0/$1, 1 undo)
  undo | redo

iCalendar & Services
  import FICHIER.ics [--calendar NOM]  |  export [--output FICHIER]
  sub add NOM URL  |  sub update
  serve [--addr 127.0.0.1:8421] [--token JETON]  |  mcp  |  remind [--exec CMD | --ntfy URL] [--once]

Découverte & Divers
  help [COMMANDE]            aide ciblée par commande
  schema                     schéma machine compact (champs, dates relatives, filtres, formats)
  init [DOSSIER] | config | call METHODE [JSON] | --version

Options globales de sortie :
  --fields F1,F2|all         ne renvoyer que ces champs (supporte champs YAML libres ex. coef ou extra.coef)
  --format text|tsv|jsonl|json|count   (--json = --format json compact ; --pretty = JSON indenté)
  --omit-empty | --compact   omettre les champs null / vides (--keep-empty pour les garder)
  --count                    renvoyer uniquement le nombre de résultats

ID : chemin (events/2026-10/dentiste.md) ou mot unique du titre.
Dossier : --dir, sinon $AGENDA_DIR, sinon ~/.config/agenda/config, sinon ~/agenda.
";

fn help_cmd(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "query" => "agenda query [FILTRES…] [TEXTE] — requête unifiée (événements + abonnements + tâches)
  Période  : --from D --to D --days N  (D : AAAA-MM-JJ, today, tomorrow, yesterday, this-week, next-week, this-month, 2026-12, +7d, -3d)
             --expand (défaut avec --from/--to) | --no-expand | --no-subs | --include-hidden
  Filtres  : --kind all|event|task  --folder D  --calendar C (répétable)  --tag T (répétable)
             --status S  --priority P  --parent ID|none  --has-url  --has-due  --actionable  --no-deferred
             --due-before D  --due-after D  --scheduled-before D  --scheduled-after D
             --where CHAMP=VAL (répétable, VAL vide = champ absent)  --fuzzy
  Sortie   : --fields F1,F2|all  --format text|tsv|jsonl|json|count  --omit-empty  --sort CHAMP  --offset N  --limit N
             --count  --group-by status|folder|calendar|priority|kind|date
Exemples :
  agenda query --kind task --actionable --fields title,due --format tsv
  agenda query --from next-week --expand --fields kind,start,due,title,location --format tsv
  agenda query --kind task --from next-week --fields all --format json
  agenda query --kind task --actionable --due-before yesterday --count\n",
        "show" => "agenda show ID [--fields F1,F2|all|raw] [--format text|tsv|jsonl|json] [--omit-empty]
  Affiche un élément. Sans --fields en mode texte : Markdown brut.
  Avec --fields : uniquement les champs demandés (ex. --fields status,due ou --fields title,coef).\n",
        "list" | "today" | "week" => "agenda list|today|week [--from D] [--to D] [--days N] [--calendar C] [--limit N] [--no-tasks] [--no-subs] [--fields F] [--format FMT]
  Occurrences développées (répétitions + abonnements) et tâches de la période.
  Accepte les dates relatives : agenda list --from next-week\n",
        "search" => "agenda search TEXTE [--limit N] [--offset N] [--no-fuzzy] [--fields F] [--format FMT]
  Recherche plein texte insensible aux accents (avec tolérance 1 faute sur mots ≥ 4 lettres, désactivable via --no-fuzzy).\n",
        "tasks" => "agenda tasks [--all] [--folder D] [--calendar C] [--tag T] [--status S] [--parent ID] [--no-deferred] [--limit N] [--offset N] [--fields F] [--format FMT]
  Liste les tâches ouvertes (--all inclut terminées/annulées).\n",
        "brief" => "agenda brief [--days N] [--ids] [--format text|json]
  Résumé compact (~450 tokens). --ids ajoute [id] pour pouvoir modifier un élément sans second appel.\n",
        "add" => "agenda add TEXTE [--folder D] [--dry-run] [--fields F] [--format FMT]
  Ajout en français naturel : URL, @lieu, #tags, +calendrier, !haute/!basse, ~45m (durée estimée), répétitions.\n",
        "set" => "agenda set ID CHAMP=VALEUR… [--dry-run] [--fields F] [--format FMT]
  Modifie des champs (VALEUR vide supprime ; listes séparées par virgules pour tags, alarm, except, links).\n",
        "mv" | "refile" => "agenda mv ID [--folder D] [--name N] [--no-refs] [--dry-run] [--fields F] [--format FMT]
  Déplace/renomme un fichier dans un sous-dossier et met à jour les références parent/links.\n",
        "batch" => "agenda batch [JSON | -] [--label L] [--dry-run] [--fields F] [--format FMT]
  Exécute un lot d'opérations atomiquement (1 undo, rollback en cas d'erreur, chaînage $0/$1).
  Accepte un tableau JSON [{\"op\":\"create\",...}] ou {\"ops\":[...],\"label\":\"...\"} en argument ou sur stdin.\n",
        "free" => "agenda free [--from D] [--to D] [--min 30] [--day-start 08:00] [--day-end 20:00] [--fields F] [--format FMT]
  Calcule les créneaux libres (dates relatives supportées, ex. --from next-week --min 60).\n",
        "schema" => "agenda schema [--format json|text]
  Renvoie le schéma compact des champs, dates relatives, filtres et formats disponibles.\n",
        _ => return None,
    })
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Format {
    Text,
    Tsv,
    Jsonl,
    Json,
    Count,
}

impl Format {
    fn parse(s: &str) -> Result<Format, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "text" | "txt" | "human" => Ok(Format::Text),
            "tsv" | "table" => Ok(Format::Tsv),
            "jsonl" | "ndjson" => Ok(Format::Jsonl),
            "json" => Ok(Format::Json),
            "count" => Ok(Format::Count),
            other => Err(format!("format inconnu : {other} (attendu : text, tsv, jsonl, json, count)")),
        }
    }

    fn is_machine(self) -> bool {
        matches!(self, Format::Json | Format::Jsonl)
    }
}

pub struct Ctx {
    pub api: Api,
    pub fmt: Format,
    pub pretty: bool,
    pub fields: Option<Vec<String>>,
    pub omit_empty: Option<bool>,
    pub dir: PathBuf,
}

impl Ctx {
    fn omit_empty_or(&self, default: bool) -> bool {
        self.omit_empty.unwrap_or(default)
    }

    fn has_all_fields(&self) -> bool {
        self.fields.as_ref().map(|f| f.iter().any(|x| x == "all" || x == "*")).unwrap_or(false)
    }
}

struct CliErr {
    msg: String,
    candidates: Vec<(String, String)>,
}

impl CliErr {
    fn new(msg: impl Into<String>) -> CliErr {
        CliErr { msg: msg.into(), candidates: Vec::new() }
    }
}

impl From<String> for CliErr {
    fn from(msg: String) -> CliErr {
        CliErr::new(msg)
    }
}

impl From<&str> for CliErr {
    fn from(msg: &str) -> CliErr {
        CliErr::new(msg)
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_file() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("agenda/config")
}

/// État local à la machine (journal d'annulation, dernier rappel).
pub fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/state")).join("agenda")
}

fn expand(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(r) => home().join(r),
        None => PathBuf::from(p),
    }
}

/// Dossier agenda et provenance.
fn resolve_dir(flag: Option<String>) -> (PathBuf, &'static str) {
    if let Some(d) = flag {
        return (expand(&d), "--dir");
    }
    if let Some(d) = std::env::var("AGENDA_DIR").ok().filter(|d| !d.is_empty()) {
        return (expand(&d), "AGENDA_DIR");
    }
    if let Ok(c) = std::fs::read_to_string(config_file()) {
        for l in c.lines() {
            if let Some(d) = l.trim().strip_prefix("dir=").or_else(|| l.trim().strip_prefix("dir =")) {
                return (expand(d.trim().trim_matches('"')), "~/.config/agenda/config");
            }
        }
    }
    (home().join("agenda"), "défaut")
}

const WITH_VALUE: &[&str] = &[
    "dir",
    "from",
    "to",
    "days",
    "min",
    "day-start",
    "day-end",
    "addr",
    "token",
    "exec",
    "ntfy",
    "calendar",
    "output",
    "limit",
    "offset",
    "tz",
    "folder",
    "name",
    "kind",
    "tag",
    "status",
    "priority",
    "parent",
    "where",
    "sort",
    "due-before",
    "due-after",
    "scheduled-before",
    "scheduled-after",
    "fields",
    "format",
    "group-by",
    "label",
];

const BOOL_FLAGS: &[&str] = &[
    "json",
    "pretty",
    "omit-empty",
    "compact",
    "keep-empty",
    "all",
    "no-deferred",
    "has-url",
    "has-due",
    "actionable",
    "no-refs",
    "dry-run",
    "once",
    "quiet",
    "help",
    "version",
    "ids",
    "expand",
    "no-expand",
    "no-subs",
    "no-tasks",
    "count",
    "fuzzy",
    "no-fuzzy",
    "include-hidden",
];

struct Args {
    pos: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(raw: Vec<String>) -> Result<Args, String> {
        let mut pos = Vec::new();
        let mut flags = Vec::new();
        let mut it = raw.into_iter();
        while let Some(a) = it.next() {
            if a == "--" {
                pos.extend(it.by_ref());
                break;
            }
            if a == "-h" {
                flags.push(("help".into(), None));
                continue;
            }
            if a == "-V" {
                flags.push(("version".into(), None));
                continue;
            }
            if let Some(f) = a.strip_prefix("--") {
                if let Some((k, v)) = f.split_once('=') {
                    if !WITH_VALUE.contains(&k) {
                        return Err(format!("option inconnue ou sans valeur : --{k} (voir « agenda help »)"));
                    }
                    flags.push((k.to_string(), Some(v.to_string())));
                } else if WITH_VALUE.contains(&f) {
                    let v = it.next().ok_or_else(|| format!("valeur manquante pour --{f}"))?;
                    flags.push((f.to_string(), Some(v)));
                } else if BOOL_FLAGS.contains(&f) {
                    flags.push((f.to_string(), None));
                } else {
                    return Err(format!("option inconnue : --{f} (voir « agenda help »)"));
                }
            } else {
                pos.push(a);
            }
        }
        Ok(Args { pos, flags })
    }
    fn get(&self, k: &str) -> Option<&str> {
        self.flags.iter().rev().find(|(f, _)| f == k).and_then(|(_, v)| v.as_deref())
    }
    fn get_all(&self, k: &str) -> Vec<&str> {
        self.flags.iter().filter(|(f, _)| f == k).filter_map(|(_, v)| v.as_deref()).collect()
    }
    fn has(&self, k: &str) -> bool {
        self.flags.iter().any(|(f, _)| f == k)
    }
}

pub fn die(msg: &str) -> ExitCode {
    eprintln!("agenda : {msg}");
    ExitCode::from(1)
}

fn die_err(err: &CliErr, machine: bool) -> ExitCode {
    if machine {
        let mut j = Json::obj().set("ok", false).set("error", err.msg.as_str());
        if !err.candidates.is_empty() {
            let cands: Vec<Json> = err
                .candidates
                .iter()
                .map(|(id, title)| Json::obj().set("id", id.as_str()).set("title", title.as_str()))
                .collect();
            j.insert("candidates", cands);
        }
        eprintln!("{}", j.to_compact());
        ExitCode::from(1)
    } else {
        die(&err.msg)
    }
}

fn parse_fields(args: &Args) -> Option<Vec<String>> {
    let vals = args.get_all("fields");
    if vals.is_empty() {
        return None;
    }
    let list: Vec<String> =
        vals.into_iter().flat_map(|s| s.split(',')).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    if list.is_empty() {
        None
    } else {
        Some(list)
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let wants_machine = raw.iter().any(|a| a == "--json" || a == "--format=json" || a == "--format=jsonl")
        || raw.windows(2).any(|w| w[0] == "--format" && matches!(w[1].as_str(), "json" | "jsonl"));
    let args = match Args::parse(raw) {
        Ok(a) => a,
        Err(e) => return die_err(&CliErr::new(e), wants_machine),
    };
    if args.has("version") || args.pos.first().map(String::as_str) == Some("version") {
        println!("agenda {}", agenda_core::VERSION);
        return ExitCode::SUCCESS;
    }
    let cmd = args.pos.first().cloned().unwrap_or_else(|| "help".into());
    if args.has("help") || cmd == "help" {
        let topic = if cmd == "help" { args.pos.get(1).map(String::as_str) } else { Some(cmd.as_str()) };
        if let Some(t) = topic {
            if let Some(h) = help_cmd(t) {
                print!("{h}");
                return ExitCode::SUCCESS;
            }
            if cmd == "help" {
                return die(&format!("pas d'aide dédiée pour « {t} » (voir « agenda help »)"));
            }
        }
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }

    let fields = parse_fields(&args);
    let fmt = match args.get("format") {
        Some(f) => match Format::parse(f) {
            Ok(fm) => fm,
            Err(e) => return die_err(&CliErr::new(e), wants_machine),
        },
        None if args.has("count") => Format::Count,
        None if args.has("json") => Format::Json,
        None if fields.is_some() => Format::Tsv,
        None => Format::Text,
    };
    let pretty = args.has("pretty");
    let omit_empty = if args.has("omit-empty") || args.has("compact") {
        Some(true)
    } else if args.has("keep-empty") {
        Some(false)
    } else {
        None
    };

    if cmd == "schema" {
        let api = Api::new();
        let v = api.call_json("schema", &Json::obj()).unwrap_or_else(|_| Json::obj());
        let ctx = Ctx { api, fmt, pretty, fields, omit_empty, dir: PathBuf::new() };
        if fmt == Format::Text && args.get("format") == Some("text") {
            println!("{}", v.to_pretty());
        } else {
            println!("{}", if ctx.pretty { v.to_pretty() } else { v.to_compact() });
        }
        return ExitCode::SUCCESS;
    }

    let (dir, source) = resolve_dir(
        args.get("dir").map(str::to_string).or_else(|| (cmd == "init").then(|| args.pos.get(1).cloned()).flatten()),
    );
    let ctx = Ctx { api: Api::new(), fmt, pretty, fields, omit_empty, dir: dir.clone() };
    if let Some(tz) = args.get("tz") {
        if let Err(e) = ctx.api.call_json("set_timezone", &Json::obj().set("tz", tz)) {
            return die_err(&CliErr::new(e), ctx.fmt.is_machine());
        }
    }
    if cmd == "config" {
        let v = Json::obj()
            .set("dir", dir.to_string_lossy().to_string())
            .set("source", source)
            .set("config", config_file().to_string_lossy().to_string());
        if ctx.fmt != Format::Text {
            emit(&ctx, &v, &["dir", "source", "config"]);
        } else {
            println!("dossier : {}\nsource  : {source}\nconfig  : {}", dir.display(), config_file().display());
        }
        return ExitCode::SUCCESS;
    }
    let create = cmd == "init";
    // pas de surveillance du dossier pour une commande ponctuelle
    let watch = matches!(cmd.as_str(), "serve" | "mcp" | "remind");
    let journal =
        state_dir().join(format!("undo-{:016x}.json", agenda_core::store::hash(dir.to_string_lossy().as_bytes())));
    let open = Json::obj()
        .set("path", dir.to_string_lossy().to_string())
        .set("create", create)
        .set("watch", watch)
        .set("journal", journal.to_string_lossy().to_string());
    if let Err(e) = ctx.api.call_json("open", &open) {
        return die_err(
            &CliErr::new(format!(
                "{e}\n(dossier : {}, source : {source} ; « agenda init » pour le créer)",
                dir.display()
            )),
            ctx.fmt.is_machine(),
        );
    }
    let rest: Vec<String> = args.pos[1..].to_vec();
    let r: Result<(), CliErr> = match cmd.as_str() {
        "init" => {
            if ctx.fmt != Format::Text {
                emit(&ctx, &Json::obj().set("dir", dir.to_string_lossy().to_string()), &["dir"]);
            } else {
                println!("Dossier agenda prêt : {}", dir.display());
            }
            Ok(())
        }
        "today" => list(&ctx, &args, 1),
        "week" => list(&ctx, &args, 7),
        "list" | "ls" => list(&ctx, &args, 7),
        "tasks" => tasks(&ctx, &args),
        "folders" => folders(&ctx),
        "calendars" => calendars(&ctx),
        "query" => query(&ctx, &args, &rest.join(" ")),
        "search" => search(&ctx, &args, &rest.join(" ")),
        "show" => show(&ctx, &rest.join(" ")),
        "free" => free(&ctx, &args),
        "brief" => {
            let p = Json::obj()
                .set("days", args.get("days").and_then(|d| d.parse::<i64>().ok()).unwrap_or(7))
                .set("ids", args.has("ids"));
            call(&ctx, "brief", &p).map_err(CliErr::from).map(|v| {
                if ctx.fmt != Format::Text {
                    emit(&ctx, &v, &["text", "events", "overdue", "due_soon", "deferred", "conflicts"]);
                } else {
                    println!("{}", v.get("text").as_str().unwrap_or(""));
                }
            })
        }
        "conflicts" => call(&ctx, "conflicts", &Json::obj()).map_err(CliErr::from).map(|v| {
            if ctx.fmt != Format::Text {
                emit(&ctx, &v, &["path", "source", "original"]);
            } else if v.as_arr().is_empty() {
                println!("Aucun conflit.");
            } else {
                for c in v.as_arr() {
                    println!("{}  ({}) → {}", c.get("path").str_or(""), c.get("source").str_or(""), c.get("original").str_or(""));
                    for f in c.get("fields").as_arr() {
                        println!("   {} : « {} » / « {} »", f.get("field").str_or(""), short(f.get("original")), short(f.get("conflict")));
                    }
                }
                println!("Résolution : agenda call conflict_resolve '{{\"path\":\"…\",\"keep\":\"original\"}}' (ou dans l'application)");
            }
        }),
        "add" => add(&ctx, &rest.join(" "), args.get("folder"), args.has("dry-run")),
        "mv" | "refile" => refile(&ctx, &rest.join(" "), &args),
        "done" | "undone" => resolve(&ctx, &rest.join(" "), Some("task")).and_then(|id| {
            call(&ctx, "task_done", &Json::obj().set("id", id.as_str()).set("done", cmd == "done"))
                .map_err(CliErr::from)
                .map(|mut v| {
                    if ctx.fmt != Format::Text {
                        v.insert("id", id.as_str());
                        emit(&ctx, &project_mutation(&ctx, v), &["id", "repeated"]);
                    } else if v.get("repeated").as_bool() == Some(true) {
                        println!("✓ {id} : reportée à l'échéance suivante");
                    } else {
                        println!("✓ {id} : {}", if cmd == "done" { "terminée" } else { "rouverte" });
                    }
                })
        }),
        "rm" | "delete" => resolve(&ctx, &rest.join(" "), None).and_then(|id| {
            let mut p = Json::obj().set("id", id.as_str());
            if args.has("dry-run") {
                p.insert("dry_run", true);
            }
            call(&ctx, "delete", &p).map_err(CliErr::from).map(|mut v| {
                if ctx.fmt != Format::Text {
                    v.insert("id", id.as_str());
                    emit(&ctx, &project_mutation(&ctx, v), &["id", "dry_run", "action"]);
                } else if args.has("dry-run") {
                    println!("(dry-run) 🗑 {id} serait déplacé dans .trash/");
                } else {
                    println!("🗑 {id} déplacé dans .trash/ (agenda undo pour annuler)");
                }
            })
        }),
        "undo" | "redo" => call(&ctx, &cmd, &Json::obj()).map_err(CliErr::from).map(|v| {
            if ctx.fmt != Format::Text {
                emit(&ctx, &project_mutation(&ctx, v), &["undone", "redone", "version"]);
            } else {
                println!("↶ {}", v.get(if cmd == "undo" { "undone" } else { "redone" }).str_or(""));
            }
        }),
        "set" => set(&ctx, &rest, args.has("dry-run")),
        "batch" => batch(&ctx, &rest, &args),
        "import" => import(&ctx, &rest, args.get("calendar")),
        "export" => call(&ctx, "ics_export", &Json::obj()).map_err(CliErr::from).and_then(|v| {
            let text = v.as_str().unwrap_or("");
            match args.get("output") {
                Some(f) => std::fs::write(f, text).map_err(|e| CliErr::new(format!("{f} : {e}"))).map(|_| eprintln!("Exporté vers {f}")),
                None => {
                    print!("{text}");
                    Ok(())
                }
            }
        }),
        "sub" => sub(&ctx, &rest),
        "serve" => serve::run(ctx, args.get("addr").unwrap_or("127.0.0.1:8421"), args.get("token").map(str::to_string))
            .map_err(CliErr::from),
        "mcp" => mcp::run(&ctx).map_err(CliErr::from),
        "remind" => remind::run(&ctx, args.get("exec"), args.get("ntfy"), args.has("once"), args.has("quiet"))
            .map_err(CliErr::from),
        "call" => {
            let method = rest.first().cloned().unwrap_or_else(|| "help".into());
            let p = rest.get(1).cloned().unwrap_or_else(|| "{}".into());
            let out = ctx.api.call(&method, &p);
            match Json::parse(&out) {
                Ok(v) if v.get("ok").as_bool() == Some(true) => {
                    let res = v.get("result");
                    if ctx.fmt == Format::Text && !ctx.pretty {
                        println!("{}", res.to_pretty());
                    } else {
                        emit(&ctx, res, &[]);
                    }
                    Ok(())
                }
                Ok(v) => Err(CliErr::new(v.get("error").str_or("erreur").to_string())),
                Err(e) => Err(CliErr::new(e)),
            }
        }
        other => Err(CliErr::new(format!("commande inconnue : {other} (agenda help)"))),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => die_err(&e, fmt.is_machine()),
    }
}

pub fn call(ctx: &Ctx, m: &str, p: &Json) -> Result<Json, String> {
    ctx.api.call_json(m, p)
}

fn attach_projection(ctx: &Ctx, p: &mut Json, default_omit: bool) {
    if let Some(f) = &ctx.fields {
        p.insert("fields", f.clone());
    }
    let omit = ctx.omit_empty_or(default_omit || ctx.has_all_fields());
    if omit {
        p.insert("omit_empty", true);
    }
}

fn project_mutation(ctx: &Ctx, v: Json) -> Json {
    let Some(req) = &ctx.fields else {
        return if ctx.omit_empty_or(false) { v.omit_empty() } else { v };
    };
    if req.iter().any(|f| f == "all" || f == "*") {
        return if ctx.omit_empty_or(true) { v.omit_empty() } else { v };
    }
    let mut out = Json::obj();
    for k in req {
        let val = v.get(k).clone();
        if !ctx.omit_empty_or(false) || !val.is_empty_val() {
            out.insert(k, val);
        }
    }
    out
}

fn tsv_cell(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        Json::Num(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        Json::Str(s) => s.replace(['\t', '\r', '\n'], " "),
        Json::Arr(a) => a.iter().map(tsv_cell).collect::<Vec<_>>().join(","),
        Json::Obj(_) => v.to_compact().replace(['\t', '\r', '\n'], " "),
    }
}

fn format_tsv(v: &Json, explicit_cols: Option<&[String]>, fallback_cols: &[&str]) -> String {
    let mut rows: Vec<&Json> = Vec::new();
    match v {
        Json::Arr(a) => rows.extend(a.iter()),
        Json::Obj(_)
            if v.has("events") && v.get("events").as_arr().iter().next().is_some()
                || (v.has("events") && v.has("tasks")) =>
        {
            rows.extend(v.get("events").as_arr().iter());
            rows.extend(v.get("tasks").as_arr().iter());
        }
        Json::Obj(_) => rows.push(v),
        _ => return tsv_cell(v),
    }
    let cols: Vec<String> = match explicit_cols {
        Some(c) if !c.is_empty() && !c.iter().any(|x| x == "all" || x == "*") => c.to_vec(),
        _ => {
            let mut seen: Vec<String> = Vec::new();
            for r in &rows {
                for (k, _) in r.as_obj() {
                    if !seen.iter().any(|s| s == k.as_ref()) {
                        seen.push(k.to_string());
                    }
                }
            }
            if seen.is_empty() {
                fallback_cols.iter().map(|s| s.to_string()).collect()
            } else {
                seen
            }
        }
    };
    if cols.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    out.push_str(&cols.join("\t"));
    for r in rows {
        out.push('\n');
        let line: Vec<String> = cols.iter().map(|c| tsv_cell(r.get(c))).collect();
        out.push_str(&line.join("\t"));
    }
    out
}

fn emit(ctx: &Ctx, v: &Json, default_tsv_cols: &[&str]) {
    match ctx.fmt {
        Format::Json => {
            println!("{}", if ctx.pretty { v.to_pretty() } else { v.to_compact() });
        }
        Format::Jsonl => match v {
            Json::Arr(a) => {
                for item in a {
                    println!("{}", item.to_compact());
                }
            }
            Json::Obj(_) if v.has("events") && v.has("tasks") => {
                for item in v.get("events").as_arr() {
                    println!("{}", item.to_compact());
                }
                for item in v.get("tasks").as_arr() {
                    println!("{}", item.to_compact());
                }
            }
            _ => println!("{}", v.to_compact()),
        },
        Format::Tsv => {
            let s = format_tsv(v, ctx.fields.as_deref(), default_tsv_cols);
            if !s.is_empty() {
                println!("{s}");
            }
        }
        Format::Count => {
            let n = if let Some(c) = v.get("count").as_i64() {
                c as usize
            } else if matches!(v, Json::Arr(_)) {
                v.as_arr().len()
            } else if v.has("events") {
                v.get("events").as_arr().len() + v.get("tasks").as_arr().len()
            } else {
                1
            };
            println!("{n}");
        }
        Format::Text => {
            println!("{}", v.to_pretty());
        }
    }
}

fn short(v: &Json) -> String {
    let s = match v {
        Json::Str(s) => s.clone(),
        Json::Null => "∅".into(),
        o => o.to_string(),
    };
    let s = s.replace('\n', "⏎");
    if s.chars().count() > 50 {
        format!("{}…", s.chars().take(50).collect::<String>())
    } else {
        s
    }
}

/// Trouve un identifiant à partir d'un chemin ou d'un bout de titre.
fn resolve(ctx: &Ctx, q: &str, kind: Option<&str>) -> Result<String, CliErr> {
    let q = q.trim();
    if q.is_empty() {
        return Err(CliErr::new("identifiant manquant"));
    }
    if call(ctx, "get", &Json::obj().set("id", q).set("fields", vec!["id"])).is_ok() {
        return Ok(q.to_string());
    }
    let hits = call(ctx, "search", &Json::obj().set("q", q).set("limit", 20i64))?;
    let hits: Vec<&Json> = hits
        .as_arr()
        .iter()
        .filter(|h| kind.map(|k| h.get("kind").as_str() == Some(k)).unwrap_or(true))
        .filter(|h| !h.get("id").str_or("").starts_with("sub:"))
        .collect();
    // une tâche ouverte l'emporte sur les tâches terminées
    let open: Vec<&&Json> =
        hits.iter().filter(|h| !matches!(h.get("status").as_str(), Some("done" | "cancelled"))).collect();
    match (hits.len(), open.len()) {
        (0, _) => Err(CliErr::new(format!("rien ne correspond à « {q} »"))),
        (1, _) => Ok(hits[0].get("id").str_or("").to_string()),
        (_, 1) => Ok(open[0].get("id").str_or("").to_string()),
        _ => {
            let cands: Vec<(String, String)> = hits
                .iter()
                .take(8)
                .map(|h| (h.get("id").str_or("").to_string(), h.get("title").str_or("").to_string()))
                .collect();
            let list: Vec<String> = cands.iter().map(|(id, t)| format!("  {id}  ({t})")).collect();
            Err(CliErr { msg: format!("« {q} » est ambigu :\n{}", list.join("\n")), candidates: cands })
        }
    }
}

fn day_header(d: &str) -> String {
    agenda_core::date::Date::parse(&d[..10.min(d.len())])
        .map(|d| {
            let s = human_date(d);
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .unwrap_or_default()
}

fn list(ctx: &Ctx, args: &Args, default_days: i64) -> Result<(), CliErr> {
    let mut p = Json::obj().set("tasks", !args.has("no-tasks"));
    if let Some(f) = args.get("from") {
        p.insert("from", f);
    }
    if let Some(t) = args.get("to") {
        p.insert("to", t);
    }
    if let Some(d) = args.get("days").and_then(|d| d.parse::<i64>().ok()) {
        p.insert("days", d);
    } else if args.get("from").is_none() && args.get("to").is_none() {
        p.insert("days", default_days);
    }
    let cals = args.get_all("calendar");
    if !cals.is_empty() {
        p.insert("calendars", cals.into_iter().map(str::to_string).collect::<Vec<_>>());
    }
    if let Some(l) = args.get("limit").and_then(|l| l.parse::<i64>().ok()) {
        p.insert("limit", l);
    }
    if args.has("no-subs") {
        p.insert("include_subscriptions", false);
    }
    if args.has("include-hidden") {
        p.insert("include_hidden", true);
    }
    attach_projection(ctx, &mut p, ctx.fmt == Format::Jsonl);
    let v = call(ctx, "list", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["id", "start", "end", "title", "location"]);
        return Ok(());
    }
    let evs = v.get("events").as_arr();
    let tasks = v.get("tasks").as_arr();
    if evs.is_empty() && tasks.is_empty() {
        println!("Rien de prévu.");
    }
    let mut cur = String::new();
    for e in evs {
        let start = e.get("start").str_or("");
        let day = &start[..10.min(start.len())];
        if day != cur {
            cur = day.to_string();
            println!("\n{}", day_header(day));
        }
        let t = if e.get("all_day").as_bool() == Some(true) {
            "journée    ".to_string()
        } else {
            let end = e.get("end").str_or("");
            format!("{}–{}", &start[11..16.min(start.len())], &end[11.min(end.len())..16.min(end.len())])
        };
        let mut line = format!("  {t}  {}", e.get("title").str_or(""));
        if let Some(l) = e.get("location").as_str() {
            line.push_str(&format!("  @{l}"));
        }
        if e.get("recurring").as_bool() == Some(true) {
            line.push_str("  ↻");
        }
        println!("{line}");
    }
    if !tasks.is_empty() {
        println!("\nTâches à échéance");
        for t in tasks {
            print_task(t);
        }
    }
    Ok(())
}

fn print_task(t: &Json) {
    let mark = match t.get("status").as_str() {
        Some("done") => "✓",
        Some("doing") => "◐",
        Some("waiting") => "…",
        Some("cancelled") => "✗",
        _ => "○",
    };
    let mut line = format!("  {mark} {}", t.get("title").str_or(""));
    if let Some(d) = t.get("due").as_str() {
        line.push_str(&format!("  ({d})"));
    }
    match t.get("priority").as_str() {
        Some("high") => line.push_str("  !haute"),
        Some("low") => line.push_str("  !basse"),
        _ => {}
    }
    println!("{line}   {}", t.get("id").str_or(""));
}

fn tasks(ctx: &Ctx, args: &Args) -> Result<(), CliErr> {
    let mut p = Json::obj().set("include_done", args.has("all"));
    if args.has("no-deferred") {
        p.insert("include_deferred", false);
    }
    for (flag, key) in
        [("folder", "folder"), ("calendar", "calendar"), ("tag", "tag"), ("status", "status"), ("parent", "parent")]
    {
        if let Some(v) = args.get(flag) {
            p.insert(key, v);
        }
    }
    if let Some(l) = args.get("limit").and_then(|l| l.parse::<i64>().ok()) {
        p.insert("limit", l);
    }
    if let Some(o) = args.get("offset").and_then(|o| o.parse::<i64>().ok()) {
        p.insert("offset", o);
    }
    attach_projection(ctx, &mut p, ctx.fmt == Format::Jsonl);
    let v = call(ctx, "tasks", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["id", "status", "due", "priority", "title"]);
    } else if v.as_arr().is_empty() {
        println!("Aucune tâche ouverte.");
    } else {
        for t in v.as_arr() {
            print_task(t);
        }
    }
    Ok(())
}

fn folders(ctx: &Ctx) -> Result<(), CliErr> {
    let mut p = Json::obj();
    attach_projection(ctx, &mut p, false);
    let v = call(ctx, "folders", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["path", "count", "open_tasks"]);
    } else {
        for f in v.as_arr() {
            let path = f.get("path").str_or("");
            let count = f.get("count").as_i64().unwrap_or(0);
            let open = f.get("open_tasks").as_i64().unwrap_or(0);
            if open > 0 {
                println!("  {path:<32}  {count} élément(s), {open} tâche(s) ouverte(s)");
            } else {
                println!("  {path:<32}  {count} élément(s)");
            }
        }
    }
    Ok(())
}

fn calendars(ctx: &Ctx) -> Result<(), CliErr> {
    let mut p = Json::obj();
    attach_projection(ctx, &mut p, false);
    let v = call(ctx, "calendars", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["name", "title", "count", "readonly"]);
    } else if v.as_arr().is_empty() {
        println!("Aucun calendrier.");
    } else {
        for c in v.as_arr() {
            let ro = if c.get("readonly").as_bool() == Some(true) { " (abonnement)" } else { "" };
            println!(
                "  {:<16}  {}  ({} élément(s)){}",
                c.get("name").str_or(""),
                c.get("title").str_or(""),
                c.get("count").as_i64().unwrap_or(0),
                ro
            );
        }
    }
    Ok(())
}

fn query(ctx: &Ctx, args: &Args, text: &str) -> Result<(), CliErr> {
    let mut p = Json::obj();
    for (flag, key) in [
        ("kind", "kind"),
        ("from", "from"),
        ("to", "to"),
        ("folder", "folder"),
        ("parent", "parent"),
        ("sort", "sort"),
        ("due-before", "due_before"),
        ("due-after", "due_after"),
        ("scheduled-before", "scheduled_before"),
        ("scheduled-after", "scheduled_after"),
        ("group-by", "group_by"),
    ] {
        if let Some(v) = args.get(flag) {
            p.insert(key, v);
        }
    }
    if let Some(d) = args.get("days").and_then(|d| d.parse::<i64>().ok()) {
        p.insert("days", d);
    }
    if args.has("expand") {
        p.insert("expand", true);
    } else if args.has("no-expand") {
        p.insert("expand", false);
    }
    if args.has("no-subs") {
        p.insert("include_subscriptions", false);
    }
    if args.has("include-hidden") {
        p.insert("include_hidden", true);
    }
    if args.has("fuzzy") {
        p.insert("fuzzy", true);
    }
    for (flag, key) in [("calendar", "calendars"), ("tag", "tags"), ("status", "status"), ("priority", "priority")] {
        let vals = args.get_all(flag);
        if !vals.is_empty() {
            p.insert(key, vals.into_iter().map(str::to_string).collect::<Vec<_>>());
        }
    }
    if args.has("has-url") {
        p.insert("has_url", true);
    }
    if args.has("has-due") {
        p.insert("has_due", true);
    }
    if args.has("actionable") {
        p.insert("actionable", true);
    }
    if args.has("no-deferred") {
        p.insert("include_deferred", false);
    }
    if let Some(l) = args.get("limit").and_then(|l| l.parse::<i64>().ok()) {
        p.insert("limit", l);
    }
    if let Some(o) = args.get("offset").and_then(|o| o.parse::<i64>().ok()) {
        p.insert("offset", o);
    }
    if ctx.fmt == Format::Count {
        p.insert("count_only", true);
    }
    let wheres = args.get_all("where");
    if !wheres.is_empty() {
        let mut w = Json::obj();
        for pair in wheres {
            let (k, v) = pair.split_once('=').ok_or_else(|| format!("--where attend CHAMP=VALEUR : {pair}"))?;
            if v.is_empty() {
                w.insert(k, Json::Null);
            } else {
                w.insert(k, v);
            }
        }
        p.insert("where", w);
    }
    if !text.trim().is_empty() {
        p.insert("q", text.trim());
    }
    let default_omit = ctx.fmt == Format::Jsonl || ctx.has_all_fields();
    attach_projection(ctx, &mut p, default_omit);
    let v = call(ctx, "query", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["kind", "id", "start", "due", "status", "title"]);
    } else if args.get("group-by").is_some() {
        if v.as_arr().is_empty() {
            println!("Aucun résultat.");
        } else {
            for row in v.as_arr() {
                let k = row.get("key").str_or("(vide)");
                let k = if k.is_empty() { "(vide)" } else { k };
                println!("  {k:<24}  {}", row.get("count").as_i64().unwrap_or(0));
            }
        }
    } else if v.as_arr().is_empty() {
        println!("Aucun résultat.");
    } else {
        for item in v.as_arr() {
            if item.get("kind").as_str() == Some("task") {
                print_task(item);
            } else {
                let mut line = format!("  • {:<16}  {}", item.get("start").str_or(""), item.get("title").str_or(""));
                if let Some(u) = item.get("url").as_str() {
                    line.push_str(&format!("  <{u}>"));
                }
                println!("{line}   {}", item.get("id").str_or(""));
            }
        }
    }
    Ok(())
}

fn refile(ctx: &Ctx, q: &str, args: &Args) -> Result<(), CliErr> {
    let id = resolve(ctx, q, None)?;
    let mut p = Json::obj().set("id", id.as_str());
    if let Some(f) = args.get("folder") {
        p.insert("folder", f);
    }
    if let Some(n) = args.get("name") {
        p.insert("name", n);
    }
    if args.has("no-refs") {
        p.insert("update_refs", false);
    }
    if args.has("dry-run") {
        p.insert("dry_run", true);
    }
    let v = call(ctx, "refile", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &project_mutation(ctx, v), &["old_id", "id", "updated_refs"]);
    } else if args.has("dry-run") {
        println!("(dry-run) {id} → {}", v.get("id").str_or(""));
    } else {
        let new_id = v.get("id").str_or("");
        let refs = v.get("updated_refs").as_i64().unwrap_or(0);
        if refs > 0 {
            println!("✓ {id} → {new_id} ({refs} référence(s) mise(s) à jour)");
        } else {
            println!("✓ {id} → {new_id}");
        }
    }
    Ok(())
}

fn search(ctx: &Ctx, args: &Args, q: &str) -> Result<(), CliErr> {
    let mut p = Json::obj().set("q", q);
    if let Some(l) = args.get("limit").and_then(|l| l.parse::<i64>().ok()) {
        p.insert("limit", l);
    }
    if let Some(o) = args.get("offset").and_then(|o| o.parse::<i64>().ok()) {
        p.insert("offset", o);
    }
    if args.has("no-fuzzy") {
        p.insert("fuzzy", false);
    }
    attach_projection(ctx, &mut p, ctx.fmt == Format::Jsonl);
    let v = call(ctx, "search", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["kind", "when", "title", "id"]);
    } else if v.as_arr().is_empty() {
        println!("Aucun résultat.");
    } else {
        for h in v.as_arr() {
            let kind = if h.get("kind").as_str() == Some("task") { "tâche" } else { "évén." };
            println!(
                "  {kind}  {:<16}  {}   {}",
                h.get("when").str_or(""),
                h.get("title").str_or(""),
                h.get("id").str_or("")
            );
        }
    }
    Ok(())
}

fn show(ctx: &Ctx, q: &str) -> Result<(), CliErr> {
    let id = resolve(ctx, q, None)?;
    let mut p = Json::obj().set("id", id.as_str());
    if ctx.fmt == Format::Text && ctx.fields.is_none() {
        p.insert("fields", vec!["raw"]);
        let v = call(ctx, "get", &p)?;
        println!("# {id}\n{}", v.get("raw").as_str().unwrap_or(""));
        return Ok(());
    }
    if let Some(f) = &ctx.fields {
        p.insert("fields", f.clone());
        let omit = ctx.omit_empty_or(ctx.has_all_fields());
        if omit {
            p.insert("omit_empty", true);
        }
    } else {
        // en mode machine sans --fields : tous les champs parsés + body + extra + rev, sans dupliquer raw
        p.insert("fields", vec!["all"]);
        if ctx.omit_empty_or(true) {
            p.insert("omit_empty", true);
        }
    }
    let v = call(ctx, "get", &p)?;
    emit(ctx, &v, &["id", "title", "status", "due", "start"]);
    Ok(())
}

fn free(ctx: &Ctx, args: &Args) -> Result<(), CliErr> {
    let mut p = Json::obj();
    for (flag, key) in [("from", "from"), ("to", "to"), ("day-start", "day_start"), ("day-end", "day_end")] {
        if let Some(v) = args.get(flag) {
            p.insert(key, v);
        }
    }
    if let Some(m) = args.get("min").and_then(|m| m.parse::<i64>().ok()) {
        p.insert("min", m);
    }
    attach_projection(ctx, &mut p, false);
    let v = call(ctx, "free", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["start", "end", "minutes"]);
        return Ok(());
    }
    let mut cur = String::new();
    for s in v.as_arr() {
        let a = s.get("start").str_or("");
        let b = s.get("end").str_or("");
        if a[..10] != cur {
            cur = a[..10].to_string();
            println!("{}", day_header(&cur));
        }
        let m = s.get("minutes").as_i64().unwrap_or(0);
        println!("  {}–{}  ({}h{:02})", &a[11..16], &b[11..16], m / 60, m % 60);
    }
    if v.as_arr().is_empty() {
        println!("Aucun créneau libre.");
    }
    Ok(())
}

fn add(ctx: &Ctx, text: &str, folder: Option<&str>, dry: bool) -> Result<(), CliErr> {
    if text.trim().is_empty() {
        return Err(CliErr::new("texte manquant : agenda add \"Dentiste vendredi 14h-15h\""));
    }
    let preview = call(ctx, "parse", &Json::obj().set("text", text))?;
    if dry {
        if ctx.fmt != Format::Text {
            emit(ctx, &project_mutation(ctx, preview), &["kind", "summary"]);
        } else {
            println!("{}", preview.get("summary").str_or(""));
            println!("{}", preview.get("fields").to_pretty());
        }
        return Ok(());
    }
    let mut p = Json::obj().set("text", text);
    if let Some(f) = folder {
        p.insert("folder", f);
    }
    let v = call(ctx, "add", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &project_mutation(ctx, v), &["id", "kind", "summary"]);
    } else {
        println!("✓ {}\n  {}", v.get("summary").str_or(""), v.get("id").str_or(""));
    }
    Ok(())
}

fn set(ctx: &Ctx, rest: &[String], dry: bool) -> Result<(), CliErr> {
    let (id_part, pairs): (Vec<&String>, Vec<&String>) = rest.iter().partition(|a| !a.contains('='));
    let id = resolve(ctx, &id_part.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" "), None)?;
    let mut fields = Json::obj();
    for p in pairs {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        let val = if v.is_empty() {
            Json::Null
        } else if matches!(k, "tags" | "alarm" | "except" | "links") && v != "none" {
            Json::from(v.split(',').map(|x| x.trim().to_string()).collect::<Vec<_>>())
        } else {
            Json::from(v)
        };
        fields.insert(k, val);
    }
    let mut params = Json::obj().set("id", id.as_str()).set("fields", fields);
    if dry {
        params.insert("dry_run", true);
    }
    let v = call(ctx, "update", &params)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &project_mutation(ctx, v), &["id", "rev", "dry_run"]);
    } else if dry {
        println!("(dry-run) {id} serait modifié : {}", v.get("fields").to_compact());
    } else {
        println!("✓ {id} modifié");
        for c in v.get("conflicts").as_arr() {
            println!("  ⚠ conflit sur « {} » : la version externe est conservée", c.str_or(""));
        }
    }
    Ok(())
}

fn batch(ctx: &Ctx, rest: &[String], args: &Args) -> Result<(), CliErr> {
    let raw = match rest.first().map(String::as_str) {
        None | Some("-") => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map_err(|e| CliErr::new(format!("stdin : {e}")))?;
            s
        }
        Some(_) => rest.join(" "),
    };
    let parsed = Json::parse(&raw).map_err(CliErr::from)?;
    let mut p = match parsed {
        Json::Arr(ops) => Json::obj().set("ops", ops),
        Json::Obj(_) if parsed.has("ops") => parsed,
        _ => return Err(CliErr::new("batch attend un tableau JSON [...] ou {\"ops\":[...]}")),
    };
    if let Some(l) = args.get("label") {
        p.insert("label", l);
    }
    if args.has("dry-run") {
        p.insert("dry_run", true);
    }
    let v = call(ctx, "batch", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &project_mutation(ctx, v), &["count", "undo", "dry_run"]);
    } else if args.has("dry-run") {
        println!("(dry-run) lot valide : {} opération(s)", v.get("count").as_i64().unwrap_or(0));
    } else {
        println!(
            "✓ {} opération(s) exécutée(s) (undo : {})",
            v.get("count").as_i64().unwrap_or(0),
            v.get("undo").str_or("")
        );
        for r in v.get("results").as_arr() {
            if let Some(id) = r.get("id").as_str() {
                println!("  {id}");
            }
        }
    }
    Ok(())
}

fn import(ctx: &Ctx, rest: &[String], calendar: Option<&str>) -> Result<(), CliErr> {
    let f = rest.first().ok_or("fichier .ics manquant")?;
    let text = std::fs::read_to_string(f).map_err(|e| format!("{f} : {e}"))?;
    let mut p = Json::obj().set("text", text);
    if let Some(c) = calendar {
        p.insert("calendar", c);
    }
    let v = call(ctx, "ics_import", &p)?;
    if ctx.fmt != Format::Text {
        emit(ctx, &v, &["created", "skipped"]);
    } else {
        println!(
            "{} élément(s) importé(s), {} déjà présent(s).",
            v.get("created").as_i64().unwrap_or(0),
            v.get("skipped").as_i64().unwrap_or(0)
        );
        for e in v.get("errors").as_arr() {
            println!("  ⚠ {}", e.str_or(""));
        }
    }
    Ok(())
}

fn sub(ctx: &Ctx, rest: &[String]) -> Result<(), CliErr> {
    match rest.first().map(String::as_str) {
        Some("add") => {
            let name = rest.get(1).ok_or("nom manquant")?;
            let url = rest.get(2).ok_or("URL manquante")?;
            if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("webcal://")) {
                return Err(CliErr::new("l'URL doit commencer par https://, http:// ou webcal://"));
            }
            call(
                ctx,
                "calendar_save",
                &Json::obj()
                    .set("name", name.as_str())
                    .set("fields", Json::obj().set("title", name.as_str()).set("url", url.as_str())),
            )?;
            println!("Abonnement « {name} » ajouté. Téléchargement…");
            sub_update(ctx)
        }
        Some("update") | None => sub_update(ctx),
        Some(o) => Err(CliErr::new(format!("sous-commande inconnue : sub {o}"))),
    }
}

fn sub_update(ctx: &Ctx) -> Result<(), CliErr> {
    let r = fetch::update_subscriptions(&ctx.api);
    if ctx.fmt != Format::Text {
        emit(ctx, &r, &["name", "events", "error"]);
    } else {
        for x in r.as_arr() {
            match x.get("error").as_str() {
                Some(e) => println!("  ✗ {} : {e}", x.get("name").str_or("")),
                None => println!(
                    "  ✓ {} : {} événement(s)",
                    x.get("name").str_or(""),
                    x.get("events").as_i64().unwrap_or(0)
                ),
            }
        }
        if r.as_arr().is_empty() {
            println!("Aucun abonnement (agenda sub add NOM URL).");
        }
    }
    Ok(())
}

/// Instant lisible d'une valeur de fichier.
pub fn when_label(s: &str) -> String {
    match When::parse(s) {
        Some(When::Date(d)) => human_date(d),
        Some(When::Local(dt)) => format!("{} à {}", human_date(dt.date), dt.hm()),
        _ => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_strict_et_formats() {
        assert!(Args::parse(vec!["today".into(), "--flag-inconnu".into()]).is_err());
        assert!(Args::parse(vec!["query".into(), "--limit".into()]).is_err());
        let a = Args::parse(vec![
            "query".into(),
            "--kind".into(),
            "task".into(),
            "--fields=title,due".into(),
            "--format".into(),
            "tsv".into(),
        ])
        .unwrap();
        assert_eq!(a.get("kind"), Some("task"));
        assert_eq!(parse_fields(&a).unwrap(), vec!["title", "due"]);
        assert_eq!(Format::parse(a.get("format").unwrap()).unwrap(), Format::Tsv);
    }

    #[test]
    fn tsv_formatage() {
        let arr = Json::Arr(vec![
            Json::obj().set("title", "Maths\tspé").set("due", "2026-12-01"),
            Json::obj().set("title", "Philo").set("due", Json::Null),
        ]);
        let cols = vec!["title".to_string(), "due".to_string()];
        let out = format_tsv(&arr, Some(&cols), &[]);
        assert_eq!(out, "title\tdue\nMaths spé\t2026-12-01\nPhilo\t");
    }
}
