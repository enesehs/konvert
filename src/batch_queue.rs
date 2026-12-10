use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Returns the persistent cross-directory batch queue path (`~/.cache/konvert/batch_queue.json`).
pub fn queue_path() -> Result<PathBuf> {
    if let Some(proj) = directories::ProjectDirs::from("", "", "konvert") {
        return Ok(proj.cache_dir().join("batch_queue.json"));
    }
    if let Some(base) = directories::BaseDirs::new() {
        return Ok(base.home_dir().join(".cache/konvert/batch_queue.json"));
    }
    bail!("Could not resolve cache directory for batch queue")
}

fn with_queue_lock<F, R>(queue_file: &Path, exclusive: bool, f: F) -> Result<R>
where
    F: FnOnce() -> Result<R>,
{
    if let Some(parent) = queue_file.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create queue dir: {}", parent.display()))?;
    }

    #[cfg(unix)]
    let _lock_file = {
        use std::os::unix::io::AsRawFd;
        let lock_path = PathBuf::from(format!("{}.lock", queue_file.display()));
        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)
            .with_context(|| format!("Failed to open queue lock: {}", lock_path.display()))?;
        let op = if exclusive {
            libc::LOCK_EX
        } else {
            libc::LOCK_SH
        };
        // SAFETY: Valid file descriptor locked with POSIX flock; unlocked automatically on close.
        unsafe {
            libc::flock(file.as_raw_fd(), op);
        }
        file
    };

    #[cfg(not(unix))]
    let _ = exclusive;

    f()
}

fn normalize_queue_entry(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    }
}

fn read_queue_unlocked(queue_file: &Path) -> Result<Vec<PathBuf>> {
    if !queue_file.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(queue_file)
        .with_context(|| format!("Failed to read batch queue: {}", queue_file.display()))?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let entries: Vec<String> = serde_json::from_str(&raw)
        .with_context(|| format!("Failed to parse batch queue JSON: {}", queue_file.display()))?;
    Ok(entries.into_iter().map(PathBuf::from).collect())
}

fn write_queue_unlocked(queue_file: &Path, items: &[PathBuf]) -> Result<()> {
    if let Some(parent) = queue_file.parent() {
        fs::create_dir_all(parent)?;
    }
    let strings: Vec<String> = items
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let json = serde_json::to_string_pretty(&strings)?;
    let tmp_path = PathBuf::from(format!(
        "{}.{}.tmp",
        queue_file.display(),
        std::process::id()
    ));
    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, queue_file).with_context(|| {
        format!(
            "Failed to atomically commit batch queue: {}",
            queue_file.display()
        )
    })?;
    Ok(())
}

/// Adds files to the default persistent batch queue, returning how many new entries were added.
pub fn add_files(paths: &[PathBuf]) -> Result<usize> {
    let q = queue_path()?;
    add_files_at(&q, paths)
}

/// Adds files to the batch queue at `queue_file`, deduplicating entries while preserving order.
pub fn add_files_at(queue_file: &Path, paths: &[PathBuf]) -> Result<usize> {
    with_queue_lock(queue_file, true, || {
        let mut items = read_queue_unlocked(queue_file)?;
        let mut seen: HashSet<PathBuf> = items.iter().map(|p| normalize_queue_entry(p)).collect();
        let mut added = 0usize;
        for p in paths {
            let norm = normalize_queue_entry(p);
            if seen.insert(norm.clone()) {
                items.push(norm);
                added += 1;
            }
        }
        write_queue_unlocked(queue_file, &items)?;
        Ok(added)
    })
}

/// Lists all files currently in the default batch queue.
pub fn list_files() -> Result<Vec<PathBuf>> {
    let q = queue_path()?;
    list_files_at(&q)
}

/// Lists all files currently in the batch queue at `queue_file`.
pub fn list_files_at(queue_file: &Path) -> Result<Vec<PathBuf>> {
    with_queue_lock(queue_file, false, || read_queue_unlocked(queue_file))
}

/// Removes matching files from the default batch queue, returning the count removed.
pub fn remove_files(paths: &[PathBuf]) -> Result<usize> {
    let q = queue_path()?;
    remove_files_at(&q, paths)
}

/// Removes matching files from the batch queue at `queue_file`.
pub fn remove_files_at(queue_file: &Path, paths: &[PathBuf]) -> Result<usize> {
    with_queue_lock(queue_file, true, || {
        let items = read_queue_unlocked(queue_file)?;
        let remove_set: HashSet<PathBuf> = paths.iter().map(|p| normalize_queue_entry(p)).collect();
        let before = items.len();
        let retained: Vec<PathBuf> = items
            .into_iter()
            .filter(|p| !remove_set.contains(&normalize_queue_entry(p)) && !remove_set.contains(p))
            .collect();
        let removed = before.saturating_sub(retained.len());
        write_queue_unlocked(queue_file, &retained)?;
        Ok(removed)
    })
}

/// Clears all entries from the default batch queue.
pub fn clear() -> Result<()> {
    let q = queue_path()?;
    clear_at(&q)
}

/// Clears all entries from the batch queue at `queue_file`.
pub fn clear_at(queue_file: &Path) -> Result<()> {
    with_queue_lock(queue_file, true, || write_queue_unlocked(queue_file, &[]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_queue_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "konvert_bq_test_{}_{}_{}",
            tag,
            std::process::id(),
            CNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_batch_queue_add_list_remove_clear_dedup() {
        let dir = unique_queue_dir("crud");
        let q = dir.join("batch_queue.json");
        let f1 = dir.join("a.png");
        let f2 = dir.join("b.mp4");
        let f3 = dir.join("c.pdf");
        fs::write(&f1, b"1").unwrap();
        fs::write(&f2, b"2").unwrap();
        fs::write(&f3, b"3").unwrap();

        assert!(list_files_at(&q).unwrap().is_empty());

        let added1 = add_files_at(&q, &[f1.clone(), f2.clone()]).unwrap();
        assert_eq!(added1, 2);

        // Re-adding f1 must deduplicate; f3 is added
        let added2 = add_files_at(&q, &[f1.clone(), f3.clone()]).unwrap();
        assert_eq!(added2, 1);

        let listed = list_files_at(&q).unwrap();
        assert_eq!(listed.len(), 3);

        let removed = remove_files_at(&q, &[f2]).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(list_files_at(&q).unwrap().len(), 2);

        clear_at(&q).unwrap();
        assert!(list_files_at(&q).unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_batch_queue_concurrent_flock_safety() {
        let dir = unique_queue_dir("concurrent");
        let q = dir.join("batch_queue.json");
        let files: Vec<PathBuf> = (0..12)
            .map(|i| {
                let p = dir.join(format!("item_{}.png", i));
                fs::write(&p, b"x").unwrap();
                p
            })
            .collect();

        std::thread::scope(|s| {
            for chunk in files.chunks(3) {
                let q_ref = &q;
                s.spawn(move || {
                    add_files_at(q_ref, chunk).unwrap();
                });
            }
        });

        let listed = list_files_at(&q).unwrap();
        assert_eq!(listed.len(), 12);

        let _ = fs::remove_dir_all(&dir);
    }
}
