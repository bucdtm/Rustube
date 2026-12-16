use crate::downloader::{clean_url, MediaFormat};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;

pub const MCP_PORT: u16 = 47821;
pub const MCP_ADDR: &str = "127.0.0.1:47821";

#[derive(Debug, Clone)]
pub struct McpDownloadRequest {
    pub url: String,
    pub format: MediaFormat,
    pub auto_start: bool,
}

/// Spawns a local MCP (Model Context Protocol) Streamable HTTP JSON-RPC 2.0 server
/// on `127.0.0.1:47821` (`POST /mcp`).
/// Returns `true` if the listener bound successfully.
pub fn start_mcp_server<F>(tx: Sender<McpDownloadRequest>, on_event: F) -> bool
where
    F: Fn() + Send + Sync + 'static,
{
    let listener = match TcpListener::bind(MCP_ADDR) {
        Ok(l) => l,
        Err(_) => return false,
    };

    let on_event = Arc::new(on_event);

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx_clone = tx.clone();
            let cb_clone = Arc::clone(&on_event);
            thread::spawn(move || {
                handle_connection(stream, tx_clone, cb_clone);
            });
        }
    });

    true
}

fn handle_connection<F>(mut stream: TcpStream, tx: Sender<McpDownloadRequest>, on_event: Arc<F>)
where
    F: Fn() + Send + Sync,
{
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut reader = BufReader::new(&stream);

    // Read request line
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let path = parts[1];

    // Read headers
    let mut content_length: usize = 0;
    loop {
        let mut header_line = String::new();
        match reader.read_line(&mut header_line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = header_line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.eq_ignore_ascii_case("Content-Length") {
                        content_length = v.trim().parse().unwrap_or(0);
                    }
                }
            }
        }
    }

    // Handle CORS preflight
    if method == "OPTIONS" {
        write_http_response(&mut stream, "204 No Content", "text/plain", "");
        return;
    }

    // Health check
    if method == "GET" && (path == "/health" || path == "/") {
        let body = json!({
            "status": "ok",
            "server": "mp3-downloader-mcp",
            "endpoint": "/mcp"
        })
        .to_string();
        write_http_response(&mut stream, "200 OK", "application/json", &body);
        return;
    }

    if method != "POST" || path != "/mcp" {
        write_http_response(
            &mut stream,
            "404 Not Found",
            "application/json",
            r#"{"error":"Use POST /mcp for MCP JSON-RPC 2.0 requests"}"#,
        );
        return;
    }

    // Read body
    let mut body_bytes = vec![0u8; content_length.min(1024 * 1024)];
    if content_length > 0 && reader.read_exact(&mut body_bytes).is_err() {
        write_http_response(
            &mut stream,
            "400 Bad Request",
            "application/json",
            r#"{"error":"Failed to read request body"}"#,
        );
        return;
    }

    let req: Value = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(e) => {
            let err = json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": format!("Parse error: {e}") }
            })
            .to_string();
            write_http_response(&mut stream, "400 Bad Request", "application/json", &err);
            return;
        }
    };

    let id = req.get("id").cloned();
    let rpc_method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    // Notifications (no id or notifications/*)
    if rpc_method == "notifications/initialized" || id.is_none() {
        write_http_response(&mut stream, "202 Accepted", "application/json", "");
        return;
    }

    let id_val = id.unwrap_or(Value::Null);

    let response = match rpc_method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "protocolVersion": "2025-03-26",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "mp3-downloader-mcp",
                    "version": "0.2.0"
                }
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "tools": [
                    {
                        "name": "download_media",
                        "description": "Send a video or audio URL to MP3 Downloader and start downloading it.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "url": {
                                    "type": "string",
                                    "description": "The media URL (e.g. YouTube video or shorts URL)"
                                },
                                "format": {
                                    "type": "string",
                                    "enum": ["mp3", "mp4"],
                                    "default": "mp3",
                                    "description": "Output format: mp3 (audio) or mp4 (video)"
                                },
                                "auto_start": {
                                    "type": "boolean",
                                    "default": true,
                                    "description": "Start downloading immediately"
                                }
                            },
                            "required": ["url"]
                        }
                    }
                ]
            }
        }),
        "tools/call" => {
            let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(Value::Null);

            if tool_name == "download_media" {
                let url = args
                    .get("url")
                    .and_then(|u| u.as_str())
                    .map(clean_url)
                    .unwrap_or_default();

                if url.is_empty() {
                    json!({
                        "jsonrpc": "2.0",
                        "id": id_val,
                        "result": {
                            "content": [{ "type": "text", "text": "Missing required argument: url" }],
                            "isError": true
                        }
                    })
                } else {
                    let format_str = args
                        .get("format")
                        .and_then(|f| f.as_str())
                        .unwrap_or("mp3");
                    let format = MediaFormat::from_str_lossy(format_str);
                    let auto_start = args
                        .get("auto_start")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(true);

                    let sent = tx
                        .send(McpDownloadRequest {
                            url: url.clone(),
                            format,
                            auto_start,
                        })
                        .is_ok();
                    on_event();

                    if sent {
                        json!({
                            "jsonrpc": "2.0",
                            "id": id_val,
                            "result": {
                                "content": [{
                                    "type": "text",
                                    "text": format!("Queued {} download for {}", format.display_upper(), url)
                                }],
                                "isError": false
                            }
                        })
                    } else {
                        json!({
                            "jsonrpc": "2.0",
                            "id": id_val,
                            "result": {
                                "content": [{ "type": "text", "text": "Downloader GUI channel closed" }],
                                "isError": true
                            }
                        })
                    }
                }
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "error": {
                        "code": -32602,
                        "message": format!("Unknown tool: {tool_name}")
                    }
                })
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {rpc_method}")
            }
        }),
    };

    write_http_response(
        &mut stream,
        "200 OK",
        "application/json",
        &response.to_string(),
    );
}

fn write_http_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: POST, GET, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Connection: close\r\n\
         \r\n\
         {body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}
