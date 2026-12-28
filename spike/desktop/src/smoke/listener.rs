//! A local HTTP server that only records which paths were asked for.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;

#[derive(Clone)]
pub struct Listener {
    pub base: String,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Listener {
    pub fn start() -> Result<Self> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let listener = Self {
            base: format!("http://{}", server.local_addr()?),
            hits: Arc::default(),
        };
        let hits = listener.hits.clone();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let Ok(mut stream) = stream else { continue };
                let hits = hits.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buffer = [0; 2048];
                    let read = stream.read(&mut buffer).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]);
                    // A connection with no request still counts as contact.
                    let path = request.split_whitespace().nth(1).unwrap_or("(connect)");
                    if let Ok(mut hits) = hits.lock() {
                        hits.push(path.to_string());
                    }
                    let _ = stream.write_all(
                        b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                });
            }
        });
        Ok(listener)
    }

    pub fn hits(&self) -> Vec<String> {
        self.hits.lock().map(|h| h.clone()).unwrap_or_default()
    }
}
