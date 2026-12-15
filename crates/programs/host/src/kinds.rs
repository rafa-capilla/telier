//! The kinds of panel: which program the host launches for each. Telier's
//! own come from their descriptions (`panels/<kind>.toml`); the
//! configuration adds kinds, replaces them or takes them out, so that panels
//! can come from anyone.

use crate::panel_icon::{self, PanelIcon};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

mod built_in {
    include!(concat!(env!("OUT_DIR"), "/panel_descriptions.rs"));
}

/// What a panel says of itself in `panels/<kind>.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Description {
    /// The binary, next to the host's.
    program: String,
    /// Whether it is offered to open by hand.
    #[serde(default = "yes")]
    offered: bool,
    /// A shorter name for the tiles of new panes, where the whole one does
    /// not fit.
    label: Option<String>,
    /// Its place among those offered, the lowest first.
    #[serde(default)]
    order: u32,
    /// The systems it is for, as Rust calls them; all of them, if not said.
    systems: Option<Vec<String>>,
    /// The media ranges it accepts, as it says in its hello.
    #[serde(default)]
    accepts: Vec<String>,
    /// The media ranges of what it shows when given as its argument.
    #[serde(default)]
    opens: Vec<String>,
    /// Always the window's dialog, and one at a time, wherever it is asked
    /// for.
    #[serde(default)]
    dialog: bool,
    /// The buttons of its panes' bars, for what they show.
    #[serde(default)]
    controls: Vec<settings::Control>,
    /// What other programs can ask its panes to do.
    #[serde(default)]
    operations: Vec<settings::Operation>,
}

/// The drawing of `kind`, or the one for those without.
fn icon_of(kind: &str) -> PanelIcon {
    let drawing = built_in::ICONS.iter().find(|(name, _)| *name == kind);
    panel_icon::read(drawing.map_or(panel_icon::OTHER, |(_, svg)| svg)).unwrap_or_default()
}

/// The drawing in `file`, if it has one.
fn icon_in(kind: &str, file: &str) -> Option<PanelIcon> {
    let path = workbench_files::expand(file);
    let icon = match std::fs::read_to_string(&path) {
        Ok(svg) => panel_icon::read(&svg).ok_or_else(|| "it has something else than the lines that are read".into()),
        Err(error) => Err(error.to_string()),
    };
    icon.map_err(|error: String| eprintln!("telier: the icon of '{kind}', {}: {error}", path.display())).ok()
}

/// The controls of `kind` as they are drawn: each icon, one of telier's
/// by its name or a file.
fn controls_of(kind: &str, controls: &[settings::Control]) -> Vec<KindControl> {
    controls
        .iter()
        .map(|control| {
            let built_in = built_in::CONTROL_ICONS.iter().find(|(name, _)| *name == control.icon);
            let icon = match built_in {
                Some((_, svg)) => panel_icon::read(svg),
                None => icon_in(kind, &control.icon),
            };
            KindControl {
                name: control.name.clone(),
                label: control.label.clone(),
                icon: icon.unwrap_or_else(|| icon_of("")),
                shows: control.shows.clone(),
            }
        })
        .collect()
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq)]
struct Kind {
    command: Vec<String>,
    offered: bool,
    label: Option<String>,
    icon: PanelIcon,
    /// Those of the configuration go last.
    order: u32,
    accepts: Vec<String>,
    opens: Vec<String>,
    dialog: bool,
    controls: Vec<KindControl>,
    operations: Vec<settings::Operation>,
}

/// How a new pane takes a file: delivered to it, or as its argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taking {
    /// By what the kind accepts.
    Content,
    /// By what the kind opens.
    Argument,
}

/// A button of the bar of a kind's panes.
#[derive(Debug, Clone, PartialEq)]
pub struct KindControl {
    /// What the panel gets when it is pressed.
    pub name: String,
    pub label: String,
    pub icon: PanelIcon,
    /// The media ranges of what the panel shows for it to be there; with
    /// none, it always is.
    pub shows: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Kinds(BTreeMap<String, Kind>);

impl Kinds {
    /// Telier's kinds, next to this program, with those of the
    /// configuration over them.
    pub fn new(configured: &BTreeMap<String, settings::Panel>) -> Self {
        let binaries_folder = std::env::current_exe().ok().and_then(|program| program.parent().map(Path::to_path_buf));
        Self::from_descriptions(built_in::DESCRIPTIONS, &binaries_folder.unwrap_or_default(), configured)
    }

    /// A kind with an empty `exec` is reported and left out; one that is not
    /// enabled is taken out.
    fn from_descriptions(
        descriptions: &[(&str, &str)],
        binaries_folder: &Path,
        configured: &BTreeMap<String, settings::Panel>,
    ) -> Self {
        let mut kinds = BTreeMap::new();
        for (kind, text) in descriptions {
            let description: Description = match toml::from_str(text) {
                Ok(description) => description,
                Err(error) => {
                    eprintln!("telier: the description of '{kind}' is wrong: {error}");
                    continue;
                }
            };
            let other_system = |systems: &Vec<String>| !systems.iter().any(|system| system == std::env::consts::OS);
            if description.systems.as_ref().is_some_and(other_system) {
                continue;
            }
            let program = binaries_folder.join(description.program).to_string_lossy().into_owned();
            let Description { offered, label, order, accepts, opens, dialog, controls, operations, .. } = description;
            let controls = controls_of(kind, &controls);
            let icon = icon_of(kind);
            kinds.insert(
                kind.to_string(),
                Kind {
                    command: vec![program],
                    offered,
                    label,
                    icon,
                    order,
                    accepts,
                    opens,
                    dialog,
                    controls,
                    operations,
                },
            );
        }
        for (kind, panel) in configured {
            if !panel.enabled {
                kinds.remove(kind);
            } else if panel.exec.is_empty() {
                eprintln!("telier: panel kind '{kind}' has no exec: ignored");
            } else {
                let added = || Kind {
                    command: vec![],
                    offered: true,
                    label: None,
                    icon: icon_of(kind),
                    order: u32::MAX,
                    accepts: vec![],
                    opens: vec![],
                    dialog: false,
                    controls: vec![],
                    operations: vec![],
                };
                let described = kinds.entry(kind.clone()).or_insert_with(added);
                described.command = panel.exec.clone();
                described.offered = panel.offered.unwrap_or(described.offered);
                described.order = panel.order.unwrap_or(described.order);
                if let Some(accepts) = &panel.accepts {
                    described.accepts.clone_from(accepts);
                }
                if let Some(opens) = &panel.opens {
                    described.opens.clone_from(opens);
                }
                if panel.label.is_some() {
                    described.label.clone_from(&panel.label);
                }
                if let Some(icon) = panel.icon.as_deref().and_then(|file| icon_in(kind, file)) {
                    described.icon = icon;
                }
                if let Some(controls) = &panel.controls {
                    described.controls = controls_of(kind, controls);
                }
                if let Some(operations) = &panel.operations {
                    described.operations.clone_from(operations);
                }
            }
        }
        Self(kinds)
    }

    pub fn names(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }

    /// The kinds to offer for a new pane: telier's, in their order, then
    /// those of the configuration.
    pub fn offered(&self) -> Vec<String> {
        let mut offered: Vec<(&String, &Kind)> = self.0.iter().filter(|(_, kind)| kind.offered).collect();
        offered.sort_by_key(|(_, kind)| kind.order);
        offered.into_iter().map(|(name, _)| name.clone()).collect()
    }

    /// The kind to open for content, of those offered: the one that takes it
    /// most concretely, as `concreteness` says of what each accepts or
    /// opens, as `taking` says; of several, the first.
    pub fn taker(&self, taking: Taking, concreteness: impl Fn(&[String]) -> Option<u8>) -> Option<String> {
        let mut best: Option<(u8, String)> = None;
        for kind in self.offered() {
            let ranges = |known: &Kind| match taking {
                Taking::Content => concreteness(&known.accepts),
                Taking::Argument => concreteness(&known.opens),
            };
            let found = self.0.get(&kind).and_then(ranges);
            if let Some(found) = found.filter(|found| best.as_ref().is_none_or(|(so_far, _)| found > so_far)) {
                best = Some((found, kind));
            }
        }
        best.map(|(_, kind)| kind)
    }

    /// What the tile of a new pane of `kind` says.
    pub fn short_label<'a>(&'a self, kind: &'a str) -> &'a str {
        self.0.get(kind).and_then(|found| found.label.as_deref()).unwrap_or(kind)
    }

    /// The buttons of the bar of `kind`'s panes, whatever they show.
    pub fn controls(&self, kind: &str) -> &[KindControl] {
        self.0.get(kind).map_or(&[], |found| &found.controls)
    }

    /// What other programs can ask the panes of each kind to do, with the
    /// kind.
    /// Only OPCP publishes them, which some systems do not have yet.
    #[cfg(target_os = "linux")]
    pub fn operations(&self) -> impl Iterator<Item = (&str, &settings::Operation)> {
        self.0.iter().flat_map(|(name, kind)| kind.operations.iter().map(move |operation| (name.as_str(), operation)))
    }

    /// Whether the panes of `kind` do `operation`.
    pub fn does(&self, kind: &str, operation: &str) -> bool {
        self.0.get(kind).is_some_and(|found| found.operations.iter().any(|declared| declared.name == operation))
    }

    /// Whether a pane of `kind` is always the window's dialog, one at a
    /// time.
    pub fn is_dialog(&self, kind: &str) -> bool {
        self.0.get(kind).is_some_and(|found| found.dialog)
    }

    /// The drawings of all the kinds.
    pub fn icons(&self) -> BTreeMap<String, PanelIcon> {
        self.0.iter().map(|(name, kind)| (name.clone(), kind.icon.clone())).collect()
    }

    /// The drawing of the tile of a new pane of `kind`.
    pub fn icon(&self, kind: &str) -> Option<&PanelIcon> {
        self.0.get(kind).map(|found| &found.icon)
    }

    /// The command for a pane of `kind`, without the pane's own arguments.
    pub fn command(&self, kind: &str) -> Option<Command> {
        let (program, arguments) = self.0.get(kind)?.command.split_first()?;
        let mut command = Command::new(program);
        command.args(arguments);
        Some(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(exec: &[&str]) -> settings::Panel {
        let exec = exec.iter().map(|part| part.to_string()).collect();
        settings::Panel {
            exec,
            enabled: true,
            offered: None,
            label: None,
            icon: None,
            order: None,
            accepts: None,
            opens: None,
            controls: None,
            operations: None,
        }
    }

    const DESCRIPTIONS: &[(&str, &str)] = &[
        ("diff", "program = \"telier-diff\"\norder = 30"),
        ("hidden", "program = \"telier-hidden\"\noffered = false\ndialog = true"),
        ("terminal", "program = \"telier-terminal\"\nlabel = \"term\"\norder = 10"),
        ("text", "program = \"telier-text\"\norder = 20"),
        ("wrong", "offered = 3"),
    ];

    #[test]
    fn controls_come_from_the_description_or_the_configuration() {
        let described = "program = \"telier-text\"\n[[controls]]\nname = \"formatted\"\nlabel = \"Formatted\"\n\
                         icon = \"formatted\"\nshows = [\"text/markdown\"]";
        let mine = settings::Control {
            name: "wrap".into(),
            label: "Wrap".into(),
            icon: "/not/there.svg".into(),
            shows: vec![],
        };
        let configured =
            BTreeMap::from([("notes".to_string(), settings::Panel { controls: Some(vec![mine]), ..panel(&["n"]) })]);
        let kinds = Kinds::from_descriptions(&[("text", described)], Path::new("/opt/m"), &configured);
        let text = kinds.controls("text");
        assert_eq!((text[0].name.as_str(), &text[0].shows[..]), ("formatted", &["text/markdown".to_string()][..]));
        assert!(!text[0].icon.is_empty());
        assert_eq!(kinds.controls("notes")[0].icon, icon_of("notes"));
        assert!(kinds.controls("other").is_empty());
    }

    // OPCP publishes them, which only Linux has.
    #[cfg(target_os = "linux")]
    #[test]
    fn operations_come_from_the_description_or_the_configuration() {
        let described = "program = \"d\"\n[[operations]]\nname = \"draw_strokes\"\ntitle = \"T\"\n\
                         description = \"D\"\ninput_schema = { type = \"object\" }";
        let mine = settings::Operation {
            name: "count".into(),
            title: "Count".into(),
            description: "Counts.".into(),
            input_schema: toml::Table::new(),
            output_schema: None,
        };
        let configured =
            BTreeMap::from([("notes".to_string(), settings::Panel { operations: Some(vec![mine]), ..panel(&["n"]) })]);
        let kinds = Kinds::from_descriptions(&[("draw", described)], Path::new("/opt/m"), &configured);
        assert!(kinds.does("draw", "draw_strokes") && kinds.does("notes", "count"));
        assert!(!kinds.does("draw", "count") && !kinds.does("other", "draw_strokes"));
        let declared: Vec<_> = kinds.operations().map(|(kind, operation)| (kind, operation.name.as_str())).collect();
        assert_eq!(declared, [("draw", "draw_strokes"), ("notes", "count")]);
    }

    #[test]
    fn telier_controls_have_drawings() {
        for (name, svg) in built_in::CONTROL_ICONS {
            assert!(panel_icon::read(svg).is_some_and(|icon| !icon.is_empty()), "assets/controls/{name}.svg");
        }
    }

    #[test]
    fn described_and_configured() {
        let configured = BTreeMap::from([
            ("notes".to_string(), panel(&["notes", "--dark"])),
            ("text".to_string(), panel(&["my-text"])),
            ("broken".to_string(), panel(&[])),
            ("diff".to_string(), settings::Panel { enabled: false, ..panel(&[]) }),
        ]);
        let kinds = Kinds::from_descriptions(DESCRIPTIONS, Path::new("/opt/m"), &configured);
        assert_eq!(kinds.names(), ["hidden", "notes", "terminal", "text"]);
        assert!(kinds.command("broken").is_none() && kinds.command("diff").is_none());
        let program = Path::new("/opt/m").join("telier-terminal");
        assert_eq!(kinds.command("terminal").unwrap().get_program(), program);
        // The configuration replaces telier's own, in its place.
        assert_eq!(kinds.command("text").unwrap().get_program(), "my-text");
        let command = kinds.command("notes").unwrap();
        assert_eq!(
            (command.get_program(), command.get_args().collect::<Vec<_>>()),
            ("notes".as_ref(), vec!["--dark".as_ref()])
        );
        assert!(kinds.command("nope").is_none());
        assert_eq!(kinds.offered(), ["terminal", "text", "notes"]);
        assert_eq!((kinds.short_label("terminal"), kinds.short_label("notes")), ("term", "notes"));
        // A dialog says so in its description; the others are not.
        assert!(kinds.is_dialog("hidden") && !kinds.is_dialog("terminal") && !kinds.is_dialog("notes"));
    }

    #[test]
    fn a_kind_of_the_configuration_says_the_same_as_teliers() {
        let file = std::env::temp_dir().join(format!("telier-test-icon-{}.svg", std::process::id()));
        std::fs::write(&file, "<svg><path d=\"M1 2H5\"/></svg>").unwrap();
        let icon = Some(file.to_string_lossy().into_owned());
        let described = settings::Panel { label: Some("n".into()), icon, order: Some(15), ..panel(&["notes"]) };
        let configured = BTreeMap::from([
            ("notes".to_string(), described),
            ("log".to_string(), settings::Panel { offered: Some(false), ..panel(&["log"]) }),
            // Only what it says changes in telier's own, and a drawing that is not there does not.
            ("terminal".to_string(), settings::Panel { icon: Some("/not/there.svg".into()), ..panel(&["mine"]) }),
        ]);
        let kinds = Kinds::from_descriptions(DESCRIPTIONS, Path::new("/opt/m"), &configured);
        std::fs::remove_file(file).unwrap();
        assert_eq!(kinds.offered(), ["terminal", "notes", "text", "diff"]);
        assert_eq!((kinds.short_label("notes"), kinds.short_label("terminal")), ("n", "term"));
        assert_eq!(kinds.icon("notes"), Some(&vec![vec![(1.0, 2.0), (5.0, 2.0)]]));
        assert_eq!(kinds.icon("terminal"), Some(&icon_of("terminal")));
        assert!(kinds.command("log").is_some());
    }

    // OPCP says it, which only Linux has.
    #[cfg(target_os = "linux")]
    #[test]
    fn content_opens_the_kind_that_takes_it_most_concretely() {
        let descriptions = [
            ("text", "program = \"a\"\norder = 1\naccepts = [\"text/*\"]"),
            ("page", "program = \"b\"\norder = 2\naccepts = [\"text/html\"]"),
            ("other", "program = \"c\"\norder = 3\naccepts = [\"text/*\"]"),
            ("hidden", "program = \"d\"\noffered = false\naccepts = [\"image/png\"]"),
            ("tree", "program = \"e\"\norder = 4\nopens = [\"inode/directory\"]"),
        ];
        let notes = settings::Panel { accepts: Some(vec!["text/markdown".into()]), ..panel(&["notes"]) };
        let configured = BTreeMap::from([("notes".to_string(), notes)]);
        let kinds = Kinds::from_descriptions(&descriptions, Path::new("/opt/m"), &configured);
        let taker = |taking: Taking, media_type: &str| {
            kinds.taker(taking, |ranges| {
                crate::open_with::concreteness(ranges, media_type, &opcp_desktop::core::NoHierarchy)
            })
        };
        let opened = |media_type: &str| taker(Taking::Content, media_type);
        assert_eq!(opened("text/html"), Some("page".into()));
        assert_eq!(opened("text/markdown"), Some("notes".into()));
        assert_eq!(opened("text/rust"), Some("text".into()));
        assert_eq!(opened("image/png"), None);
        assert_eq!(opened("inode/directory"), None);
        assert_eq!(taker(Taking::Argument, "inode/directory"), Some("tree".into()));
        assert_eq!(taker(Taking::Argument, "text/plain"), None);
    }

    #[test]
    fn every_description_of_telier_is_right() {
        for (kind, text) in built_in::DESCRIPTIONS {
            assert!(toml::from_str::<Description>(text).is_ok(), "panels/{kind}.toml");
        }
        let kinds = Kinds::from_descriptions(built_in::DESCRIPTIONS, Path::new("/opt/m"), &BTreeMap::new());
        for (kind, svg) in built_in::ICONS {
            assert!(panel_icon::read(svg).is_some_and(|icon| !icon.is_empty()), "assets/panels/{kind}.svg");
        }
        assert!(kinds.offered().iter().all(|kind| built_in::ICONS.iter().any(|(name, _)| name == kind)));
        assert_eq!(Some(icon_of("notes")), panel_icon::read(panel_icon::OTHER));
        // The ones the host opens by itself.
        assert!(["terminal", "text", "workshop", "settings"].iter().all(|kind| kinds.command(kind).is_some()));
        assert_eq!(kinds.offered().first().map(String::as_str), Some("terminal"));
    }
}
