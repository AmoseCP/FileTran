use std::{
    io,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::Serialize;
use tempfile::{NamedTempFile, TempDir, TempPath};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    sync::Semaphore,
};
use uuid::Uuid;

pub const QR_LIFETIME: Duration = Duration::from_secs(60);
pub const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_STORAGE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TEXT: usize = 32 * 1024;
const MAX_MESSAGES: usize = 500;
const MAX_PHONES: usize = 16;

pub type Shared = Arc<Transfer>;
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy)]
pub enum Error {
    Expired,
    Disconnected,
    Invalid,
    TooLarge,
    Full,
    Busy,
    Missing,
    Io,
}

impl Error {
    pub fn code(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Disconnected => "disconnected",
            Self::Invalid => "invalid",
            Self::TooLarge => "tooLarge",
            Self::Full => "full",
            Self::Busy => "busy",
            Self::Missing => "missing",
            Self::Io => "io",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sender {
    Computer,
    Phone,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Payload {
    Text {
        text: Arc<str>,
    },
    File {
        name: String,
        size: u64,
        #[serde(skip)]
        path: Arc<TempPath>,
    },
}

#[derive(Clone, Serialize)]
pub struct Message {
    pub id: u64,
    pub sender: Sender,
    #[serde(flatten)]
    pub payload: Payload,
}

#[derive(Clone, Copy)]
pub struct Phone {
    pub key: Uuid,
    pub number: u64,
}

struct Connection {
    phone: Phone,
    messages: Vec<Message>,
}

struct Invitation {
    token: Uuid,
    deadline: Instant,
}

struct Ledger {
    invitation: Option<Invitation>,
    phones: Vec<Connection>,
    next_phone: u64,
    next_message: u64,
    stored_bytes: u64,
    message_count: usize,
}

pub struct Transfer {
    ledger: Mutex<Ledger>,
    spool: TempDir,
    writers: Semaphore,
    pub port: u16,
}

impl Transfer {
    pub fn new(port: u16) -> io::Result<Shared> {
        Ok(Arc::new(Self {
            ledger: Mutex::new(Ledger {
                invitation: None,
                phones: Vec::new(),
                next_phone: 1,
                next_message: 1,
                stored_bytes: 0,
                message_count: 0,
            }),
            spool: tempfile::Builder::new().prefix("filetran-").tempdir()?,
            writers: Semaphore::new(4),
            port,
        }))
    }

    pub fn refresh(&self) -> (Uuid, Instant) {
        let token = Uuid::new_v4();
        let deadline = Instant::now() + QR_LIFETIME;
        self.ledger.lock().unwrap().invitation = Some(Invitation { token, deadline });
        (token, deadline)
    }

    pub fn pair(&self, token: Uuid, existing: Option<Uuid>) -> Result<Phone> {
        let mut ledger = self.ledger.lock().unwrap();
        let valid = ledger.invitation.as_ref().is_some_and(|invitation| {
            invitation.token == token && Instant::now() < invitation.deadline
        });
        if !valid {
            return Err(Error::Expired);
        }
        if let Some(phone) = ledger
            .phones
            .iter()
            .find(|entry| Some(entry.phone.key) == existing)
        {
            return Ok(phone.phone);
        }
        if ledger.phones.len() >= MAX_PHONES {
            return Err(Error::Full);
        }

        let phone = Phone {
            key: Uuid::new_v4(),
            number: ledger.next_phone,
        };
        ledger.next_phone += 1;
        ledger.phones.push(Connection {
            phone,
            messages: Vec::new(),
        });
        Ok(phone)
    }

    pub fn phones(&self) -> Vec<Phone> {
        self.ledger
            .lock()
            .unwrap()
            .phones
            .iter()
            .map(|connection| connection.phone)
            .collect()
    }

    pub fn disconnect(&self, key: Uuid) {
        let mut ledger = self.ledger.lock().unwrap();
        if let Some(index) = ledger
            .phones
            .iter()
            .position(|entry| entry.phone.key == key)
        {
            let entry = ledger.phones.remove(index);
            for message in &entry.messages {
                if let Payload::File { size, .. } = message.payload {
                    ledger.stored_bytes -= size;
                }
            }
            ledger.message_count -= entry.messages.len();
            drop(ledger);
            drop(entry);
        }
    }

    pub fn messages(&self, key: Uuid, after: u64) -> Result<(Phone, Vec<Message>)> {
        let ledger = self.ledger.lock().unwrap();
        let entry = ledger
            .phones
            .iter()
            .find(|entry| entry.phone.key == key)
            .ok_or(Error::Disconnected)?;
        let start = entry
            .messages
            .partition_point(|message| message.id <= after);
        Ok((entry.phone, entry.messages[start..].to_vec()))
    }

    pub fn attachment(&self, key: Uuid, id: u64) -> Result<(String, u64, Arc<TempPath>)> {
        let ledger = self.ledger.lock().unwrap();
        let entry = ledger
            .phones
            .iter()
            .find(|entry| entry.phone.key == key)
            .ok_or(Error::Disconnected)?;
        match entry.messages.iter().find(|message| message.id == id) {
            Some(Message {
                payload: Payload::File { name, size, path },
                ..
            }) => Ok((name.clone(), *size, path.clone())),
            _ => Err(Error::Missing),
        }
    }

    pub fn send_text(&self, key: Uuid, sender: Sender, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            return Err(Error::Invalid);
        }
        if text.len() > MAX_TEXT {
            return Err(Error::TooLarge);
        }
        self.append(key, sender, Payload::Text { text: text.into() })
    }

    pub async fn send_path(&self, key: Uuid, source: PathBuf) -> Result<()> {
        let name = source
            .file_name()
            .map(|name| name.to_string_lossy())
            .ok_or(Error::Invalid)?;
        let metadata = tokio::fs::metadata(&source).await.map_err(|_| Error::Io)?;
        if !metadata.is_file() {
            return Err(Error::Invalid);
        }
        let file = tokio::fs::File::open(&source)
            .await
            .map_err(|_| Error::Io)?;
        self.send_file(key, Sender::Computer, &name, Some(metadata.len()), file)
            .await
    }

    pub async fn send_file(
        &self,
        key: Uuid,
        sender: Sender,
        name: &str,
        length: Option<u64>,
        source: impl AsyncRead + Unpin,
    ) -> Result<()> {
        let name = safe_name(name)?;
        if length.is_some_and(|size| size > MAX_FILE) {
            return Err(Error::TooLarge);
        }
        {
            let ledger = self.ledger.lock().unwrap();
            if !ledger.phones.iter().any(|entry| entry.phone.key == key) {
                return Err(Error::Disconnected);
            }
        }
        let _permit = self.writers.try_acquire().map_err(|_| Error::Busy)?;
        let temp = NamedTempFile::new_in(self.spool.path()).map_err(|_| Error::Io)?;
        let (file, path) = temp.into_parts();
        let mut file = tokio::fs::File::from_std(file);
        let mut limited = source.take(MAX_FILE + 1);
        let size = tokio::io::copy(&mut limited, &mut file)
            .await
            .map_err(|_| Error::Io)?;
        if size > MAX_FILE {
            return Err(Error::TooLarge);
        }
        file.flush().await.map_err(|_| Error::Io)?;
        drop(file);
        self.append(
            key,
            sender,
            Payload::File {
                name,
                size,
                path: Arc::new(path),
            },
        )
    }

    fn append(&self, key: Uuid, sender: Sender, payload: Payload) -> Result<()> {
        let mut ledger = self.ledger.lock().unwrap();
        let index = ledger
            .phones
            .iter()
            .position(|entry| entry.phone.key == key)
            .ok_or(Error::Disconnected)?;
        let size = match &payload {
            Payload::File { size, .. } => *size,
            Payload::Text { .. } => 0,
        };
        if ledger.message_count >= MAX_MESSAGES || ledger.stored_bytes + size > MAX_STORAGE {
            return Err(Error::Full);
        }
        let id = ledger.next_message;
        ledger.next_message += 1;
        ledger.stored_bytes += size;
        ledger.message_count += 1;
        ledger.phones[index].messages.push(Message {
            id,
            sender,
            payload,
        });
        Ok(())
    }
}

fn safe_name(name: &str) -> Result<String> {
    let name = name
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .ok_or(Error::Invalid)?;
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() || name.len() > 240 {
        return Err(Error::Invalid);
    }
    let stem = name
        .split('.')
        .next()
        .unwrap()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(
                    suffix,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
    Ok(if reserved {
        format!("_{name}")
    } else {
        name.to_owned()
    })
}

pub fn addresses() -> Vec<Ipv4Addr> {
    let preferred = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| {
            // Connecting a UDP socket asks the OS for the default route without sending data.
            socket.connect((Ipv4Addr::new(192, 0, 2, 1), 80))?;
            socket.local_addr()
        })
        .ok()
        .and_then(|addr| match addr {
            SocketAddr::V4(addr) => Some(*addr.ip()),
            SocketAddr::V6(_) => None,
        });

    let mut addresses: Vec<_> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
            _ => None,
        })
        .collect();
    addresses.sort_by_key(|ip| {
        (
            Some(*ip) != preferred,
            !ip.is_private(),
            ip.is_link_local(),
            *ip,
        )
    });
    addresses.dedup();
    addresses
}

pub fn save_file(source: &Path, target: &Path) -> io::Result<()> {
    let parent = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    io::copy(&mut std::fs::File::open(source)?, &mut temp)?;
    temp.persist(target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitation_expires_at_sixty_seconds_without_ending_connections() {
        let transfer = Transfer::new(12345).unwrap();
        let before = Instant::now();
        let (token, deadline) = transfer.refresh();
        assert!(deadline >= before + Duration::from_secs(60));
        assert!(deadline <= Instant::now() + Duration::from_secs(60));
        let phone = transfer.pair(token, None).unwrap();

        // Advance the invitation to its deadline without sleeping for a minute.
        transfer
            .ledger
            .lock()
            .unwrap()
            .invitation
            .as_mut()
            .unwrap()
            .deadline = Instant::now();
        assert!(matches!(transfer.pair(token, None), Err(Error::Expired)));
        transfer
            .send_text(phone.key, Sender::Computer, "仍然连接")
            .unwrap();
        assert_eq!(transfer.messages(phone.key, 0).unwrap().1.len(), 1);
    }
}
