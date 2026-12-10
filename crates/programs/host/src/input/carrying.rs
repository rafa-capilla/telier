//! Content dragged by a panel from inside it: while the panel has the
//! pointer captured, the panes that take the content light up under it, and
//! it can be let go where a new pane would go. What the content is, and
//! delivering it, is the panel's.

use super::{Effect, Pointer};
use crate::window_chrome::{ShownPane, WindowChrome};
use panel_protocol::MouseButton;
use winit::window::CursorIcon;
use workbench::arranging::{Arrival, Target};
use workbench::open::PaneKey;

#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    /// The panel's number for the drag.
    pub drag: u64,
    /// The panes that take it.
    pub takers: Vec<PaneKey>,
    /// The kind of pane to open for it, if some takes it.
    pub kind: Option<String>,
}

/// Where what is dragged is let go.
#[derive(Clone, Debug, PartialEq)]
pub enum Landing {
    Pane(PaneKey),
    /// In a new pane of this kind, as it arrives there.
    NewPane(String, Target, Arrival),
}

impl Pointer {
    /// Panel `from` starts to drag content. Not if the left button is not
    /// down on it any more: it was late to say it. Returns whether it
    /// starts.
    pub fn carry(&mut self, from: PaneKey, carried: Carried) -> bool {
        let starts = self.captured == Some((from, MouseButton::Left)) && self.carried.is_none();
        if starts {
            self.carried = Some(carried);
        }
        starts
    }

    /// The pane under the pointer, if what is dragged would go to it: it
    /// takes it, and no new pane would go there.
    pub fn taker<'a>(&self, chrome: &'a WindowChrome) -> Option<&'a ShownPane> {
        let (x, y) = self.position;
        let carried = self.carried.as_ref()?;
        let pane = chrome.pane_at(x, y).filter(|pane| carried.takers.contains(&pane.key))?;
        self.new_pane_place(chrome).is_none().then_some(pane)
    }

    /// Where a new pane for what is dragged would go: not in the place of
    /// another.
    fn new_pane_place(&self, chrome: &WindowChrome) -> Option<(Target, Arrival)> {
        let drop = self.carried.as_ref().and_then(|_| self.drop_target(chrome))?;
        let in_its_place = matches!((drop.target, drop.arrival), (Target::Pane(_), Arrival::Swap));
        (!in_its_place).then_some((drop.target, drop.arrival))
    }

    fn landing(&self, chrome: &WindowChrome) -> Option<Landing> {
        if let Some((target, arrival)) = self.new_pane_place(chrome) {
            let kind = self.carried.as_ref()?.kind.clone()?;
            return Some(Landing::NewPane(kind, target, arrival));
        }
        self.taker(chrome).map(|pane| Landing::Pane(pane.key))
    }

    /// A step of the drag.
    pub(super) fn carry_step(&mut self, chrome: &WindowChrome) -> Vec<Effect> {
        self.note_drop_place(chrome);
        let cursor = if self.landing(chrome).is_some() { CursorIcon::Copy } else { CursorIcon::NotAllowed };
        vec![Effect::Cursor(cursor), Effect::Redraw]
    }

    /// The button went up over what is dragged, if something is.
    pub(super) fn drop_carried(&mut self, from: PaneKey, chrome: &WindowChrome) -> Vec<Effect> {
        let landing = self.landing(chrome);
        let Some(Carried { drag, .. }) = self.carried.take() else { return Vec::new() };
        self.drop_rest = None;
        let dropped = Effect::ContentDropped { from, drag, landing };
        vec![dropped, Effect::Cursor(CursorIcon::Default), Effect::Redraw]
    }
}
