//! The wire: JSON-RPC 2.0, one message per line. The variant of a message
//! is the `method` and its fields are the `params`.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, Write};

/// A decoded message, with its `id` when it is a request.
#[derive(Debug)]
pub struct Incoming<T> {
    pub id: Option<Value>,
    pub message: T,
}

/// Decodes one line. Missing or null `params` count as `{}`.
pub fn decode<T: DeserializeOwned>(line: &str) -> Result<Incoming<T>, String> {
    let message: Value = serde_json::from_str(line).map_err(|error| format!("not JSON: {error}"))?;
    let id = message.get("id").filter(|id| !id.is_null()).cloned();
    let method = message.get("method").and_then(Value::as_str).ok_or("no method")?;
    let params = message.get("params").filter(|value| !value.is_null()).cloned().unwrap_or_else(|| json!({}));
    let message = serde_json::from_value(json!({"method": method, "params": params}))
        .map_err(|error| format!("{method}: {error}"))?;
    Ok(Incoming { id, message })
}

fn write_line(writer: &mut impl Write, message: Value) -> io::Result<()> {
    let mut line = message.to_string();
    line.push('\n');
    writer.write_all(line.as_bytes())
}

fn envelope(message: &impl Serialize, id: Option<u64>) -> io::Result<Value> {
    let mut message = serde_json::to_value(message)?;
    let obj = message.as_object_mut().ok_or_else(|| io::Error::other("a message is an object"))?;
    obj.insert("jsonrpc".into(), "2.0".into());
    obj.entry("params").or_insert_with(|| json!({}));
    if let Some(id) = id {
        obj.insert("id".into(), id.into());
    }
    Ok(message)
}

/// Sends a notification.
pub fn send(writer: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    write_line(writer, envelope(message, None)?)
}

/// Sends a request, which expects a reply with the same `id`.
pub fn request(writer: &mut impl Write, id: u64, message: &impl Serialize) -> io::Result<()> {
    write_line(writer, envelope(message, Some(id))?)
}

/// Replies to a request.
pub fn reply(writer: &mut impl Write, id: &Value, result: Result<Value, String>) -> io::Result<()> {
    match result {
        Ok(value) => write_line(writer, json!({"jsonrpc": "2.0", "id": id, "result": value})),
        Err(error) => {
            write_line(writer, json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": error}}))
        }
    }
}

/// Decodes a reply: its result, or the message of its error.
pub fn decode_reply<R: DeserializeOwned>(line: &str) -> Result<R, String> {
    let reply: Value = serde_json::from_str(line).map_err(|_| "the host did not reply".to_string())?;
    if let Some(error) = reply.get("error") {
        return Err(error["message"].as_str().unwrap_or("error").to_string());
    }
    serde_json::from_value(reply["result"].clone()).map_err(|error| format!("unexpected reply: {error}"))
}
