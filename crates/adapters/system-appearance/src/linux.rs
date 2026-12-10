//! The portal of the desktop (D-Bus): its setting, read once and then each
//! time it changes.

use crate::{of_color_scheme, Preference};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedValue, Value};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

/// Calls `on_change` with what the desktop asks for now, and again each
/// time it changes, from a thread of its own. A desktop without the portal
/// is reported, and nothing is called.
pub fn follow(on_change: impl Fn(Preference) + Send + 'static) {
    let spawned = std::thread::Builder::new().name("system-appearance".into()).spawn(move || {
        if let Err(error) = watch(&on_change) {
            eprintln!("telier: cannot follow the desktop's dark or light: {error}");
        }
    });
    if let Err(error) = spawned {
        eprintln!("telier: cannot follow the desktop's dark or light: {error}");
    }
}

fn watch(on_change: &dyn Fn(Preference)) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let settings = Proxy::new(&connection, SERVICE, OBJECT, SETTINGS)?;
    // Listened to before reading, not to miss a change in between.
    let changes = settings.receive_signal("SettingChanged")?;
    // `Read`, of older portals, wraps the value once more.
    let now: zbus::Result<OwnedValue> = settings.call("ReadOne", &(NAMESPACE, KEY));
    let now = now.or_else(|_| settings.call("Read", &(NAMESPACE, KEY)))?;
    if let Some(preference) = scheme_in(&now).and_then(of_color_scheme) {
        on_change(preference);
    }
    for change in changes {
        let (namespace, key, value): (String, String, OwnedValue) = change.body().deserialize()?;
        if (namespace.as_str(), key.as_str()) == (NAMESPACE, KEY) {
            if let Some(preference) = scheme_in(&value).and_then(of_color_scheme) {
                on_change(preference);
            }
        }
    }
    Ok(())
}

fn scheme_in(value: &Value) -> Option<u32> {
    match value {
        Value::U32(scheme) => Some(*scheme),
        Value::Value(inner) => scheme_in(inner),
        _ => None,
    }
}
