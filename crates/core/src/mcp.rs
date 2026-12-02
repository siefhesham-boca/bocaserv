//! MCP servers: a catalog of the servers developers connect most, and connecting one to Claude Code, Codex, Cursor or
//! a project's `.mcp.json`. Hosted servers are added by address (each tool signs in itself); local ones run through
//! BocaServ's npx with the keys you enter. BocaServ's own services (databases, Redis) and projects (Laravel Boost,
//! files) come filled in.
//!
//! Keys you enter are kept in `<home>/mcp/keys.toml` (0600) so you don't type them again. A project's `.mcp.json` is
//! usually committed, so servers that need a key can't be written there.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;

use crate::tools::Tool;
use crate::{paths, services, sites};

#[derive(Clone, Copy)]
enum How {
    /// A hosted server at this address.
    Remote(&'static str),
    /// `npx -y <package> <args…>`.
    Npx(&'static str, &'static [&'static str]),
    /// DBHub for a project's database, from its .env.
    Database,
    /// BocaServ's Redis.
    Redis,
    /// One project's files.
    Files,
    /// Laravel Boost in one project (`php artisan boost:mcp`).
    Boost,
}

struct Entry {
    id: &'static str,
    name: &'static str,
    group: &'static str,
    about: &'static str,
    how: How,
    /// Environment variables it needs: (name, what to enter).
    keys: &'static [(&'static str, &'static str)],
}

const fn e(
    id: &'static str,
    name: &'static str,
    group: &'static str,
    about: &'static str,
    how: How,
) -> Entry {
    Entry {
        id,
        name,
        group,
        about,
        how,
        keys: &[],
    }
}
const fn k(
    id: &'static str,
    name: &'static str,
    group: &'static str,
    about: &'static str,
    how: How,
    keys: &'static [(&'static str, &'static str)],
) -> Entry {
    Entry {
        id,
        name,
        group,
        about,
        how,
        keys,
    }
}

use How::*;
const BOCA: &str = "Your BocaServ projects";
const BROWSER: &str = "Browser and testing";
const CODE: &str = "Code, docs and search";
const WORK: &str = "Issues, docs and chat";
const CLOUD: &str = "Cloud, hosting and databases";
const PAY: &str = "Payments and commerce";
const DESIGN: &str = "Design";
const DATA: &str = "Monitoring and analytics";

#[rustfmt::skip]
const CATALOG: &[Entry] = &[
    e("database", "Database", BOCA, "Lets the AI read a project's database (MySQL, MariaDB or PostgreSQL, from its .env): tables, columns and queries.", Database),
    e("laravel-boost", "Laravel Boost", BOCA, "Laravel's own MCP: routes, config, logs, Tinker, database schema and version-matched docs for one project.", Boost),
    e("redis", "Redis", BOCA, "Read and write keys in BocaServ's Redis (cache, sessions, queues).", Redis),
    e("filesystem", "Project files", BOCA, "Read and edit files in one project folder only.", Files),

    e("playwright", "Playwright", BROWSER, "Drives a real browser: open pages, click, fill forms, take screenshots.", Npx("@playwright/mcp@latest", &[])),
    e("chrome-devtools", "Chrome DevTools", BROWSER, "Console, network requests, performance traces and screenshots from Chrome.", Npx("chrome-devtools-mcp@latest", &[])),
    e("browserbase", "Browserbase", BROWSER, "Cloud browsers for scraping and testing.", Remote("https://mcp.browserbase.com/mcp")),
    e("jam", "Jam", BROWSER, "Bug reports with console logs, network requests and video.", Remote("https://mcp.jam.dev/mcp")),

    e("github", "GitHub", CODE, "Repositories, issues, pull requests, Actions and code search.", Remote("https://api.githubcopilot.com/mcp/")),
    e("gitlab", "GitLab", CODE, "Projects, issues, merge requests and pipelines.", Remote("https://gitlab.com/api/v4/mcp")),
    e("context7", "Context7", CODE, "Current docs and code examples for thousands of libraries.", Remote("https://mcp.context7.com/mcp")),
    e("deepwiki", "DeepWiki", CODE, "Ask questions about any public GitHub repository.", Remote("https://mcp.deepwiki.com/mcp")),
    e("semgrep", "Semgrep", CODE, "Scan code for security issues.", Remote("https://mcp.semgrep.ai/mcp")),
    e("socket", "Socket", CODE, "Check npm, PyPI and Composer packages for supply-chain risk.", Remote("https://mcp.socket.dev/")),
    e("exa", "Exa", CODE, "Web and code search made for AI.", Remote("https://mcp.exa.ai/mcp")),
    e("tavily", "Tavily", CODE, "Web search and page extraction.", Remote("https://mcp.tavily.com/mcp")),
    k("brave-search", "Brave Search", CODE, "Web, news and image search.", Npx("@brave/brave-search-mcp-server", &[]), &[("BRAVE_API_KEY", "Brave Search API key")]),
    k("firecrawl", "Firecrawl", CODE, "Turn websites into clean text for the AI.", Npx("firecrawl-mcp", &[]), &[("FIRECRAWL_API_KEY", "Firecrawl API key")]),
    e("memory", "Memory", CODE, "A small knowledge graph the AI keeps between sessions.", Npx("@modelcontextprotocol/server-memory", &[])),
    e("sequential-thinking", "Sequential thinking", CODE, "Step-by-step reasoning for hard problems.", Npx("@modelcontextprotocol/server-sequential-thinking", &[])),
    e("postman", "Postman", CODE, "Your Postman collections, environments and APIs.", Remote("https://mcp.postman.com/mcp")),
    e("mui", "Material UI", CODE, "Material UI's docs and component examples.", Npx("@mui/mcp@latest", &[])),
    e("shopify-dev", "Shopify Dev", CODE, "Shopify's API docs and GraphQL schema.", Npx("@shopify/dev-mcp@latest", &[])),

    e("linear", "Linear", WORK, "Issues, projects and comments.", Remote("https://mcp.linear.app/mcp")),
    e("atlassian", "Jira and Confluence", WORK, "Jira issues and Confluence pages.", Remote("https://mcp.atlassian.com/v1/mcp")),
    e("notion", "Notion", WORK, "Pages and databases.", Remote("https://mcp.notion.com/mcp")),
    e("slack", "Slack", WORK, "Read and send messages, search channels.", Remote("https://mcp.slack.com/mcp")),
    e("clickup", "ClickUp", WORK, "Tasks, docs and spaces.", Remote("https://mcp.clickup.com/mcp")),
    e("monday", "monday.com", WORK, "Boards and items.", Remote("https://mcp.monday.com/mcp")),
    e("intercom", "Intercom", WORK, "Conversations and contacts.", Remote("https://mcp.intercom.com/mcp")),
    e("hubspot", "HubSpot", WORK, "CRM contacts, companies and deals.", Remote("https://mcp.hubspot.com/")),
    e("zapier", "Zapier", WORK, "Thousands of apps through your Zapier actions.", Remote("https://mcp.zapier.com/api/mcp/mcp")),

    e("vercel", "Vercel", CLOUD, "Projects, deployments and logs.", Remote("https://mcp.vercel.com")),
    e("netlify", "Netlify", CLOUD, "Sites, deploys and forms.", Npx("@netlify/mcp", &[])),
    e("cloudflare-docs", "Cloudflare docs", CLOUD, "Cloudflare's documentation.", Remote("https://docs.mcp.cloudflare.com/mcp")),
    e("cloudflare-bindings", "Cloudflare Workers", CLOUD, "Workers, KV, R2 and D1 in your account.", Remote("https://bindings.mcp.cloudflare.com/mcp")),
    e("supabase", "Supabase", CLOUD, "Projects, database, edge functions and logs.", Remote("https://mcp.supabase.com/mcp")),
    e("neon", "Neon", CLOUD, "Serverless Postgres projects and branches.", Remote("https://mcp.neon.tech/mcp")),
    e("prisma", "Prisma Postgres", CLOUD, "Prisma Postgres databases and migrations.", Remote("https://mcp.prisma.io/mcp")),
    e("render", "Render", CLOUD, "Services, deploys and logs.", Remote("https://mcp.render.com/mcp")),
    e("railway", "Railway", CLOUD, "Projects, services and deployments.", Remote("https://mcp.railway.com")),
    k("heroku", "Heroku", CLOUD, "Apps, dynos, add-ons and logs.", Npx("@heroku/mcp-server", &[]), &[("HEROKU_API_KEY", "Heroku API key")]),
    e("kubernetes", "Kubernetes", CLOUD, "Pods, deployments and logs through your kubeconfig.", Npx("mcp-server-kubernetes", &[])),
    e("azure", "Azure", CLOUD, "Azure resources through your az login.", Npx("@azure/mcp@latest", &["server", "start"])),
    e("gcloud", "Google Cloud", CLOUD, "Google Cloud through your gcloud login.", Npx("@google-cloud/gcloud-mcp", &[])),
    e("pulumi", "Pulumi", CLOUD, "Infrastructure as code: stacks and resources.", Npx("@pulumi/mcp-server@latest", &["stdio"])),
    k("mongodb", "MongoDB", CLOUD, "Collections, queries and indexes in a MongoDB or Atlas database.", Npx("mongodb-mcp-server", &[]), &[("MDB_MCP_CONNECTION_STRING", "Connection string (mongodb://…)")]),
    e("huggingface", "Hugging Face", CLOUD, "Models, datasets and Spaces.", Remote("https://huggingface.co/mcp")),

    e("stripe", "Stripe", PAY, "Customers, payments, subscriptions and Stripe's docs.", Remote("https://mcp.stripe.com")),
    e("paypal", "PayPal", PAY, "Orders, invoices and payments.", Remote("https://mcp.paypal.com/mcp")),

    e("figma", "Figma", DESIGN, "Designs, variables and components from Figma.", Remote("https://mcp.figma.com/mcp")),
    e("canva", "Canva", DESIGN, "Designs in your Canva account.", Remote("https://mcp.canva.com/mcp")),
    e("webflow", "Webflow", DESIGN, "Sites, CMS collections and pages.", Remote("https://mcp.webflow.com/mcp")),
    e("wix", "Wix", DESIGN, "Wix sites and their data.", Remote("https://mcp.wix.com/mcp")),

    e("sentry", "Sentry", DATA, "Errors, issues and releases.", Remote("https://mcp.sentry.dev/mcp")),
    e("posthog", "PostHog", DATA, "Product analytics, feature flags and experiments.", Remote("https://mcp.posthog.com/mcp")),
    e("apify", "Apify", DATA, "Run scrapers and automation actors.", Remote("https://mcp.apify.com")),
];

/// One catalog entry, for the app and the CLI.
#[derive(Debug, Serialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub group: String,
    pub about: String,
    /// "remote", "local", "database", "redis", "files" or "boost".
    pub kind: String,
    pub url: Option<String>,
    pub keys: Vec<(String, String)>,
}

pub fn catalog() -> Vec<Server> {
    CATALOG
        .iter()
        .map(|c| Server {
            id: c.id.into(),
            name: c.name.into(),
            group: c.group.into(),
            about: c.about.into(),
            kind: match c.how {
                Remote(_) => "remote",
                Npx(..) => "local",
                Database => "database",
                Redis => "redis",
                Files => "files",
                Boost => "boost",
            }
            .into(),
            url: match c.how {
                Remote(u) => Some(u.into()),
                _ => None,
            },
            keys: c
                .keys
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        })
        .collect()
}

/// Where a server can be connected.
pub const TARGETS: [&str; 4] = ["claude", "codex", "cursor", "project"];

/// What to connect: the catalog id, where, and the choices some servers need.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Request {
    pub id: String,
    pub targets: Vec<String>,
    /// A BocaServ site name (its database, Laravel Boost, project files, and the project target).
    pub site: String,
    /// Values for the entry's keys; empty ones are taken from what you saved before.
    pub keys: BTreeMap<String, String>,
}

/// The launch spec written into each tool's config.
#[derive(Debug, PartialEq)]
enum Spec {
    Http(String),
    Stdio {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
    },
}

fn keys_file() -> PathBuf {
    paths::home().join("mcp").join("keys.toml")
}

/// Saved keys, per server id.
fn saved_keys() -> BTreeMap<String, BTreeMap<String, String>> {
    fs::read_to_string(keys_file())
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

/// Which keys are saved for each server (names only, never the values).
pub fn saved_key_names() -> BTreeMap<String, Vec<String>> {
    saved_keys()
        .into_iter()
        .map(|(id, m)| (id, m.into_keys().collect()))
        .collect()
}

fn save_keys(all: &BTreeMap<String, BTreeMap<String, String>>) -> Result<()> {
    let f = keys_file();
    fs::create_dir_all(f.parent().unwrap())?;
    fs::write(&f, toml::to_string(all)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&f, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn exe(name: &str) -> String {
    let shim = crate::shims::bin_dir().join(crate::proc::exe(name));
    if shim.is_file() {
        return shim.display().to_string();
    }
    crate::monitor::which(name)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| name.into())
}

fn site(name: &str) -> Result<sites::Site> {
    sites::list()?
        .into_iter()
        .find(|s| s.name == name)
        .ok_or_else(|| anyhow!("pick a project first"))
}

/// Percent-encode a user name or password for a connection URL.
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// DBHub's connection address for a Laravel project's `.env` (DB_CONNECTION, DB_HOST, DB_PORT, DB_DATABASE,
/// DB_USERNAME, DB_PASSWORD). A missing port is BocaServ's port for that engine.
fn dsn(env: &BTreeMap<String, String>, cfg: &sites::Config) -> Result<String> {
    let get = |k: &str| env.get(k).map(String::as_str).filter(|v| !v.is_empty());
    let (scheme, tool) = match get("DB_CONNECTION").unwrap_or("mysql") {
        "pgsql" => ("postgres", Tool::Postgres),
        "mariadb" => ("mariadb", Tool::Mariadb),
        "mysql" => ("mysql", Tool::Mysql),
        other => bail!("DB_CONNECTION={other} is not MySQL, MariaDB or PostgreSQL"),
    };
    let db = get("DB_DATABASE").ok_or_else(|| anyhow!("DB_DATABASE is not set"))?;
    let host = match get("DB_HOST").unwrap_or("127.0.0.1") {
        "localhost" => "127.0.0.1",
        h => h,
    };
    let port = get("DB_PORT")
        .map(str::to_string)
        .unwrap_or_else(|| services::port(tool, cfg).to_string());
    let user = enc(get("DB_USERNAME").unwrap_or(if tool == Tool::Postgres {
        "postgres"
    } else {
        "root"
    }));
    let auth = match get("DB_PASSWORD") {
        Some(p) => format!("{user}:{}", enc(p)),
        None => user,
    };
    Ok(format!(
        "{scheme}://{auth}@{host}:{port}/{}?sslmode=disable",
        enc(db)
    ))
}

/// The config name and launch spec for `r`.
fn spec(r: &Request) -> Result<(String, Spec, bool)> {
    let entry = CATALOG
        .iter()
        .find(|c| c.id == r.id)
        .ok_or_else(|| anyhow!("no MCP server {}", r.id))?;
    let mut saved = saved_keys();
    let mine = saved.entry(r.id.clone()).or_default();
    for (name, _) in entry.keys {
        if let Some(v) = r
            .keys
            .get(*name)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
        {
            mine.insert(name.to_string(), v.to_string());
        }
    }
    let env: BTreeMap<String, String> = entry
        .keys
        .iter()
        .map(|(name, label)| {
            mine.get(*name)
                .map(|v| (name.to_string(), v.clone()))
                .ok_or_else(|| anyhow!("enter the {label}"))
        })
        .collect::<Result<_>>()?;
    if !entry.keys.is_empty() {
        save_keys(&saved)?;
    }
    let has_secret = !env.is_empty();
    let npx = |pkg: &str, args: &[&str], env: BTreeMap<String, String>| {
        let npx = exe("npx");
        let args = ["-y", pkg]
            .into_iter()
            .chain(args.iter().copied())
            .map(str::to_string);
        // Windows: AI tools start servers without a shell, and a .cmd launcher needs one.
        if npx.to_lowercase().ends_with(".cmd") {
            Spec::Stdio {
                command: "cmd".into(),
                args: ["/c".to_string(), npx].into_iter().chain(args).collect(),
                env,
            }
        } else {
            Spec::Stdio {
                command: npx,
                args: args.collect(),
                env,
            }
        }
    };
    let cfg = sites::load()?;
    Ok(match entry.how {
        Remote(url) => (r.id.clone(), Spec::Http(url.into()), false),
        Npx(pkg, args) => (r.id.clone(), npx(pkg, args, env), has_secret),
        Database => {
            let s = site(&r.site)?;
            let dsn = dsn(&crate::db::read_env(&s.path), &cfg)
                .with_context(|| format!("reading the database settings in {}/.env", s.name))?;
            // A password in the address makes it a secret: it can't go in a committed .mcp.json.
            let secret = dsn.split_once("://").is_some_and(|(_, rest)| {
                rest.split('@').next().is_some_and(|who| who.contains(':'))
            });
            (
                format!("db-{}", s.name),
                npx(
                    "@bytebase/dbhub@latest",
                    &["--transport", "stdio", "--dsn", &dsn],
                    env,
                ),
                secret,
            )
        }
        Redis => {
            let url = format!("redis://127.0.0.1:{}", services::port(Tool::Redis, &cfg));
            (
                r.id.clone(),
                npx("@modelcontextprotocol/server-redis", &[&url], env),
                false,
            )
        }
        Files => {
            let s = site(&r.site)?;
            let dir = s.path.display().to_string();
            (
                format!("files-{}", s.name),
                npx("@modelcontextprotocol/server-filesystem", &[&dir], env),
                false,
            )
        }
        Boost => {
            let s = site(&r.site)?;
            if !s.path.join("vendor/laravel/boost").is_dir() {
                bail!(
                    "{} doesn't have Laravel Boost yet: run `composer require laravel/boost --dev` in it",
                    s.name
                );
            }
            let artisan = s.path.join("artisan").display().to_string();
            let spec = Spec::Stdio {
                command: exe("php"),
                args: vec![artisan, "boost:mcp".into()],
                env,
            };
            (format!("laravel-boost-{}", s.name), spec, false)
        }
    })
}

/// The JSON Claude Code, Cursor and `.mcp.json` use for one server.
fn json(spec: &Spec) -> serde_json::Value {
    match spec {
        Spec::Http(url) => serde_json::json!({ "type": "http", "url": url }),
        Spec::Stdio { command, args, env } if env.is_empty() => {
            serde_json::json!({ "type": "stdio", "command": command, "args": args })
        }
        Spec::Stdio { command, args, env } => {
            serde_json::json!({ "type": "stdio", "command": command, "args": args, "env": env })
        }
    }
}

/// For a project's `.mcp.json`, which teammates share: `php` / `npx` by name and paths inside the project made
/// relative, instead of this Mac's absolute paths. Laravel Boost and project files keep the names their own
/// installers use.
fn portable(name: &str, spec: &Spec, dir: &Path) -> (String, Spec) {
    let name = match name {
        n if n.starts_with("laravel-boost-") => "laravel-boost".to_string(),
        n if n.starts_with("files-") => "files".to_string(),
        n => n.to_string(),
    };
    let spec = match spec {
        Spec::Http(u) => Spec::Http(u.clone()),
        Spec::Stdio { command, args, env } => Spec::Stdio {
            command: Path::new(command)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| command.clone()),
            args: args
                .iter()
                .map(|a| match Path::new(a).strip_prefix(dir) {
                    Ok(rel) if rel.as_os_str().is_empty() => ".".into(),
                    Ok(rel) => rel.display().to_string(),
                    Err(_) => a.clone(),
                })
                .collect(),
            env: env.clone(),
        },
    };
    (name, spec)
}

fn cursor_file() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_default()
        .join(".cursor")
        .join("mcp.json")
}

/// Add (`Some`) or remove (`None`) `name` in an `mcpServers` JSON file, keeping everything else in it.
/// The file's own key order, indent and final newline are kept, so the diff is only the server that changed.
fn edit_json(file: &Path, name: &str, value: Option<serde_json::Value>) -> Result<()> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let mut doc: serde_json::Value = if text.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(&text)
            .with_context(|| format!("{} is not valid JSON", file.display()))?
    };
    let indent: String = text
        .lines()
        .nth(1)
        .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').collect())
        .filter(|i: &String| !i.is_empty())
        .unwrap_or_else(|| "  ".into());
    let servers = doc
        .as_object_mut()
        .ok_or_else(|| anyhow!("{} is not a JSON object", file.display()))?
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    let servers = servers
        .as_object_mut()
        .ok_or_else(|| anyhow!("mcpServers in {} is not an object", file.display()))?;
    match value {
        Some(v) => {
            servers.insert(name.into(), v);
        }
        None => {
            servers.shift_remove(name);
        }
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut out = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    serde::Serialize::serialize(
        &doc,
        &mut serde_json::Serializer::with_formatter(&mut out, fmt),
    )?;
    if text.is_empty() || text.ends_with('\n') {
        out.push(b'\n');
    }
    fs::write(file, out)?;
    Ok(())
}

fn cli(name: &str) -> Result<PathBuf> {
    crate::monitor::which(name).ok_or_else(|| anyhow!("{name} is not installed"))
}

fn run(mut cmd: Command, what: &str) -> Result<()> {
    let out = cmd.output().with_context(|| format!("running {what}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err.trim();
        bail!(
            "{what} failed: {}",
            if msg.is_empty() {
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            } else {
                msg.to_string()
            }
        );
    }
    Ok(())
}

fn add_to(
    target: &str,
    name: &str,
    spec: &Spec,
    secret: bool,
    project: Option<&Path>,
) -> Result<()> {
    match target {
        "claude" => {
            let _ = remove_from("claude", name, None);
            let mut cmd = Command::new(cli("claude")?);
            cmd.args([
                "mcp",
                "add-json",
                "-s",
                "user",
                name,
                &json(spec).to_string(),
            ]);
            run(cmd, "claude mcp add-json")
        }
        "codex" => {
            let _ = remove_from("codex", name, None);
            let mut cmd = Command::new(cli("codex")?);
            cmd.args(["mcp", "add", name]);
            match spec {
                Spec::Http(url) => {
                    cmd.args(["--url", url]);
                }
                Spec::Stdio { command, args, env } => {
                    for (k, v) in env {
                        cmd.arg("--env").arg(format!("{k}={v}"));
                    }
                    cmd.arg("--").arg(command).args(args);
                }
            }
            run(cmd, "codex mcp add")
        }
        "cursor" => edit_json(&cursor_file(), name, Some(json(spec))),
        "project" => {
            if secret {
                bail!(
                    "this server needs a key, and a project's .mcp.json is usually committed: connect it to Claude Code, Codex or Cursor instead"
                );
            }
            let dir = project.ok_or_else(|| anyhow!("pick a project first"))?;
            let (name, spec) = portable(name, spec, dir);
            edit_json(&dir.join(".mcp.json"), &name, Some(json(&spec)))
        }
        t => bail!("unknown place {t} (claude, codex, cursor or project)"),
    }
}

fn remove_from(target: &str, name: &str, project: Option<&Path>) -> Result<()> {
    match target {
        "claude" => {
            let mut cmd = Command::new(cli("claude")?);
            cmd.args(["mcp", "remove", "-s", "user", name]);
            run(cmd, "claude mcp remove")
        }
        "codex" => {
            let mut cmd = Command::new(cli("codex")?);
            cmd.args(["mcp", "remove", name]);
            run(cmd, "codex mcp remove")
        }
        "cursor" => edit_json(&cursor_file(), name, None),
        "project" => edit_json(
            &project
                .ok_or_else(|| anyhow!("pick a project first"))?
                .join(".mcp.json"),
            name,
            None,
        ),
        t => bail!("unknown place {t}"),
    }
}

/// Connect a server to each target. Returns the name it was saved under.
pub fn connect(r: &Request) -> Result<String> {
    if r.targets.is_empty() {
        bail!("pick where to connect it (Claude Code, Codex, Cursor or a project)");
    }
    let (name, spec, secret) = spec(r)?;
    let project = if r.targets.iter().any(|t| t == "project") {
        Some(site(&r.site)?.path)
    } else {
        None
    };
    let mut failed = Vec::new();
    for t in &r.targets {
        if let Err(e) = add_to(t, &name, &spec, secret, project.as_deref()) {
            failed.push(format!("{t}: {e:#}"));
        }
    }
    if !failed.is_empty() {
        bail!("{}", failed.join("\n"));
    }
    Ok(name)
}

/// A server connected somewhere: its name, where, and the project for `.mcp.json`.
#[derive(Debug, Serialize, PartialEq)]
pub struct Connected {
    pub name: String,
    pub target: String,
    pub site: Option<String>,
}

fn json_names(file: &Path) -> Vec<String> {
    fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            v["mcpServers"]
                .as_object()
                .map(|m| m.keys().cloned().collect())
        })
        .unwrap_or_default()
}

/// Every MCP server connected to Claude Code (user scope), Codex, Cursor or a BocaServ project's `.mcp.json`.
pub fn connected() -> Vec<Connected> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut out = Vec::new();
    let mut add = |names: Vec<String>, target: &str, site: Option<&str>| {
        out.extend(names.into_iter().map(|name| Connected {
            name,
            target: target.into(),
            site: site.map(Into::into),
        }));
    };
    add(json_names(&home.join(".claude.json")), "claude", None);
    let codex: toml::Table = fs::read_to_string(home.join(".codex/config.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    add(
        codex
            .get("mcp_servers")
            .and_then(|v| v.as_table())
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default(),
        "codex",
        None,
    );
    add(json_names(&cursor_file()), "cursor", None);
    for s in sites::list().unwrap_or_default() {
        add(
            json_names(&s.path.join(".mcp.json")),
            "project",
            Some(&s.name),
        );
    }
    out
}

pub fn disconnect(name: &str, target: &str, site_name: Option<&str>) -> Result<()> {
    let project = match site_name {
        Some(n) => Some(site(n)?.path),
        None => None,
    };
    remove_from(target, name, project.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsn_from_laravel_env() {
        let cfg = sites::Config::default();
        let env = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        assert_eq!(
            dsn(
                &env(&[
                    ("DB_CONNECTION", "mysql"),
                    ("DB_HOST", "localhost"),
                    ("DB_PORT", "3307"),
                    ("DB_DATABASE", "shop"),
                    ("DB_USERNAME", "root"),
                    ("DB_PASSWORD", "p@ss:w/rd")
                ]),
                &cfg
            )
            .unwrap(),
            "mysql://root:p%40ss%3Aw%2Frd@127.0.0.1:3307/shop?sslmode=disable"
        );
        let pg = dsn(
            &env(&[("DB_CONNECTION", "pgsql"), ("DB_DATABASE", "crm")]),
            &cfg,
        )
        .unwrap();
        assert!(
            pg.starts_with("postgres://postgres@127.0.0.1:")
                && pg.ends_with("/crm?sslmode=disable"),
            "{pg}"
        );
        assert!(dsn(&env(&[("DB_CONNECTION", "sqlite")]), &cfg).is_err());
    }

    #[test]
    fn catalog_is_sound_and_json_edits_keep_the_rest() {
        let mut ids: Vec<_> = CATALOG.iter().map(|c| c.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "catalog ids are unique");
        assert!(CATALOG.iter().all(|c| match c.how {
            Remote(u) => u.starts_with("https://"),
            _ => true,
        }));

        let dir = std::env::temp_dir().join(format!("boca-mcp-{}", std::process::id()));
        let f = dir.join(".mcp.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&f, r#"{"mcpServers":{"mine":{"command":"x"}},"other":1}"#).unwrap();
        edit_json(
            &f,
            "github",
            Some(json(&Spec::Http(
                "https://api.githubcopilot.com/mcp/".into(),
            ))),
        )
        .unwrap();
        assert_eq!(json_names(&f), ["mine", "github"]);
        edit_json(&f, "github", None).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(
            (v["other"].as_i64(), json_names(&f)),
            (Some(1), vec!["mine".to_string()])
        );
        assert!(
            add_to(
                "project",
                "brave",
                &Spec::Http("x".into()),
                true,
                Some(&dir)
            )
            .is_err()
        );

        // A project file keeps its 4-space indent, key order and missing final newline, and gets portable commands.
        let before = "{\n    \"mcpServers\": {\n        \"laravel-boost\": {\n            \"command\": \"php\",\n            \"args\": [\n                \"artisan\",\n                \"boost:mcp\"\n            ]\n        },\n        \"herd\": {\n            \"command\": \"php\"\n        }\n    }\n}";
        fs::write(&f, before).unwrap();
        let boost = Spec::Stdio {
            command: "/Users/me/Library/Application Support/BocaServ/bin/php".into(),
            args: vec![
                dir.join("artisan").display().to_string(),
                "boost:mcp".into(),
            ],
            env: BTreeMap::new(),
        };
        add_to("project", "laravel-boost-nest", &boost, false, Some(&dir)).unwrap();
        let after = fs::read_to_string(&f).unwrap();
        assert!(
            after.starts_with("{\n    \"mcpServers\": {\n        \"laravel-boost\": {\n            \"type\": \"stdio\",\n            \"command\": \"php\",\n            \"args\": [\n                \"artisan\","),
            "{after}"
        );
        assert!(!after.ends_with('\n') && !after.contains("env"));
        assert!(after.find("laravel-boost") < after.find("herd"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
