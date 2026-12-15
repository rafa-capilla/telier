//! Telier on OPCP: the host publishes as an instance of [`PROGRAM`], so that
//! any program can deliver content to it. Its targets are the panes that
//! accept content, with what each one said it accepts.
//!
//! - Without a target, each item opens in a new text pane.
//! - With a target, the single item replaces what that pane shows.
//!
//! It also declares operations for other programs, such as an agent, to
//! call ([`Action`]): `open` a file or folder, `list_panes`, `read_pane`
//! (what a pane shows, as content of the result) and `insert_text` into a
//! pane. The defaults of OPCP apply: a sender of the
//! same user that is not confined may call them; to any other the window
//! asks first.
//!
//! The processes that the host launches as its panes get `OPCP_PARENT`, so
//! that a sender inside the terminal reaches this instance first.
//!
//! The receiver runs on a Tokio runtime of its own and asks the host, which
//! runs the window loop, through [`Request`].

use base64::prelude::{Engine, BASE64_STANDARD};
use bytes::Bytes;
use opcp_desktop::core::{
    Admission, Bytes as ContentBytes, Call, Content, Error, Manifest, MediaRange, MediaType, Object, Op, Pointer,
    Program, ProgramId, Receiver, Reply, Target, TargetId,
};
use opcp_desktop::{media_type_of, Caller, Desktop, Limits, OutgoingReply, SharedMimeInfo, PARENT_VAR};
use panel_protocol::{Copied, PaneInfo};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::kinds::Kinds;
pub use crate::opcp_request::{Delivered, Request};

/// The program identifier of telier.
pub const PROGRAM: &str = "io.github.rafa-capilla.telier";

/// What the host accepts without a target: what a new text pane shows.
const ACCEPTS: &str = "text/*";

/// Most bytes read from a handle.
const MAX_HANDLE_READ: u64 = 64 * 1024 * 1024;

/// An operation that a program calls, with its arguments read.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Open {
        path: PathBuf,
    },
    ListPanes,
    Insert {
        text: String,
        pane: Option<String>,
    },
    Read {
        pane: Option<String>,
        types: Vec<String>,
    },
    /// One that a kind of pane declares, for a pane of that kind; `input`,
    /// the arguments but `pane`.
    Pane {
        operation: String,
        pane: Option<String>,
        input: Object,
    },
}

#[derive(Deserialize)]
struct ReadArguments {
    #[serde(default)]
    pane: Option<String>,
    #[serde(default)]
    types: Vec<String>,
}

#[derive(Deserialize)]
struct OpenArguments {
    path: PathBuf,
}

#[derive(Deserialize)]
struct InsertArguments {
    text: String,
    #[serde(default)]
    pane: Option<String>,
}

impl Action {
    /// The action of a call of `operation` with `arguments`: `invalid` for
    /// arguments that do not say what the operation needs, `unsupported`
    /// for an operation that telier does not declare, of its own or of the
    /// kinds of pane (`of_panes`).
    pub fn of_call(operation: &str, mut arguments: Object, of_panes: &[String]) -> Result<Self, Error> {
        if of_panes.iter().any(|declared| declared == operation) {
            let pane = match arguments.remove("pane") {
                None => None,
                Some(Value::String(pane)) => Some(pane),
                Some(_) => return Err(Error::invalid("pane is not a string")),
            };
            return Ok(Action::Pane { operation: operation.to_string(), pane, input: arguments });
        }
        let arguments = Value::Object(arguments);
        let invalid = |error: serde_json::Error| Error::invalid(error.to_string());
        match operation {
            "open" => {
                let OpenArguments { path } = serde_json::from_value(arguments).map_err(invalid)?;
                if !path.is_absolute() {
                    return Err(Error::invalid("the path is not absolute"));
                }
                Ok(Action::Open { path })
            }
            "list_panes" => Ok(Action::ListPanes),
            "read_pane" => {
                let ReadArguments { pane, types } = serde_json::from_value(arguments).map_err(invalid)?;
                Ok(Action::Read { pane, types })
            }
            "insert_text" => {
                let InsertArguments { text, pane } = serde_json::from_value(arguments).map_err(invalid)?;
                Ok(Action::Insert { text, pane })
            }
            other => Err(Error::unsupported(format!("operation {other}"))),
        }
    }
}

/// The result of `read_pane`: the address of the pane, and at `/content`
/// what it gave, as text if it is text, or else as bytes.
fn read_reply(pane: String, copied: Copied) -> Result<OutgoingReply, Error> {
    let failed = |error: &dyn std::fmt::Display| Error::failed(error.to_string());
    let content = match copied {
        Copied::Text { text } => Content::text(MediaType::parse("text/plain").map_err(|error| failed(&error))?, text),
        Copied::Bytes { media_type, data } => {
            let media_type = MediaType::parse(&media_type).map_err(|error| failed(&error))?;
            let bytes = BASE64_STANDARD.decode(data).map_err(|error| failed(&error))?;
            match String::from_utf8(bytes) {
                Ok(text) if media_type.as_str().starts_with("text/") => Content::text(media_type, text),
                Ok(text) => Content::data(media_type, Bytes::from(text.into_bytes())),
                Err(error) => Content::data(media_type, Bytes::from(error.into_bytes())),
            }
        }
    }
    .map_err(|error| failed(&error))?;
    let mut result = Object::new();
    result.insert("pane".into(), Value::String(pane));
    let pointer = Pointer::parse("/content").map_err(|error| failed(&error))?;
    Reply::new(result).and_then(|reply| reply.attach(pointer, content)).map_err(|error| failed(&error))
}

/// What the operations on a pane take and give besides their own:
/// the pane, as an argument and in the result.
const PANE_ARGUMENT: &str = "The address of the pane, as list_panes gives it; the one with the focus if absent.";
const PANE_RESULT: &str = "The address of the pane, as list_panes gives it.";

/// `schema`, an object, with `pane` among its properties, described as
/// `description`, and required if `required`.
fn with_pane(schema: Value, description: &str, required: bool) -> Value {
    let mut schema = match schema {
        Value::Object(object) => object,
        _ => Object::new(),
    };
    schema.insert("type".into(), json!("object"));
    let properties = schema.entry("properties").or_insert_with(|| json!({}));
    if let Value::Object(properties) = properties {
        properties.insert("pane".into(), json!({"type": "string", "description": description}));
    }
    if required {
        let listed = schema.entry("required").or_insert_with(|| json!([]));
        if let Value::Array(listed) = listed {
            listed.push(json!("pane"));
        }
    }
    Value::Object(schema)
}

/// The operations that the kinds of pane declare, as the manifest says
/// them, with `pane` in what they take and give; one with the name of
/// another, of telier's (`taken`) or of an earlier kind, is reported and
/// left out.
fn operations_of_panes<'kinds>(
    declared: impl Iterator<Item = (&'kinds str, &'kinds settings::Operation)>,
    taken: &[String],
) -> Vec<Value> {
    let mut names = taken.to_vec();
    let mut operations = Vec::new();
    for (kind, operation) in declared {
        if names.contains(&operation.name) {
            eprintln!("telier: the operation '{}' of '{kind}' has the name of another: left out", operation.name);
            continue;
        }
        let schema = |table: &toml::Table| serde_json::to_value(table).unwrap_or_else(|_| json!({}));
        let output = operation.output_schema.as_ref().map_or_else(|| json!({}), schema);
        operations.push(json!({
            "name": operation.name,
            "title": operation.title,
            "description": format!("For a pane of kind {kind}. {}", operation.description),
            "input_schema": with_pane(schema(&operation.input_schema), &format!(
                "The address of a pane of kind {kind}, as list_panes gives it; if absent, of those in the workspace with the focus, the one that had the focus last."
            ), false),
            "output_schema": with_pane(output, PANE_RESULT, true),
        }));
        names.push(operation.name.clone());
    }
    operations
}

/// The names of `operations`, as the manifest says them.
fn names_of(operations: &[Value]) -> Vec<String> {
    operations.iter().filter_map(|operation| operation["name"].as_str().map(str::to_string)).collect()
}

/// The operations that telier declares, as its manifest says them: its
/// own, then those of the kinds of pane.
fn operations(kinds: &Kinds) -> Vec<Value> {
    let mut operations = own_operations();
    let of_panes = operations_of_panes(kinds.operations(), &names_of(&operations));
    operations.extend(of_panes);
    operations
}

/// Telier's own operations, as its manifest says them.
fn own_operations() -> Vec<Value> {
    let pane_result = with_pane(json!({}), PANE_RESULT, true);
    let operations = json!([
        {
            "name": "open",
            "title": "Open a file or folder",
            "description": "Shows a file or a folder in telier and gives the focus to the pane that shows it: a file in the pane of the workspace with the focus that shows its type and had the focus last, or else in a new pane of the kind that shows it (text, Markdown, web pages, diffs…); a folder in a new Files pane.",
            "input_schema": {
                "type": "object",
                "properties": {"path": {"type": "string", "description": "Absolute path of the file or folder."}},
                "required": ["path"],
            },
            "output_schema": pane_result,
        },
        {
            "name": "list_panes",
            "title": "List the panes",
            "description": "The panes open in this telier window, workspace by workspace and in reading order, and the address of the one with the focus. A pane's address names it in insert_text and as a target of deliver.",
            "read_only": true,
            "output_schema": {
                "type": "object",
                "properties": {
                    "panes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "pane": {"type": "string", "description": "Its name in its workspace."},
                                "address": {"type": "string", "description": "project:workspace:pane, the project empty for a workspace without one."},
                                "kind": {"type": "string", "description": "terminal, text, files, web…"},
                                "title": {"type": "string", "description": "What it shows: the file of a text pane, otherwise its kind."},
                                "accepts": {"type": "array", "items": {"type": "string"}, "description": "Media ranges of the content it takes."},
                                "gives": {"type": "array", "items": {"type": "string"}, "description": "Media types it gives what it shows in, through read_pane."},
                                "width": {"type": "number"},
                                "height": {"type": "number"},
                                "workspace": {"type": "string"},
                            },
                            "required": ["pane", "address", "kind", "title"],
                        },
                    },
                    "focus": {"type": ["string", "null"], "description": "The address of the pane with the focus."},
                },
                "required": ["panes"],
            },
        },
        {
            "name": "read_pane",
            "title": "Read a pane",
            "description": "What a pane shows, as content: in the first type that the pane gives (its gives in list_panes) that types take, as its panel gives it, or else a PNG of the pane as it looks, if types take image/png or there are none.",
            "read_only": true,
            "input_schema": {
                "type": "object",
                "properties": {
                    "pane": {"type": "string", "description": PANE_ARGUMENT},
                    "types": {"type": "array", "items": {"type": "string"}, "description": "Media ranges wanted (image/png, image/*…), the first preferred; any if absent."},
                },
            },
            "output_schema": {
                "type": "object",
                "properties": {
                    "pane": {"type": "string", "description": "The address of the pane."},
                    "content": {"type": "object", "description": "A content item: text in it, or bytes as data."},
                },
                "required": ["pane", "content"],
            },
        },
        {
            "name": "insert_text",
            "title": "Insert text in a pane",
            "description": "Gives text to a pane as if the user pasted it: a terminal gets it at its prompt, a text pane at its cursor. In a terminal whose shell takes pastes as such (bash 5.1 and later, zsh, fish), nothing runs until the user presses Enter; in one that does not, a newline runs the line.",
            "input_schema": {
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "pane": {"type": "string", "description": PANE_ARGUMENT},
                },
                "required": ["text"],
            },
            "output_schema": pane_result,
        },
    ]);
    match operations {
        Value::Array(operations) => operations,
        _ => vec![],
    }
}

/// The manifest, with the operations of `kinds` and the current executable
/// as `exec`. It is launched through `systemd-run` so that it does not
/// inherit the environment of the sender.
pub fn manifest(kinds: &Kinds) -> io::Result<serde_json::Value> {
    let executable = std::env::current_exe()?;
    Ok(serde_json::json!({
        "id": PROGRAM,
        "name": "telier",
        "accepts": [ACCEPTS],
        "operations": operations(kinds),
        "exec": ["systemd-run", "--user", "--collect", executable.to_string_lossy()],
    }))
}

/// The published instance and its unlisted endpoint, served by a task.
/// Dropping it stops the task, which removes their sockets.
pub struct Published {
    runtime: Handle,
    stop: Option<oneshot::Sender<()>>,
    served: Option<JoinHandle<()>>,
    parent: PathBuf,
    received: PathBuf,
}

impl Published {
    /// Publishes and starts serving on `runtime`, with the operations of
    /// `kinds`. `ask` hands a request to the host and answers false when
    /// the host is gone. Content that does not come as a local file is
    /// saved in `received`.
    pub fn start(
        runtime: Handle,
        ask: impl Fn(Request) -> bool + Send + Sync + 'static,
        received: PathBuf,
        kinds: &Kinds,
    ) -> io::Result<Self> {
        let _guard = runtime.enter();
        let desktop = Desktop::default();
        let program = ProgramId::new(PROGRAM).map_err(|error| io::Error::other(error.to_string()))?;
        let instance = desktop.publish(&program)?;
        let unlisted = instance.unlisted()?;
        let parent = unlisted.path().to_owned();
        let described = Manifest::from_json(&manifest(kinds)?).map_err(|error| io::Error::other(error.to_string()))?;
        let own = names_of(&own_operations());
        let of_panes = described
            .operations
            .iter()
            .map(|operation| operation.name.as_str().to_string())
            .filter(|name| !own.contains(name))
            .collect();
        let host = Arc::new(Host {
            ask: Box::new(ask),
            manifest: described,
            of_panes,
            accepts: vec![MediaRange::parse(ACCEPTS).expect("valid media range")],
            hierarchy: desktop.hierarchy().clone(),
            received: received.clone(),
            next: AtomicU64::new(0),
        });
        eprintln!("telier: published as {PROGRAM}/{}", instance.id());
        let (stop, stopped) = oneshot::channel();
        let served = runtime.spawn(async move {
            let served = tokio::select! {
                result = instance.serve(host.clone(), Limits::default()) => result,
                result = unlisted.serve(host, Limits::default()) => result,
                _ = stopped => Ok(()),
            };
            if let Err(error) = served {
                eprintln!("telier: OPCP: {error}");
            }
            // The unlisted endpoint first, then the instance.
            drop(unlisted);
            drop(instance);
        });
        Ok(Self { runtime, stop: Some(stop), served: Some(served), parent, received })
    }

    /// Sets `OPCP_PARENT` in a process that the host launches as a pane.
    /// The variable that tells a panel which instance launched it.
    pub fn parent_variable(&self) -> (&'static str, PathBuf) {
        (PARENT_VAR, self.parent.clone())
    }
}

impl Drop for Published {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(served) = self.served.take() {
            // The timer is made inside the runtime.
            let _ = self.runtime.block_on(async { tokio::time::timeout(Duration::from_secs(1), served).await });
        }
        let _ = std::fs::remove_dir_all(&self.received);
    }
}

struct Host {
    ask: Box<dyn Fn(Request) -> bool + Send + Sync>,
    /// What `describe` gives.
    manifest: Manifest,
    /// The operations that the kinds of pane declare.
    of_panes: Vec<String>,
    accepts: Vec<MediaRange>,
    hierarchy: SharedMimeInfo,
    received: PathBuf,
    next: AtomicU64,
}

impl Host {
    /// Asks the host, which answers with `reply`.
    async fn host<T>(&self, request: impl FnOnce(oneshot::Sender<T>) -> Request) -> Result<T, Error> {
        let (reply, answer) = oneshot::channel();
        if !(self.ask)(request(reply)) {
            return Err(Error::failed("telier is closing"));
        }
        answer.await.map_err(|_| Error::failed("telier is closing"))
    }

    async fn panes(&self) -> Result<Vec<Target>, Error> {
        let list = self.host(|reply| Request::Panes { reply }).await?;
        Ok(list.panes.into_iter().filter_map(target).collect())
    }

    /// A local file with the content of `item`: its own file when it is a
    /// local one, otherwise a new file in `received`.
    async fn file_of(&self, item: Content<Bytes, OwnedFd>) -> Result<(PathBuf, bool), Error> {
        let local = item.location().and_then(|location| local_path(location.as_str())).filter(|path| path.is_file());
        let name = item
            .filename()
            .and_then(|file_name| {
                Path::new(file_name.as_str()).file_name().map(|name| name.to_string_lossy().into_owned())
            })
            .map(|name| {
                name.chars().map(|character| if character.is_control() { '_' } else { character }).collect::<String>()
            })
            .filter(|name| !name.is_empty() && !name.starts_with('.'))
            .or_else(|| {
                local.as_ref().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "content.txt".to_string());
        let bytes: Vec<u8> = match item.into_bytes() {
            None | Some(ContentBytes::Handle(_)) if local.is_some() => return Ok((local.unwrap(), false)),
            None => return Err(Error::failed("only local files can be shown")),
            Some(ContentBytes::Text(text)) => text.into_bytes(),
            Some(ContentBytes::Data(data)) => data.to_vec(),
            Some(ContentBytes::Handle(handle)) => tokio::task::spawn_blocking(move || {
                let mut bytes = Vec::new();
                std::fs::File::from(handle).take(MAX_HANDLE_READ).read_to_end(&mut bytes).map(|_| bytes)
            })
            .await
            .map_err(|_| Error::failed("reading the handle failed"))?
            .map_err(|error| Error::failed(format!("reading the handle: {error}")))?,
        };
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let folder = self.received.join(number.to_string());
        let path = folder.join(name);
        let saved = std::fs::create_dir_all(&folder).and_then(|_| {
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
            file.write_all(&bytes)
        });
        saved.map_err(|error| Error::failed(format!("saving the content: {error}")))?;
        Ok((path, true))
    }
}

impl Receiver<Caller, Bytes, OwnedFd> for Host {
    fn implements(&self, _caller: &Caller, operation: &Op<'_>) -> bool {
        match operation {
            Op::Call(name) => self.manifest.operation(name.as_str()).is_some(),
            Op::Describe | Op::Targets | Op::Deliver => true,
        }
    }

    fn admit(&self, caller: &Caller, _request: &Admission<'_>) -> Result<(), Error> {
        if !caller.peer.same_user {
            return Err(Error::denied("user not allowed"));
        }
        Ok(())
    }

    /// The window asks, with the program of the sender or, without one,
    /// its executable.
    async fn ask(&self, caller: &Caller, operation: &Op<'_>) -> bool {
        let sender = match (&caller.peer.program, &caller.peer.exe) {
            (Program::Known(program), _) => program.as_str().to_string(),
            (Program::Unknown, Some(executable)) => executable.display().to_string(),
            (Program::Unknown, None) => "A program".to_string(),
        };
        let operation = match operation {
            Op::Call(name) => self.manifest.operation(name.as_str()).and_then(|declared| declared.title.clone()),
            _ => None,
        }
        .unwrap_or_else(|| operation.to_string());
        self.host(|reply| Request::Permit { sender, operation, reply }).await.unwrap_or(false)
    }

    async fn describe(&self, _caller: &Caller) -> Result<Manifest, Error> {
        Ok(self.manifest.clone())
    }

    async fn call(&self, _caller: &Caller, request: Call<Bytes, OwnedFd>) -> Result<OutgoingReply, Error> {
        let (operation, arguments, _) = request.into_parts();
        let shown = |result: Result<String, String>| result.map(|pane| json!({ "pane": pane })).map_err(Error::failed);
        let result = match Action::of_call(operation.as_str(), arguments, &self.of_panes)? {
            Action::ListPanes => {
                let list = self.host(|reply| Request::Panes { reply }).await?;
                serde_json::to_value(list).map_err(|error| Error::failed(error.to_string()))?
            }
            Action::Open { path } => {
                let media_type = media_type_of(&path, &self.hierarchy)
                    .map_err(|error| Error::failed(format!("{}: {error}", path.display())))?
                    .to_string();
                shown(self.host(|reply| Request::Open { path, media_type, reply }).await?)?
            }
            Action::Pane { operation, pane, input } => {
                let request = |reply| Request::Operate { operation, pane, input: Value::Object(input), reply };
                let (pane, mut result) = self.host(request).await?.map_err(Error::failed)?;
                result.insert("pane".into(), Value::String(pane));
                Value::Object(result)
            }
            Action::Insert { text, pane } => shown(self.host(|reply| Request::Insert { text, pane, reply }).await?)?,
            Action::Read { pane, types } => {
                let (pane, copied) =
                    self.host(|reply| Request::Read { pane, types, reply }).await?.map_err(Error::failed)?;
                return read_reply(pane, copied);
            }
        };
        match result {
            Value::Object(object) => Ok(object.into()),
            _ => Err(Error::failed("the result is not an object")),
        }
    }

    async fn targets(&self, _caller: &Caller) -> Result<Vec<Target>, Error> {
        self.panes().await
    }

    async fn deliver(&self, _caller: &Caller, request: opcp_desktop::IncomingDeliver) -> Result<(), Error> {
        let (pane, accepts) = match request.target() {
            Some(_) => match request.target_in(&self.panes().await?)? {
                Some(target) => (Some(target.id.as_str().to_string()), target.accepts.clone()),
                None => (None, self.accepts.clone()),
            },
            None => (None, self.accepts.clone()),
        };
        // All or nothing: check every item before taking any.
        if let Some(content) = request
            .content()
            .iter()
            .find(|item| !accepts.iter().any(|range| range.matches_in(item.media_type(), &self.hierarchy)))
        {
            return Err(Error::not_accepted(format!("{} is not accepted", content.media_type())));
        }
        if pane.is_some() && request.content().len() > 1 {
            return Err(Error::failed("a pane shows one item"));
        }
        let mut files = Vec::new();
        let mut saved = Vec::new();
        for item in request.into_content() {
            let media_type = item.media_type().to_string();
            match self.file_of(item).await {
                Ok((path, new)) => {
                    if new {
                        saved.push(path.clone());
                    }
                    files.push(Delivered { path, media_type });
                }
                Err(error) => {
                    saved.iter().for_each(|path| drop(std::fs::remove_file(path)));
                    return Err(error);
                }
            }
        }
        let shown = match self.host(|reply| Request::Show { pane, files, reply }).await {
            Ok(shown) => shown,
            Err(error) => Err(error.to_string()),
        };
        shown.map_err(|error| {
            saved.iter().for_each(|path| drop(std::fs::remove_file(path)));
            Error::failed(error)
        })
    }
}

/// The OPCP target of a pane, if it accepts some content. Ranges that do
/// not parse are skipped.
fn target(pane: PaneInfo) -> Option<Target> {
    let accepts: Vec<MediaRange> = pane.accepts.iter().filter_map(|range| MediaRange::parse(range).ok()).collect();
    if accepts.is_empty() {
        return None;
    }
    // Named as the address reads, with what it shows.
    let place = pane.address.split(':').filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" › ");
    let name = match pane.title == pane.kind || pane.title == pane.pane {
        true => place,
        false => format!("{place} · {}", pane.title),
    };
    Some(Target::new(TargetId::new(pane.address).ok()?, name, accepts))
}

/// The path of a `file:` URI on this device, percent-decoded.
fn local_path(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = uri.strip_prefix("file:").or_else(|| uri.strip_prefix("FILE:"))?;
    let path = match rest.strip_prefix("//") {
        Some(rest) => {
            let slash = rest.find('/')?;
            let host = &rest[..slash];
            if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
                return None;
            }
            &rest[slash..]
        }
        None if rest.starts_with('/') => rest,
        None => return None,
    };
    let path = path.split(['?', '#']).next()?;
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = bytes.get(index + 1..index + 3)?;
            let hex = std::str::from_utf8(hex).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

#[cfg(test)]
mod tests {
    use super::{local_path, manifest, operations_of_panes, read_reply, Action, ContentBytes};
    use crate::kinds::Kinds;
    use base64::prelude::{Engine, BASE64_STANDARD};
    use opcp_desktop::core::{ErrorCode, Manifest, Object};
    use panel_protocol::Copied;
    use serde_json::json;
    use std::path::PathBuf;

    fn arguments(value: serde_json::Value) -> Object {
        value.as_object().unwrap().clone()
    }

    fn call(operation: &str, arguments: Object) -> Result<Action, opcp_desktop::core::Error> {
        Action::of_call(operation, arguments, &["draw_strokes".to_string()])
    }

    #[test]
    fn calls_read_as_actions() {
        let open = call("open", arguments(json!({"path": "/home/a/notes.md"})));
        assert_eq!(open, Ok(Action::Open { path: PathBuf::from("/home/a/notes.md") }));
        let code = |result: Result<Action, opcp_desktop::core::Error>| result.unwrap_err().code;
        assert_eq!(code(call("open", arguments(json!({"path": "notes.md"})))), ErrorCode::Invalid);
        assert_eq!(code(call("open", arguments(json!({})))), ErrorCode::Invalid);
        assert_eq!(call("list_panes", Object::new()), Ok(Action::ListPanes));
        let insert = call("insert_text", arguments(json!({"text": "ls", "pane": ":w:terminal-1"})));
        assert_eq!(insert, Ok(Action::Insert { text: "ls".into(), pane: Some(":w:terminal-1".into()) }));
        assert_eq!(code(call("insert_text", arguments(json!({"text": 3})))), ErrorCode::Invalid);
        assert_eq!(code(call("other", Object::new())), ErrorCode::Unsupported);
        let read = call("read_pane", arguments(json!({"pane": "board", "types": ["image/png"]})));
        assert_eq!(read, Ok(Action::Read { pane: Some("board".into()), types: vec!["image/png".into()] }));
        assert_eq!(call("read_pane", Object::new()), Ok(Action::Read { pane: None, types: vec![] }));
        // One of a kind of pane: its arguments, but the pane.
        let strokes = call("draw_strokes", arguments(json!({"pane": "board", "strokes": []})));
        let input = arguments(json!({"strokes": []}));
        assert_eq!(strokes, Ok(Action::Pane { operation: "draw_strokes".into(), pane: Some("board".into()), input }));
        assert_eq!(code(call("draw_strokes", arguments(json!({"pane": 3})))), ErrorCode::Invalid);
    }

    /// Text as text; other bytes, as data.
    #[test]
    fn what_a_pane_gives_as_a_result() {
        let text = Copied::Bytes { media_type: "text/plain".into(), data: BASE64_STANDARD.encode("$ ls") };
        let reply = read_reply(":1:shell".into(), text).unwrap();
        assert_eq!(reply.result()["pane"], ":1:shell");
        let content = reply.content_at("/content").expect("placed");
        assert!(matches!(content.bytes(), Some(ContentBytes::Text(text)) if text == "$ ls"));
        let picture = Copied::Bytes { media_type: "image/png".into(), data: BASE64_STANDARD.encode([0x89, b'P']) };
        let reply = read_reply(":1:board".into(), picture).unwrap();
        let content = reply.content_at("/content").expect("marked");
        assert!(matches!(content.bytes(), Some(ContentBytes::Data(data)) if data.as_ref() == [0x89, b'P']));
    }

    /// Every operation that the manifest declares is valid, and is one
    /// that a call reads.
    #[test]
    fn the_manifest_declares_the_actions() {
        let kinds = Kinds::new(&Default::default());
        let of_panes: Vec<String> = kinds.operations().map(|(_, operation)| operation.name.clone()).collect();
        assert!(of_panes.contains(&"draw_strokes".to_string()));
        let manifest = manifest(&kinds).unwrap();
        let declared = manifest["operations"].as_array().unwrap().len();
        let read = Manifest::from_json(&manifest).unwrap();
        assert_eq!(read.operations.len(), declared);
        for operation in &read.operations {
            let readable = match Action::of_call(operation.name.as_str(), Object::new(), &of_panes) {
                Ok(_) => true,
                Err(error) => error.code == ErrorCode::Invalid,
            };
            assert!(readable, "{}", operation.name);
        }
    }

    /// With the pane in what they take and give, and none with the name of
    /// another.
    #[test]
    fn the_operations_of_kinds_of_pane() {
        let operation = |name: &str, output: Option<&str>| settings::Operation {
            name: name.into(),
            title: "Draw".into(),
            description: "Draws.".into(),
            input_schema: toml::from_str("type = \"object\"\nrequired = [\"strokes\"]").unwrap(),
            output_schema: output.map(|text| toml::from_str(text).unwrap()),
        };
        let first = operation("draw_strokes", None);
        let again = operation("draw_strokes", None);
        let own = operation("open", None);
        let sized = operation("size", Some("required = [\"width\"]"));
        let declared = [("draw", &first), ("other", &again), ("draw", &own), ("draw", &sized)];
        let operations = operations_of_panes(declared.into_iter(), &["open".to_string()]);
        assert_eq!(operations.len(), 2);
        let strokes = &operations[0];
        assert_eq!(strokes["name"], "draw_strokes");
        assert_eq!(strokes["input_schema"]["required"], json!(["strokes"]));
        assert_eq!(strokes["input_schema"]["properties"]["pane"]["type"], "string");
        assert_eq!(strokes["output_schema"]["required"], json!(["pane"]));
        assert_eq!(operations[1]["output_schema"]["required"], json!(["width", "pane"]));
        let manifest = json!({"id": "a.b.c", "name": "c", "operations": operations});
        assert_eq!(Manifest::from_json(&manifest).unwrap().operations.len(), 2);
    }

    #[test]
    fn file_uris() {
        assert_eq!(local_path("file:///home/a/b%20c.md"), Some(PathBuf::from("/home/a/b c.md")));
        assert_eq!(local_path("file://localhost/x"), Some(PathBuf::from("/x")));
        assert_eq!(local_path("file:/x%2"), None);
        assert_eq!(local_path("file://otro/x"), None);
        assert_eq!(local_path("https://a/b"), None);
    }
}
