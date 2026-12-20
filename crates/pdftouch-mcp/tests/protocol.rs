//! The M1 skeleton: protocol messages, help, status, errors.

use pdftouch_mcp::{INSTRUCTIONS, PROTOCOL_VERSION, Server, Tool, handle_line};
use serde_json::{Value, json};

fn ask(server: &mut Server, request: Value) -> Value {
    let reply = handle_line(server, &request.to_string()).expect("a request gets a reply");
    serde_json::from_str(&reply).expect("the reply is JSON")
}

fn call(server: &mut Server, name: &str, arguments: Value) -> Value {
    ask(
        server,
        json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
               "params": {"name": name, "arguments": arguments}}),
    )["result"]
        .clone()
}

fn error_of(result: &Value) -> Value {
    assert_eq!(result["isError"], true);
    serde_json::from_str(result["content"][0]["text"].as_str().expect("text")).expect("json")
}

#[test]
fn initialize_introduces_the_server() {
    let mut server = Server::new();
    let reply = ask(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": PROTOCOL_VERSION, "capabilities": {},
                          "clientInfo": {"name": "test", "version": "0"}}}),
    );
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(reply["result"]["serverInfo"]["name"], "pdftouch-mcp");
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    assert_eq!(reply["result"]["instructions"], INSTRUCTIONS);
    let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    assert_eq!(handle_line(&mut server, &note.to_string()), None);
    assert!(server.is_initialized());
}

#[test]
fn ping_answers_empty() {
    let mut server = Server::new();
    let reply = ask(
        &mut server,
        json!({"jsonrpc": "2.0", "id": "p", "method": "ping"}),
    );
    assert_eq!(reply["id"], "p");
    assert_eq!(reply["result"], json!({}));
}

#[test]
fn tools_list_comes_from_the_tool_table() {
    let mut server = Server::new();
    let reply = ask(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    );
    let names: Vec<&str> = reply["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    let table: Vec<&str> = Tool::ALL.iter().map(|tool| tool.name()).collect();
    assert_eq!(names, table);
    for wanted in [
        "help",
        "status",
        "open_document",
        "new_document",
        "list_documents",
        "document_info",
        "close_document",
        "list_objects",
        "get_object",
        "find_text",
        "render_page",
        "render_object",
    ] {
        assert!(names.contains(&wanted), "{wanted} is missing");
    }
    for tool in reply["result"]["tools"].as_array().expect("tools") {
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
}

#[test]
fn help_overview_lists_the_tools() {
    let mut server = Server::new();
    let result = call(&mut server, "help", json!({}));
    assert!(result.get("isError").is_none());
    let text = result["content"][0]["text"].as_str().expect("text");
    assert!(text.starts_with(INSTRUCTIONS));
    assert!(text.contains("- help:") && text.contains("- status:"));
    let errors = call(&mut server, "help", json!({"topic": "errors"}));
    assert!(
        errors["content"][0]["text"]
            .as_str()
            .expect("text")
            .contains("stale")
    );
}

#[test]
fn help_rejects_an_unknown_topic() {
    let mut server = Server::new();
    let error = error_of(&call(&mut server, "help", json!({"topic": "nope"})));
    assert_eq!(error["code"], "invalid_argument");
}

#[test]
fn status_is_idle() {
    let mut server = Server::new();
    let result = call(&mut server, "status", json!({}));
    let data: Value =
        serde_json::from_str(result["content"][0]["text"].as_str().expect("text")).expect("json");
    assert_eq!(
        data,
        json!({"busy": false, "jobs": [], "waiting_for": "nothing"})
    );
    let error = error_of(&call(&mut server, "status", json!({"job": 3})));
    assert_eq!(error["code"], "not_found");
    assert_eq!(error["retryable"], false);
    assert!(error["hint"].is_string());
}

#[test]
fn unknown_tool_is_not_found() {
    let mut server = Server::new();
    let error = error_of(&call(&mut server, "frobnicate", json!({})));
    assert_eq!(error["code"], "not_found");
}

#[test]
fn unknown_method_is_32601() {
    let mut server = Server::new();
    let reply = ask(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 4, "method": "resources/list"}),
    );
    assert_eq!(reply["error"]["code"], -32601);
    let note = json!({"jsonrpc": "2.0", "method": "notifications/whatever"});
    assert_eq!(handle_line(&mut server, &note.to_string()), None);
}

#[test]
fn broken_json_is_32700_and_the_server_goes_on() {
    let mut server = Server::new();
    for bad in ["{not json", "[1,2", "\u{0}", "42", "{\"id\":1}"] {
        let reply: Value =
            serde_json::from_str(&handle_line(&mut server, bad).expect("reply")).expect("json");
        let code = reply["error"]["code"].as_i64().expect("code");
        assert!(code == -32700 || code == -32600, "{bad}: {code}");
    }
    let reply: Value =
        serde_json::from_str(&handle_line(&mut server, "{oops").expect("reply")).expect("json");
    assert_eq!(reply["error"]["code"], -32700);
    let reply = ask(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 5, "method": "ping"}),
    );
    assert_eq!(reply["result"], json!({}));
    assert_eq!(handle_line(&mut server, "   "), None);
}

#[test]
fn every_tool_in_the_table_is_dispatched() {
    // Empty arguments are wrong for most tools, right for a few; either way the tool is known
    // (never "no tool named"), the answer is typed, and the server stays up.
    let mut server = Server::new();
    for tool in Tool::ALL {
        let result = call(&mut server, tool.name(), json!({}));
        if result["isError"] == true {
            let error = error_of(&result);
            let message = error["message"].as_str().unwrap_or_default();
            assert!(!message.starts_with("no tool named"), "{}", tool.name());
        }
    }
    let reply = ask(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 9, "method": "ping"}),
    );
    assert_eq!(reply["result"], json!({}));
}

/// M-8: `ocr_image` is listed like every tool (a list without it came from an old program),
/// and `help` names the version and the count of tools.
#[test]
fn ocr_image_is_listed_and_help_names_the_version() {
    let mut server = pdftouch_mcp::Server::new();
    let reply = pdftouch_mcp::handle_line(
        &mut server,
        &serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string(),
    )
    .expect("a reply");
    let reply: serde_json::Value = serde_json::from_str(&reply).expect("JSON");
    let names: Vec<&str> = reply["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(names.contains(&"ocr_image"));
    let help = pdftouch_mcp::handle_line(
        &mut server,
        &serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                            "params": {"name": "help", "arguments": {}}})
        .to_string(),
    )
    .expect("a reply");
    let wanted = format!(
        "pdftouch-mcp {}, {} tools",
        env!("CARGO_PKG_VERSION"),
        names.len()
    );
    assert!(help.contains(&wanted), "{help}");
}
