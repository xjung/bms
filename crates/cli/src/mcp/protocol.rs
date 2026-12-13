//! The wire: JSON-RPC 2.0, one request per line in, one response per line out.
//!
//! Only what an MCP client of this server needs is spoken — the handshake,
//! the tool list, tool calls, and a ping — and every response is a single
//! line, because the transport is lines.

use serde_json::{Value, json};

use super::tools::{Outcome, Tools};

/// The newest protocol revision this server speaks.
const LATEST: &str = "2025-06-18";

/// Every revision this server can answer in.
const KNOWN: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;

/// Answer one line of the session, or `None` when the line owes no answer
/// because it was a notification.
pub(crate) fn answer(line: &str, tools: &Tools) -> Option<String> {
    let message = match serde_json::from_str::<Value>(line) {
        Ok(message) => message,
        Err(error) => {
            return Some(failure(
                Value::Null,
                PARSE_ERROR,
                &format!("the line does not read as a JSON message: {error}"),
            ));
        }
    };
    if !message.is_object() {
        return Some(failure(
            Value::Null,
            INVALID_REQUEST,
            "a message is one object, not anything else",
        ));
    }
    let Some(id) = message.get("id").cloned() else {
        return None; // a notification: nothing is owed
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return Some(failure(id, INVALID_REQUEST, "a request names a method"));
    };
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));

    let outcome = match method {
        "initialize" => initialize(&params),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools.list() })),
        "tools/call" => call(&params, tools),
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        other => Err((
            METHOD_NOT_FOUND,
            format!("`{other}` is not a method this server speaks"),
        )),
    };
    Some(match outcome {
        Ok(result) => reply(id, result),
        Err((code, text)) => failure(id, code, &text),
    })
}

/// The handshake: agree on a revision, promise tools and nothing else, and
/// say in one breath what the session is for.
fn initialize(params: &Value) -> Result<Value, (i32, String)> {
    let asked = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(LATEST);
    let agreed = if KNOWN.contains(&asked) {
        asked
    } else {
        LATEST
    };
    Ok(json!({
        "protocolVersion": agreed,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "bms", "version": env!("CARGO_PKG_VERSION") },
        "instructions":
            "This server is bms's reference desk: the universal CSV format, the `bms` and \
             `bms-web` references, and the importer's own read-only validator. It reads no \
             database and reaches no network — for live data, ask the apps themselves as the \
             `web_reference` tool shows; to import, use the app.",
    }))
}

/// One tool call, with its outcome carried in the content rather than the
/// protocol: a tool that ran and failed is an answer, not a transport error.
fn call(params: &Value, tools: &Tools) -> Result<Value, (i32, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| (INVALID_PARAMS, "a tool call names the tool".to_owned()))?;
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(value) if value.is_object() => value.clone(),
        Some(_) => return Err((INVALID_PARAMS, "tool arguments are an object".to_owned())),
    };
    match tools.call(name, &arguments) {
        Ok(Outcome::Text(text)) => Ok(json!({ "content": [{ "type": "text", "text": text }] })),
        Ok(Outcome::Failed(text)) => Ok(json!({
            "content": [{ "type": "text", "text": text }],
            "isError": true
        })),
        Err(complaint) => Err((INVALID_PARAMS, complaint)),
    }
}

fn reply(id: Value, result: Value) -> String {
    serde_json::to_string(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
        .expect("JSON writes to a string")
}

fn failure(id: Value, code: i32, text: &str) -> String {
    serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": text }
    }))
    .expect("JSON writes to a string")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Tools {
        Tools::new()
    }

    fn parsed(answer: &str) -> Value {
        serde_json::from_str(answer).expect("the answer is one JSON line")
    }

    #[test]
    fn the_handshake_offers_tools_and_agrees_on_a_known_revision() {
        let answer = answer(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize",
                "params":{"protocolVersion":"2025-03-26"}}"#,
            &tools(),
        )
        .expect("a request is answered");
        let message = parsed(&answer);
        assert_eq!(message["id"], json!(1));
        assert_eq!(message["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(
            message["result"]["capabilities"],
            json!({ "tools": { "listChanged": false } }),
            "nothing but tools is promised"
        );
        assert_eq!(message["result"]["serverInfo"]["name"], "bms");
    }

    #[test]
    fn a_revision_nobody_here_speaks_is_answered_with_the_latest() {
        let answer = answer(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize",
                "params":{"protocolVersion":"1999-01-01"}}"#,
            &tools(),
        )
        .expect("a request is answered");
        assert_eq!(parsed(&answer)["result"]["protocolVersion"], LATEST);
    }

    #[test]
    fn a_notification_is_not_answered() {
        assert!(
            answer(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                &tools()
            )
            .is_none()
        );
    }

    #[test]
    fn an_unreadable_line_is_owed_a_parse_error() {
        let answer = answer("not json", &tools()).expect("even nonsense is answered");
        let message = parsed(&answer);
        assert_eq!(message["error"]["code"], json!(PARSE_ERROR));
        assert!(message["id"].is_null());
    }

    #[test]
    fn an_array_is_not_a_message() {
        let answer = answer("[1,2]", &tools()).expect("an answer is owed");
        assert_eq!(parsed(&answer)["error"]["code"], json!(INVALID_REQUEST));
    }

    #[test]
    fn a_method_nobody_here_speaks_is_named_back() {
        let answer = answer(
            r#"{"jsonrpc":"2.0","id":"a","method":"resources/read"}"#,
            &tools(),
        )
        .expect("an answer is owed");
        let message = parsed(&answer);
        assert_eq!(message["id"], json!("a"));
        assert_eq!(message["error"]["code"], json!(METHOD_NOT_FOUND));
    }

    #[test]
    fn a_call_of_an_unnamed_tool_is_refused_as_a_parameter_problem() {
        let answer = answer(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call",
                "params":{"name":"no such tool"}}"#,
            &tools(),
        )
        .expect("an answer is owed");
        assert_eq!(parsed(&answer)["error"]["code"], json!(INVALID_PARAMS));
    }

    #[test]
    fn a_ping_costs_nothing() {
        let answer = answer(r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#, &tools())
            .expect("an answer is owed");
        assert_eq!(parsed(&answer)["result"], json!({}));
    }
}
