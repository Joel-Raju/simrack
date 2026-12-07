//! Cached, non-blocking disk usage for device data directories.
//!
//! Walks run on the blocking pool, follow no symlinks and are cached by the
//! directory/file mtime. `measure_all` bounds concurrent walks to four.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

const MAX_CONCURRENCY: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CacheEntry {
    modified: SystemTime,
    bytes: u64,
}

/// Measures device directories without blocking the UI or repeating walks.
#[derive(Clone)]
pub struct DiskUsage {
    cache: Arc<Mutex<HashMap<PathBuf, CacheEntry>>>,
    #[cfg(test)]
    walks: Arc<AtomicUsize>,
}

impl Default for DiskUsage {
    fn default() -> Self {
        Self::new()
    }
}

impl DiskUsage {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(Mutex::new(HashMap::new())),
            #[cfg(test)]
            walks: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Total size of a file or directory tree. Symlinks are ignored (the walk
    /// never follows them), and `0` is returned when the path is unavailable.
    pub async fn measure(&self, path: impl AsRef<Path>) -> u64 {
        let path = path.as_ref();
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(_) => return 0,
        };
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            return 0;
        }

        let modified = metadata.modified().ok();
        if let Some(modified) = modified {
            if let Some(bytes) = self.cached(path, modified) {
                return bytes;
            }
        }

        let bytes = if file_type.is_file() {
            metadata.len()
        } else if file_type.is_dir() {
            self.note_walk();
            let root = path.to_path_buf();
            tokio::task::spawn_blocking(move || walk(&root))
                .await
                .unwrap_or(0)
        } else {
            0
        };

        if let Some(modified) = modified {
            self.remember(path, modified, bytes);
        }
        bytes
    }

    /// Measure many paths with at most four walks in flight. Results keep the
    /// input order.
    pub async fn measure_all(&self, paths: &[PathBuf]) -> Vec<u64> {
        let permits = Arc::new(Semaphore::new(MAX_CONCURRENCY));
        let mut tasks = JoinSet::new();

        for (index, path) in paths.iter().enumerate() {
            let Ok(permit) = permits.clone().acquire_owned().await else {
                continue;
            };
            let usage = self.clone();
            let path = path.clone();
            tasks.spawn(async move {
                let _permit = permit;
                (index, usage.measure(path).await)
            });
        }

        let mut sizes = vec![0; paths.len()];
        while let Some(result) = tasks.join_next().await {
            if let Ok((index, bytes)) = result {
                sizes[index] = bytes;
            }
        }
        sizes
    }

    fn cached(&self, path: &Path, modified: SystemTime) -> Option<u64> {
        let cache = self.cache.lock().ok()?;
        cache
            .get(path)
            .filter(|entry| entry.modified == modified)
            .map(|entry| entry.bytes)
    }

    fn remember(&self, path: &Path, modified: SystemTime, bytes: u64) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(path.to_path_buf(), CacheEntry { modified, bytes });
        }
    }

    #[cfg(test)]
    fn note_walk(&self) {
        self.walks.fetch_add(1, Ordering::SeqCst);
    }

    #[cfg(not(test))]
    fn note_walk(&self) {}
}

fn walk(root: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![root.to_path_buf()];

    while let Some(directory) = stack.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };

        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            let file_type = metadata.file_type();

            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file() {
                total += metadata.len();
            }
        }
    }

    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use tempfile::TempDir;

    fn write_file(path: impl AsRef<Path>, size: usize) {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, vec![0_u8; size]).unwrap();
    }

    #[tokio::test]
    async fn disk_measure_sums_a_directory_tree() {
        let temp = TempDir::new().unwrap();
        write_file(temp.path().join("root.bin"), 100);
        write_file(temp.path().join("sub/nested.bin"), 200);
        fs::create_dir(temp.path().join("empty")).unwrap();

        let usage = DiskUsage::new();
        assert_eq!(usage.measure(temp.path()).await, 300);
    }

    #[tokio::test]
    async fn disk_measure_counts_a_single_file() {
        let temp = TempDir::new().unwrap();
        let file = temp.path().join("file.bin");
        write_file(&file, 42);

        let usage = DiskUsage::new();
        assert_eq!(usage.measure(&file).await, 42);
    }

    #[tokio::test]
    async fn disk_measure_missing_path_is_zero() {
        let temp = TempDir::new().unwrap();
        let usage = DiskUsage::new();
        assert_eq!(usage.measure(temp.path().join("missing")).await, 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn disk_skips_symlinks_and_loops() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new().unwrap();
        write_file(temp.path().join("real/file.bin"), 10);
        symlink(temp.path(), temp.path().join("real/loop")).unwrap();
        symlink(temp.path().join("real/file.bin"), temp.path().join("link")).unwrap();

        let usage = DiskUsage::new();
        assert_eq!(usage.measure(temp.path()).await, 10);
    }

    #[tokio::test]
    async fn disk_cache_hit_avoids_a_second_walk() {
        let temp = TempDir::new().unwrap();
        write_file(temp.path().join("a.bin"), 100);

        let usage = DiskUsage::new();
        assert_eq!(usage.measure(temp.path()).await, 100);
        assert_eq!(usage.measure(temp.path()).await, 100);
        assert_eq!(
            usage.walks.load(Ordering::SeqCst),
            1,
            "the second measurement must come from the cache"
        );

        std::thread::sleep(Duration::from_millis(20));
        write_file(temp.path().join("b.bin"), 50);
        assert_eq!(usage.measure(temp.path()).await, 150);
        assert_eq!(usage.walks.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn disk_measure_all_keeps_input_order() {
        let temp = TempDir::new().unwrap();
        let mut paths = Vec::new();
        for index in 0..6 {
            let path = temp.path().join(format!("device-{index}"));
            write_file(path.join("data.bin"), index * 10);
            paths.push(path);
        }

        let usage = DiskUsage::new();
        let sizes = usage.measure_all(&paths).await;
        assert_eq!(sizes, vec![0, 10, 20, 30, 40, 50]);
    }

    #[tokio::test]
    async fn disk_measure_all_handles_empty_and_missing_paths() {
        let temp = TempDir::new().unwrap();
        let usage = DiskUsage::new();

        assert!(usage.measure_all(&[]).await.is_empty());
        assert_eq!(
            usage
                .measure_all(&[temp.path().join("missing"), temp.path().to_path_buf()])
                .await,
            vec![0, 0]
        );
    }
}
