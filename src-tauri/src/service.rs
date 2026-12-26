//! Probe only the disposable listener we own. Never resolve a target by PID or port.
use serde::Serialize;
use std::{
    io::{self, Write},
    net::{SocketAddr, TcpListener},
    sync::mpsc,
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Serialize)]
pub struct ServiceView {
    port: Option<u16>,
    generation: u64,
    granted: bool,
}

#[derive(Default)]
pub struct Probe {
    generation: u64,
    grant: Option<u64>,
    worker: Option<Worker>,
}

struct Worker {
    address: SocketAddr,
    cancel: mpsc::Sender<()>,
    task: Option<thread::JoinHandle<()>>,
}

impl Worker {
    fn start() -> io::Result<Self> {
        let socket = TcpListener::bind(("127.0.0.1", 0))?;
        socket.set_nonblocking(true)?;
        let address = socket.local_addr()?;
        let (cancel, rx) = mpsc::channel();
        let task = thread::Builder::new()
            .name("m0-local".into())
            .spawn(move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    rx.recv_timeout(Duration::from_millis(40))
                {
                    if let Ok((mut stream, _)) = socket.accept() {
                        // No control endpoint or user-supplied responses.
                        let _ =
                            stream.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 5\r\n\r\nM0 OK");
                    }
                }
            })?;
        Ok(Self {
            address,
            cancel,
            task: Some(task),
        })
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.cancel.send(());
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}
impl Probe {
    pub fn view(&self) -> ServiceView {
        ServiceView {
            generation: self.generation,
            port: self.worker.as_ref().map(|w| w.address.port()),
            granted: self.grant == Some(self.generation),
        }
    }
    pub fn act(&mut self, action: &str, expected: u64) -> Result<&'static str, String> {
        if expected != self.generation {
            return Err("服务实例已变更，请刷新状态".into());
        }
        match (action, self.worker.is_some()) {
            ("start", false) => {
                self.worker = Some(Worker::start().map_err(|e| e.to_string())?);
                self.generation += 1;
                self.grant = None;
                Ok("样例服务已启动 · 只读")
            }
            ("grant", true) => {
                self.grant = Some(expected);
                Ok("已授权本次运行")
            }
            ("revoke", true) => {
                self.grant = None;
                Ok("授权已撤销，服务仍在运行")
            }
            ("stop", true) if self.grant == Some(expected) => {
                self.grant = None;
                self.worker = None;
                Ok("样例服务已停止")
            }
            ("stop", true) => Err("请先授权接管此实例".into()),
            _ => Err("当前状态不支持此操作".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    fn live_listener_and_revocation() {
        let mut p = Probe::default();
        p.act("start", 0).unwrap();
        let addr = p.worker.as_ref().unwrap().address;
        assert!(addr.ip().is_loopback());
        assert!(p.act("stop", 1).is_err());
        p.act("grant", 1).unwrap();
        p.act("revoke", 1).unwrap();
        assert!(p.act("stop", 1).is_err());
        let mut stream = std::net::TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut message = String::new();
        stream.read_to_string(&mut message).unwrap();
        assert!(message.ends_with("M0 OK"));
        p.act("grant", 1).unwrap();
        p.act("stop", 1).unwrap();
        assert!(p.view().port.is_none());
        assert!(TcpListener::bind(addr).is_ok());
    }
    #[test]
    fn stale_grant_does_not_control_replacement() {
        let mut p = Probe::default();
        p.act("start", 0).unwrap();
        p.act("grant", 1).unwrap();
        p.act("stop", 1).unwrap();
        p.act("start", 1).unwrap();
        assert!(p.act("grant", 1).is_err());
        assert!(p.act("stop", 2).is_err());
        assert!(!p.view().granted);
    }
}
