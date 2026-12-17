//! A small blocking WebSocket client used by WebSocket interfaces.
//!
//! Each interface gets one session with a worker thread: commands (send,
//! close) go in, events (connected, text, errors) come out. The UI polls the
//! event queue so the window never blocks on a socket.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{connect, Message};

use crate::model::WsMessage;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsStatus {
    Connecting,
    Connected,
    Closed,
    Error(String),
}

impl WsStatus {
    pub fn label(&self) -> &str {
        match self {
            WsStatus::Connecting => "连接中",
            WsStatus::Connected => "已连接",
            WsStatus::Closed => "已断开",
            WsStatus::Error(_) => "连接失败",
        }
    }
    pub fn connected(&self) -> bool {
        matches!(self, WsStatus::Connected)
    }
}

enum Command {
    Text(String),
    Close,
}

enum Event {
    Connected,
    Message(String),
    Error(String),
    Closed,
}

pub struct WsSession {
    pub api_id: u64,
    pub url: String,
    pub status: WsStatus,
    pub log: Vec<WsMessage>,
    tx: Option<Sender<Command>>,
    rx: Receiver<Event>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl WsSession {
    pub fn connect(api_id: u64, url: &str, headers: Vec<(String, String)>) -> Self {
        let (cmd_tx, cmd_rx) = channel::<Command>();
        let (evt_tx, evt_rx) = channel::<Event>();
        let target = url.to_string();
        let thread = std::thread::spawn(move || run(target, headers, cmd_rx, evt_tx));
        Self {
            api_id,
            url: url.to_string(),
            status: WsStatus::Connecting,
            log: vec![system(format!("正在连接 {url}"))],
            tx: Some(cmd_tx),
            rx: evt_rx,
            thread: Some(thread),
        }
    }

    /// Drain worker events. Returns true when anything changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        loop {
            match self.rx.try_recv() {
                Ok(Event::Connected) => {
                    self.status = WsStatus::Connected;
                    self.log.push(system("连接成功".to_string()));
                    changed = true;
                }
                Ok(Event::Message(text)) => {
                    self.log.push(WsMessage {
                        kind: "received".to_string(),
                        text,
                        at: clock(),
                    });
                    changed = true;
                }
                Ok(Event::Error(error)) => {
                    self.status = WsStatus::Error(error.clone());
                    self.log.push(WsMessage {
                        kind: "error".to_string(),
                        text: error,
                        at: clock(),
                    });
                    changed = true;
                }
                Ok(Event::Closed) => {
                    self.status = WsStatus::Closed;
                    self.log.push(system("连接已关闭".to_string()));
                    changed = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if self.status == WsStatus::Connected {
                        self.status = WsStatus::Closed;
                        changed = true;
                    }
                    break;
                }
            }
        }
        if self.log.len() > 400 {
            let extra = self.log.len() - 400;
            self.log.drain(0..extra);
        }
        changed
    }

    pub fn send_text(&mut self, text: String) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::Text(text.clone()));
            self.log.push(WsMessage {
                kind: "sent".to_string(),
                text,
                at: clock(),
            });
        }
    }

    pub fn close(&mut self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::Close);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        self.tx = None;
        if self.status != WsStatus::Error(String::new()) {
            self.status = WsStatus::Closed;
        }
    }
}

impl Drop for WsSession {
    fn drop(&mut self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::Close);
        }
        self.tx = None;
    }
}

fn clock() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

fn system(text: String) -> WsMessage {
    WsMessage {
        kind: "system".to_string(),
        text,
        at: clock(),
    }
}

fn set_timeout(socket: &mut tungstenite::WebSocket<MaybeTlsStream<std::net::TcpStream>>) {
    let timeout = Some(Duration::from_millis(200));
    match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => {
            let _ = stream.set_read_timeout(timeout);
            let _ = stream.set_write_timeout(timeout);
        }
        MaybeTlsStream::Rustls(stream) => {
            let _ = stream.sock.set_read_timeout(timeout);
            let _ = stream.sock.set_write_timeout(timeout);
        }
        _ => {}
    }
}

fn run(
    url: String,
    headers: Vec<(String, String)>,
    cmd_rx: Receiver<Command>,
    evt_tx: Sender<Event>,
) {
    let mut request = match url.as_str().into_client_request() {
        Ok(request) => request,
        Err(error) => {
            let _ = evt_tx.send(Event::Error(format!("地址无效：{error}")));
            return;
        }
    };
    for (key, value) in headers {
        if let (Ok(name), Some(value)) = (
            key.parse::<tungstenite::http::HeaderName>(),
            tungstenite::http::HeaderValue::from_bytes(value.as_bytes()).ok(),
        ) {
            request.headers_mut().insert(name, value);
        }
    }

    let (mut socket, _response) = match connect(request) {
        Ok(pair) => pair,
        Err(error) => {
            let _ = evt_tx.send(Event::Error(error.to_string()));
            return;
        }
    };
    set_timeout(&mut socket);
    let _ = evt_tx.send(Event::Connected);

    loop {
        let mut closing = false;
        while let Ok(command) = cmd_rx.try_recv() {
            match command {
                Command::Text(text) => {
                    if let Err(error) = socket.send(Message::Text(text.into())) {
                        let _ = evt_tx.send(Event::Error(error.to_string()));
                        closing = true;
                        break;
                    }
                }
                Command::Close => {
                    let _ = socket.close(None);
                    closing = true;
                    break;
                }
            }
        }
        if closing {
            let _ = evt_tx.send(Event::Closed);
            break;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let _ = evt_tx.send(Event::Message(text.to_string()));
            }
            Ok(Message::Binary(bytes)) => {
                let _ = evt_tx.send(Event::Message(format!("<二进制数据 {} 字节>", bytes.len())));
            }
            Ok(Message::Ping(payload)) => {
                let _ = socket.send(Message::Pong(payload));
            }
            Ok(Message::Pong(_)) => {}
            Ok(Message::Close(_)) => {
                let _ = evt_tx.send(Event::Closed);
                break;
            }
            Ok(Message::Frame(_)) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => {
                let _ = evt_tx.send(Event::Error(error.to_string()));
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn connects_sends_and_receives_text() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                if let Ok(mut socket) = tungstenite::accept(stream) {
                    let _ = socket.read();
                    let _ = socket.send(Message::Text("echo:hi".into()));
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        });

        let mut session = WsSession::connect(1, &format!("ws://{addr}"), Vec::new());
        for _ in 0..40 {
            session.poll();
            if session.status.connected() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(session.status.connected(), "client did not connect");
        session.send_text("hi".to_string());
        for _ in 0..40 {
            session.poll();
            if session
                .log
                .iter()
                .any(|item| item.kind == "received" && item.text == "echo:hi")
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(session
            .log
            .iter()
            .any(|item| item.kind == "received" && item.text == "echo:hi"));
        assert!(session.log.iter().any(|item| item.kind == "sent"));
        session.close();
    }
}
