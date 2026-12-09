//! Image downloads for avatars, emoji, attachments and embeds.
//!
//! Uses the same reqwest/rustls stack as the Discord connection (one TLS stack
//! in the binary instead of two) on one small background thread, with at most
//! a handful of downloads in flight at once.

use eframe::egui::{
    self,
    load::{BytesLoadResult, BytesLoader, BytesPoll, LoadError},
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

enum Entry {
    Pending,
    Ready { bytes: Arc<[u8]>, mime: Option<String> },
    Failed(String),
}

pub struct HttpLoader {
    cache: Arc<Mutex<HashMap<String, Entry>>>,
    tx: tokio::sync::mpsc::UnboundedSender<String>,
}

impl HttpLoader {
    pub const ID: &'static str = "ferrocord::HttpLoader";

    pub fn install(ctx: &egui::Context) {
        let cache: Arc<Mutex<HashMap<String, Entry>>> = Arc::default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let (c2, ctx2) = (cache.clone(), ctx.clone());
        std::thread::Builder::new()
            .name("images".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("image runtime");
                rt.block_on(async move {
                    let client = reqwest::Client::builder()
                        .user_agent(concat!("ferrocord/", env!("CARGO_PKG_VERSION")))
                        .timeout(Duration::from_secs(30))
                        .build()
                        .expect("image client");
                    let limit = Arc::new(tokio::sync::Semaphore::new(6));
                    while let Some(uri) = rx.recv().await {
                        let (client, cache, ctx, limit) = (client.clone(), c2.clone(), ctx2.clone(), limit.clone());
                        tokio::spawn(async move {
                            let _permit = limit.acquire().await;
                            let entry = match fetch(&client, &uri).await {
                                Ok((bytes, mime)) => Entry::Ready { bytes: bytes.into(), mime },
                                Err(e) => Entry::Failed(e),
                            };
                            let mut cache = cache.lock().unwrap();
                            // Skip if forgotten while loading.
                            if let Some(slot) = cache.get_mut(&uri) {
                                *slot = entry;
                                drop(cache);
                                ctx.request_repaint();
                            }
                        });
                    }
                });
            })
            .expect("image thread");
        ctx.add_bytes_loader(Arc::new(HttpLoader { cache, tx }));
    }
}

async fn fetch(client: &reqwest::Client, uri: &str) -> Result<(Vec<u8>, Option<String>), String> {
    let resp = client.get(uri).send().await.map_err(|e| format!("{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_owned());
    let bytes = resp.bytes().await.map_err(|e| format!("{e}"))?;
    Ok((bytes.to_vec(), mime))
}

impl BytesLoader for HttpLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, _ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !(uri.starts_with("https://") || uri.starts_with("http://")) {
            return Err(LoadError::NotSupported);
        }
        let mut cache = self.cache.lock().unwrap();
        match cache.get(uri) {
            Some(Entry::Ready { bytes, mime }) => Ok(BytesPoll::Ready {
                size: None,
                bytes: egui::load::Bytes::Shared(bytes.clone()),
                mime: mime.clone(),
            }),
            Some(Entry::Failed(e)) => Err(LoadError::Loading(e.clone())),
            Some(Entry::Pending) => Ok(BytesPoll::Pending { size: None }),
            None => {
                cache.insert(uri.to_owned(), Entry::Pending);
                let _ = self.tx.send(uri.to_owned());
                Ok(BytesPoll::Pending { size: None })
            }
        }
    }

    fn forget(&self, uri: &str) {
        self.cache.lock().unwrap().remove(uri);
    }

    fn forget_all(&self) {
        self.cache.lock().unwrap().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache
            .lock()
            .unwrap()
            .values()
            .map(|e| match e {
                Entry::Ready { bytes, .. } => bytes.len(),
                _ => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        self.cache.lock().unwrap().values().any(|e| matches!(e, Entry::Pending))
    }
}
