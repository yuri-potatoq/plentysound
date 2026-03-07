use anyhow::{Context, Result};
use memmap2::Mmap;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

pub struct AudioCache {
    cache_dir: PathBuf,
    metadata: Mutex<CacheMetadata>,
    max_size_mb: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheMetadata {
    entries: HashMap<String, CacheEntry>,
    lru_order: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CacheEntry {
    hash: String,
    original_path: PathBuf,
    cache_file: PathBuf,
    size_bytes: usize,
    sample_rate: u32,
    channels: u32,
    duration_seconds: f32,
    #[serde(with = "systemtime_serde")]
    last_accessed: SystemTime,
}

mod systemtime_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::time::{SystemTime, UNIX_EPOCH};

    pub fn serialize<S>(time: &SystemTime, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let duration = time
            .duration_since(UNIX_EPOCH)
            .map_err(serde::ser::Error::custom)?;
        duration.as_secs().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<SystemTime, D::Error>
    where
        D: Deserializer<'de>,
    {
        let secs = u64::deserialize(deserializer)?;
        Ok(UNIX_EPOCH + std::time::Duration::from_secs(secs))
    }
}

pub struct CachedAudio {
    mmap: Mmap,
    pub sample_rate: u32,
    pub channels: u32,
    pub duration_seconds: f32,
}

impl CachedAudio {
    pub fn as_samples(&self) -> &[f32] {
        unsafe {
            std::slice::from_raw_parts(
                self.mmap.as_ptr() as *const f32,
                self.mmap.len() / std::mem::size_of::<f32>(),
            )
        }
    }

    pub fn samples_vec(&self) -> Vec<f32> {
        self.as_samples().to_vec()
    }
}

impl AudioCache {
    pub fn new(max_size_mb: usize) -> Result<Self> {
        let cache_dir = Self::cache_dir_path()?;
        std::fs::create_dir_all(&cache_dir)?;
        let metadata = Self::load_metadata(&cache_dir)?;
        Ok(Self {
            cache_dir,
            metadata: Mutex::new(metadata),
            max_size_mb,
        })
    }

    fn cache_dir_path() -> Result<PathBuf> {
        let data_dir = dirs::data_local_dir()
            .context("No local data directory")?;
        Ok(data_dir.join("plentysound").join("audio_cache"))
    }

    /// Get or create cached audio file
    pub fn get_or_process(&self, path: &Path) -> Result<CachedAudio> {
        let hash = self.hash_path(path);
        let mut metadata = self.metadata.lock().unwrap();

        // Check if cached
        if let Some(entry) = metadata.entries.get_mut(&hash) {
            entry.last_accessed = SystemTime::now();
            Self::update_lru(&mut metadata, &hash);
            drop(metadata); // Release lock before mmap

            let entry = self.metadata.lock().unwrap().entries.get(&hash).cloned().unwrap();
            return Ok(CachedAudio {
                mmap: self.mmap_cache_file(&entry.cache_file)?,
                sample_rate: entry.sample_rate,
                channels: entry.channels,
                duration_seconds: entry.duration_seconds,
            });
        }

        drop(metadata); // Release lock before processing

        // Process and cache
        let (samples, sample_rate, channels) = self.process_audio(path)?;
        let duration_seconds = samples.len() as f32 / (sample_rate as f32 * channels as f32);

        let cache_file = self.cache_dir.join(format!("{}.pcm", hash));
        self.write_cache_file(&cache_file, &samples)?;

        let size_bytes = samples.len() * std::mem::size_of::<f32>();
        let entry = CacheEntry {
            hash: hash.clone(),
            original_path: path.to_path_buf(),
            cache_file: cache_file.clone(),
            size_bytes,
            sample_rate,
            channels,
            duration_seconds,
            last_accessed: SystemTime::now(),
        };

        // Evict if needed
        let mut metadata = self.metadata.lock().unwrap();
        self.evict_if_needed(&mut metadata, entry.size_bytes)?;

        metadata.entries.insert(hash.clone(), entry);
        metadata.lru_order.push(hash);
        Self::save_metadata_locked(&self.cache_dir, &metadata)?;
        drop(metadata);

        Ok(CachedAudio {
            mmap: self.mmap_cache_file(&cache_file)?,
            sample_rate,
            channels,
            duration_seconds,
        })
    }

    fn process_audio(&self, path: &Path) -> Result<(Vec<f32>, u32, u32)> {
        // Decode audio using existing decode_file
        let decoded = crate::audio::decode_file(path)?;
        let mut samples = decoded.samples;

        // Normalize: peak normalization to -1dB to prevent clipping
        let peak = samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        if peak > 0.0 {
            let target = 0.891; // -1dB = 10^(-1/20) ≈ 0.891
            let gain = target / peak;
            for sample in &mut samples {
                *sample *= gain;
            }
        }

        Ok((samples, decoded.sample_rate, decoded.channels))
    }

    fn evict_if_needed(&self, metadata: &mut CacheMetadata, incoming_size: usize) -> Result<()> {
        let max_bytes = self.max_size_mb * 1024 * 1024;
        let mut total_size: usize = metadata.entries.values().map(|e| e.size_bytes).sum();

        // Evict LRU entries until we have space
        while total_size + incoming_size > max_bytes && !metadata.lru_order.is_empty() {
            let oldest_hash = metadata.lru_order.remove(0);
            if let Some(entry) = metadata.entries.remove(&oldest_hash) {
                let _ = std::fs::remove_file(&entry.cache_file);
                total_size -= entry.size_bytes;
            }
        }

        Ok(())
    }

    fn hash_path(&self, path: &Path) -> String {
        let mut hasher = Sha256::new();
        hasher.update(path.to_string_lossy().as_bytes());
        format!("{:x}", hasher.finalize())
    }

    fn mmap_cache_file(&self, path: &Path) -> Result<Mmap> {
        let file = std::fs::File::open(path)?;
        unsafe { Mmap::map(&file) }.context("Failed to mmap cache file")
    }

    fn write_cache_file(&self, path: &Path, samples: &[f32]) -> Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create(path)?;
        let bytes: &[u8] = unsafe {
            std::slice::from_raw_parts(
                samples.as_ptr() as *const u8,
                samples.len() * std::mem::size_of::<f32>(),
            )
        };
        file.write_all(bytes)?;
        Ok(())
    }

    fn load_metadata(cache_dir: &Path) -> Result<CacheMetadata> {
        let meta_path = cache_dir.join("metadata.json");
        if !meta_path.exists() {
            return Ok(CacheMetadata {
                entries: HashMap::new(),
                lru_order: Vec::new(),
            });
        }
        let data = std::fs::read_to_string(&meta_path)?;
        Ok(serde_json::from_str(&data)?)
    }

    fn save_metadata_locked(cache_dir: &Path, metadata: &CacheMetadata) -> Result<()> {
        let meta_path = cache_dir.join("metadata.json");
        let data = serde_json::to_string_pretty(metadata)?;
        std::fs::write(&meta_path, data)?;
        Ok(())
    }

    fn update_lru(metadata: &mut CacheMetadata, hash: &str) {
        metadata.lru_order.retain(|h| h != hash);
        metadata.lru_order.push(hash.to_string());
    }
}
