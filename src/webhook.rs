// webhook.rs — send HTTP POST alerts to a webhook endpoint

use std::io::Write;
use std::net::TcpStream;

const WEBHOOK_HOST: &str = "localhost:8080";
const WEBHOOK_PATH: &str = "/alert";

// send a JSON payload to the webhook endpoint
pub fn send(level: &str, msg: &str) {
    let body = format!("{{\"level\":\"{level}\",\"message\":\"{msg}\"}}");
    let request = format!(
        "POST {WEBHOOK_PATH} HTTP/1.1\r\n\
         Host: {WEBHOOK_HOST}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n\
         {body}",
        body.len()
    );

    if let Ok(mut stream) = TcpStream::connect(WEBHOOK_HOST) {
        let _ = stream.write_all(request.as_bytes());
    }
}