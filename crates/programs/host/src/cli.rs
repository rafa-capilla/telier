//! The `telier` CLI: noun, then verb. It talks to the host that launched
//! you, through `TELIER_SOCKET`; the commands about files (projects,
//! templates) work anywhere.

use crate::app::Start;
use crate::opcp;
use anyhow::{anyhow, bail, Context, Result};
use base64::prelude::{Engine, BASE64_STANDARD};
use local_sockets::Connection;
use panel_protocol::{Copied, Edge, KindList, OpenAt, Opened, PaneList, Saved, ToHost, WorkspaceList};
use serde::de::DeserializeOwned;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use workbench_files::{self as files, FileKind};

pub const USAGE: &str = "usage:
  telier                              open the window with what was open last, or the workshop
  telier -n [KIND [ARGS…]] [--name NAME]
                                       open a window with a pane (a terminal by default)
  telier pane open <kind> [args…] [--at right|left|N|PANE:EDGE|over:PANE|float|modal|detached-window|attached-window] [--name NAME]
                                       open a pane of a kind (see pane kinds); EDGE is
                                       left, right, top or bottom; float and modal float
                                       over the workspace, modal blocking it; detached-window
                                       opens a window of its own, and attached-window one that
                                       is minimized with the main window and stays above
                                       it, where the system can; over:PANE takes the place of
                                       PANE until it closes; after -e, everything goes to
                                       the panel as is
  telier pane open terminal [--hold] [-e PROGRAM ARGS…]
                                       a terminal running PROGRAM instead of the shell;
                                       when it ends the pane closes, or with --hold offers
                                       to run another command, as when the shell exits
  telier pane close <pane>
  telier pane move <pane> <target> [--edge EDGE]
                                       move a pane next to another (swap without --edge)
  telier pane read <pane> [--type RANGE]… [FILE]
                                       what a pane shows, in the first type it gives that
                                       a RANGE takes (image/png, image/*…; any without one),
                                       or else a PNG of it if a RANGE takes image/png or
                                       there is none;
                                       into FILE, or to the standard output
  telier pane list [--json]           the panes of each workspace
  telier pane kinds                   the kinds of panel that can be opened
  telier workspace save [NAME]        save this workspace, into its project or loose
  telier workspace open <name>        open a saved workspace or a template here
  telier workspace list               the workspaces of this window
  telier project list                 the projects
  telier project new [DIR] [--name NAME] [--template T]
                                       make a project of a folder (this one by default)
  telier project open <name> [--workspace W]
                                       open a project: here as a new tab, or
                                       outside telier in a new window
  telier template list                the templates of workspaces and of projects
  telier send <topic> <text>          publish on the bus
  telier manifest                     print the OPCP manifest of this telier
  telier help                         this help (also -h and --help)

  open, close, list and kinds also work without `pane`.";

fn inside() -> bool {
    std::env::var_os("TELIER_SOCKET").is_some()
}

fn bus_socket() -> Result<Connection> {
    let socket = std::env::var("TELIER_SOCKET").context("not inside telier (TELIER_SOCKET is missing)")?;
    Ok(Connection::connect(socket)?)
}

/// Sends a request to the host and waits for its reply.
fn call<R: DeserializeOwned>(message: &ToHost) -> Result<R> {
    let mut stream = bus_socket()?;
    // From a pane, the panes named are read from its workspace.
    if let Ok(pane) = std::env::var("TELIER_PANE") {
        panel_protocol::send(&mut stream, &ToHost::Caller { pane })?;
    }
    // A panel that fails to start never says hello: don't wait forever.
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    panel_protocol::request(&mut stream, 1, message)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).context("the host did not reply")?;
    panel_protocol::decode_reply(&line).map_err(|error| anyhow!(error))
}

fn parse_at(text: &str) -> Result<OpenAt> {
    if let Ok(spot) = text.parse() {
        return Ok(OpenAt::Spot(spot));
    }
    Ok(match text.split_once(':') {
        Some(("over", pane)) if pane.parse::<Edge>().is_err() => OpenAt::Over { over: pane.to_string() },
        Some((pane, edge)) => {
            OpenAt::Beside { pane: pane.to_string(), edge: edge.parse().map_err(|error| anyhow!("{error}"))? }
        }
        None => OpenAt::Index(text.parse().map_err(|_| {
            anyhow!("don't know where {text} is: right, left, float, modal, detached-window, attached-window, a number, PANE:EDGE or over:PANE")
        })?),
    })
}

/// `--flag value` options out of `args`; the rest, in order.
/// Options given, as (flag, value), and the other arguments.
type Parsed<'a> = (Vec<(&'a str, &'a str)>, Vec<&'a String>);

fn parse_options<'a>(arguments: &'a [String], flags: &[&'static str]) -> Result<Parsed<'a>> {
    let (mut options, mut rest) = (Vec::new(), Vec::new());
    let mut remaining = arguments.iter();
    while let Some(argument) = remaining.next() {
        // `-e` hands the rest to the panel as is (a terminal's program).
        if argument == "-e" {
            rest.push(argument);
            rest.extend(remaining);
            break;
        }
        if let Some(flag) = flags.iter().find(|candidate| **candidate == argument) {
            options.push((*flag, remaining.next().with_context(|| format!("{argument} needs a value"))?.as_str()));
        } else {
            rest.push(argument);
        }
    }
    Ok((options, rest))
}

/// The argument as an absolute path, if it is one that exists.
fn absolute(argument: &str) -> String {
    system_folders::whole_path(argument.as_ref())
        .map_or_else(|_| argument.to_string(), |path| path.to_string_lossy().into_owned())
}

fn option_value<'a>(options: &[(&str, &'a str)], flag: &str) -> Option<&'a str> {
    options.iter().rev().find(|(given_flag, _)| *given_flag == flag).map(|(_, value)| *value)
}

/// What the window starts with, when these arguments open one: none, `-n`,
/// and, outside telier, `project open` and `workspace open`.
pub fn start(arguments: &[String]) -> Result<Option<Start>> {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    Ok(Some(match words.as_slice() {
        [] => Start::Last,
        ["-n", ..] => {
            let (options, rest) = parse_options(&arguments[1..], &["--name"])?;
            let (kind, arguments) =
                rest.split_first().map_or(("terminal", &[][..]), |(kind, rest)| (kind.as_str(), rest));
            Start::Pane {
                kind: kind.to_string(),
                arguments: arguments.iter().map(|argument| argument.to_string()).collect(),
                name: option_value(&options, "--name").map(str::to_string),
            }
        }
        ["project", "open", ..] if !inside() => {
            let (options, names) = parse_options(&arguments[2..], &["--workspace"])?;
            let [name] = names.as_slice() else { bail!("{USAGE}") };
            // Open in another window: that one brings it to the front.
            if let Some(socket) = files::holder(FileKind::Project, name) {
                let workspace = option_value(&options, "--workspace").map(str::to_string);
                let message = ToHost::ProjectOpen { name: name.to_string(), workspace };
                panel_protocol::send(&mut Connection::connect(&socket)?, &message)?;
                std::process::exit(0);
            }
            let mut project = files::load_project(name).map_err(|error| anyhow!(error))?;
            if let Some(workspace) = option_value(&options, "--workspace") {
                project.active = Some(workspace.to_string());
            }
            Start::Project(project)
        }
        ["workspace", "open", name] if !inside() => {
            if let Some(socket) = files::holder(FileKind::Workspace, name) {
                panel_protocol::send(
                    &mut Connection::connect(&socket)?,
                    &ToHost::WorkspaceOpen { name: name.to_string() },
                )?;
                std::process::exit(0);
            }
            let (mut workspace, file) = files::load_workspace(name).map_err(|error| anyhow!(error))?;
            // A new one, from a template, starts where it is asked for.
            if file.is_none() {
                workspace.folder = std::env::current_dir().ok();
            }
            Start::Workspace(workspace, file)
        }
        _ => return Ok(None),
    }))
}

fn pane(command: &str, arguments: &[String]) -> Result<()> {
    match command {
        "open" => {
            let (options, rest) = parse_options(arguments, &["--at", "--name"])?;
            let [kind, rest @ ..] = rest.as_slice() else { bail!("{USAGE}") };
            let at = option_value(&options, "--at").map(parse_at).transpose()?;
            let name = option_value(&options, "--name").map(str::to_string);
            // Panels run in the host's directory: paths are made absolute,
            // up to `-e`.
            let given = rest.iter().position(|argument| *argument == "-e").unwrap_or(rest.len());
            let pargs = rest
                .iter()
                .enumerate()
                .map(|(index, argument)| if index >= given { argument.to_string() } else { absolute(argument) })
                .collect();
            let working_folder = std::env::current_dir().ok().map(|folder| folder.to_string_lossy().into_owned());
            let opened: Opened =
                call(&ToHost::Open { kind: kind.to_string(), arguments: pargs, at, name, working_folder })?;
            println!("{}", opened.pane);
        }
        "close" => {
            let [pane] = arguments else { bail!("{USAGE}") };
            call::<serde_json::Value>(&ToHost::Close { pane: pane.clone() })?;
        }
        "move" => {
            let (options, rest) = parse_options(arguments, &["--edge"])?;
            let [pane, target] = rest.as_slice() else { bail!("{USAGE}") };
            let edge =
                option_value(&options, "--edge").map(str::parse::<Edge>).transpose().map_err(|error| anyhow!(error))?;
            call::<serde_json::Value>(&ToHost::Move { pane: pane.to_string(), target: target.to_string(), edge })?;
        }
        "list" => {
            let list: PaneList = call(&ToHost::List {})?;
            match arguments {
                [] => {
                    for pane in list.panes {
                        let mark = if list.focus.as_deref() == Some(pane.address.as_str()) { "* " } else { "  " };
                        println!("{mark}{}\t{}\t{}\t{}", pane.address, pane.kind, pane.title, pane.accepts.join(","));
                    }
                }
                [json_flag] if json_flag == "--json" => println!("{}", serde_json::to_string_pretty(&list)?),
                _ => bail!("{USAGE}"),
            }
        }
        "read" => {
            let (options, rest) = parse_options(arguments, &["--type"])?;
            let (pane, file) = match rest.as_slice() {
                [pane] => (pane, None),
                [pane, file] => (pane, Some(file)),
                _ => bail!("{USAGE}"),
            };
            let types = options.iter().map(|(_, media_type)| media_type.to_string()).collect();
            let bytes = match call::<Copied>(&ToHost::Read { pane: pane.to_string(), types })? {
                Copied::Text { text } => text.into_bytes(),
                Copied::Bytes { data, .. } => {
                    BASE64_STANDARD.decode(data).context("the host gave bytes not in base64")?
                }
            };
            match file {
                Some(file) => std::fs::write(file, bytes).with_context(|| format!("cannot write {file}"))?,
                None => std::io::stdout().write_all(&bytes)?,
            }
        }
        "kinds" => {
            let list: KindList = call(&ToHost::Kinds {})?;
            list.kinds.iter().for_each(|kind| println!("{kind}"));
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

fn workspace(command: &str, arguments: &[String]) -> Result<()> {
    match (command, arguments) {
        ("save", [] | [_]) => {
            let saved: Saved = call(&ToHost::WorkspaceSave { name: arguments.first().cloned(), pane: None })?;
            println!("{}", saved.path);
        }
        ("open", [name]) => {
            call::<serde_json::Value>(&ToHost::WorkspaceOpen { name: name.clone() })?;
        }
        ("list", []) => {
            let list: WorkspaceList = call(&ToHost::WorkspaceList {})?;
            if let Some(project) = list.project {
                println!("project {project}");
            }
            println!("  WORKSPACE\tPANES");
            for workspace in list.workspaces {
                let mark = if workspace.active { "* " } else { "  " };
                println!("{mark}{}\t{}", workspace.name, workspace.panes.join(" "));
            }
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

fn project(command: &str, arguments: &[String]) -> Result<()> {
    match command {
        "list" => FileKind::Project.list().iter().for_each(|project| println!("{project}")),
        "new" => {
            let (options, rest) = parse_options(arguments, &["--name", "--template"])?;
            let folder = match rest.as_slice() {
                [] => std::env::current_dir()?,
                [folder] => PathBuf::from(folder),
                _ => bail!("{USAGE}"),
            };
            let folder =
                system_folders::whole_path(&folder).with_context(|| format!("no folder {}", folder.display()))?;
            let project =
                files::new_project(&folder, option_value(&options, "--name"), option_value(&options, "--template"))
                    .map_err(|error| anyhow!(error))?;
            if FileKind::Project.exists(&project.name) {
                bail!("there is already a project '{}'", project.name);
            }
            println!("{}", FileKind::Project.save(&project.name, &project).map_err(|error| anyhow!(error))?.display());
        }
        "open" => {
            let (options, names) = parse_options(arguments, &["--workspace"])?;
            let [name] = names.as_slice() else { bail!("{USAGE}") };
            let workspace = option_value(&options, "--workspace").map(str::to_string);
            call::<serde_json::Value>(&ToHost::ProjectOpen { name: name.to_string(), workspace })?;
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

pub fn run(command: &str, arguments: &[String]) -> Result<()> {
    let split_subcommand = |arguments: &[String]| -> Result<(String, Vec<String>)> {
        let [command, rest @ ..] = arguments else { bail!("{USAGE}") };
        Ok((command.clone(), rest.to_vec()))
    };
    match command {
        "pane" => {
            let (command, rest) = split_subcommand(arguments)?;
            pane(&command, &rest)?;
        }
        "open" | "close" | "list" | "kinds" | "move" => pane(command, arguments)?,
        "workspace" => {
            let (command, rest) = split_subcommand(arguments)?;
            workspace(&command, &rest)?;
        }
        "project" => {
            let (command, rest) = split_subcommand(arguments)?;
            project(&command, &rest)?;
        }
        "template" => match arguments {
            [verb] if verb == "list" => {
                FileKind::WorkspaceTemplate.list().iter().for_each(|template| println!("workspace\t{template}"));
                FileKind::ProjectTemplate.list().iter().for_each(|template| println!("project\t{template}"));
            }
            _ => bail!("{USAGE}"),
        },
        "send" => {
            let [topic, text @ ..] = arguments else { bail!("{USAGE}") };
            let data = serde_json::json!({"text": text.join(" ")});
            panel_protocol::send(&mut bus_socket()?, &ToHost::Publish { topic: topic.clone(), data })?;
        }
        "manifest" => {
            let kinds = crate::kinds::Kinds::new(&settings::Config::load().panels);
            println!("{}", serde_json::to_string_pretty(&opcp::manifest(&kinds)?)?);
        }
        "help" | "-h" | "--help" => println!("{USAGE}"),
        _ => bail!("{USAGE}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use panel_protocol::Spot;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn places() {
        assert_eq!(parse_at("left").unwrap(), OpenAt::Spot(Spot::Left));
        assert_eq!(parse_at("modal").unwrap(), OpenAt::Spot(Spot::Modal));
        assert_eq!(parse_at("detached-window").unwrap(), OpenAt::Spot(Spot::DetachedWindow));
        assert!(parse_at("window").is_err());
        assert_eq!(parse_at("attached-window").unwrap(), OpenAt::Spot(Spot::AttachedWindow));
        assert_eq!(parse_at("2").unwrap(), OpenAt::Index(2));
        assert_eq!(parse_at("shell:bottom").unwrap(), OpenAt::Beside { pane: "shell".into(), edge: Edge::Bottom });
        assert_eq!(parse_at("over:text-1").unwrap(), OpenAt::Over { over: "text-1".into() });
        assert_eq!(parse_at("over:left").unwrap(), OpenAt::Beside { pane: "over".into(), edge: Edge::Left });
        assert!(parse_at("shell:up").is_err());
        assert!(parse_at("middle").is_err());
    }

    #[test]
    fn options_and_the_rest() {
        let arguments = strings(&["diff", "--at", "left", "x", "--name", "d"]);
        let (options, rest) = parse_options(&arguments, &["--at", "--name"]).unwrap();
        assert_eq!(option_value(&options, "--at"), Some("left"));
        assert_eq!(option_value(&options, "--name"), Some("d"));
        assert_eq!(rest, [&arguments[0], &arguments[3]]);
        assert!(parse_options(&strings(&["--at"]), &["--at"]).is_err());
    }

    #[test]
    fn the_options_after_the_program_flag_are_the_program_ones() {
        let arguments = strings(&["terminal", "--hold", "--at", "left", "-e", "ssh", "host", "--name", "x"]);
        let (options, rest) = parse_options(&arguments, &["--at", "--name"]).unwrap();
        assert_eq!(option_value(&options, "--at"), Some("left"));
        assert_eq!(option_value(&options, "--name"), None);
        assert_eq!(
            rest,
            [&arguments[0], &arguments[1], &arguments[4], &arguments[5], &arguments[6], &arguments[7], &arguments[8]]
        );
    }
}
