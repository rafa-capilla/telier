//! The shapes of the pointer, by their CSS names.

use cef::CursorType;

pub fn name(shape: CursorType) -> &'static str {
    const NAMES: &[(CursorType, &str)] = &[
        (CursorType::HAND, "pointer"),
        (CursorType::IBEAM, "text"),
        (CursorType::CROSS, "crosshair"),
        (CursorType::WAIT, "wait"),
        (CursorType::HELP, "help"),
        (CursorType::EASTRESIZE, "e-resize"),
        (CursorType::NORTHRESIZE, "n-resize"),
        (CursorType::NORTHEASTRESIZE, "ne-resize"),
        (CursorType::NORTHWESTRESIZE, "nw-resize"),
        (CursorType::SOUTHRESIZE, "s-resize"),
        (CursorType::SOUTHEASTRESIZE, "se-resize"),
        (CursorType::SOUTHWESTRESIZE, "sw-resize"),
        (CursorType::WESTRESIZE, "w-resize"),
        (CursorType::NORTHSOUTHRESIZE, "ns-resize"),
        (CursorType::EASTWESTRESIZE, "ew-resize"),
        (CursorType::COLUMNRESIZE, "col-resize"),
        (CursorType::ROWRESIZE, "row-resize"),
        (CursorType::MOVE, "move"),
        (CursorType::VERTICALTEXT, "vertical-text"),
        (CursorType::CELL, "cell"),
        (CursorType::CONTEXTMENU, "context-menu"),
        (CursorType::ALIAS, "alias"),
        (CursorType::PROGRESS, "progress"),
        (CursorType::NODROP, "no-drop"),
        (CursorType::COPY, "copy"),
        (CursorType::NONE, "none"),
        (CursorType::NOTALLOWED, "not-allowed"),
        (CursorType::ZOOMIN, "zoom-in"),
        (CursorType::ZOOMOUT, "zoom-out"),
        (CursorType::GRAB, "grab"),
        (CursorType::GRABBING, "grabbing"),
    ];
    NAMES.iter().find(|(known, _)| *known == shape).map_or("default", |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_shapes() {
        assert_eq!((name(CursorType::HAND), name(CursorType::IBEAM)), ("pointer", "text"));
        assert_eq!((name(CursorType::POINTER), name(CursorType::CUSTOM)), ("default", "default"));
    }
}
