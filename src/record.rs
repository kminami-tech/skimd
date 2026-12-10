//! バックグラウンドで動くサーバーの記録(ADR 0013)。
//!
//! サーバーごとに、記録のディレクトリへ `<ID>`(PID、ポート、ルートを 1 行ずつ書いたもの)と、
//! `<ID>.log`(サーバーの標準出力とエラー出力)を置く。

use std::{
    fs,
    hash::{BuildHasher, RandomState},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// バックグラウンドで動くサーバー 1 つの記録。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub pid: u32,
    pub port: u16,
    /// ルートを canonicalize したもの。
    pub root: PathBuf,
}

/// 記録を置くディレクトリ。`$XDG_RUNTIME_DIR/skimd`、なければ `~/.cache/skimd`。
#[must_use]
pub fn dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("skimd")
}

/// サーバーの標準出力とエラー出力を書くファイル。
#[must_use]
pub fn log_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.log"))
}

impl Record {
    /// 記録を書く。読む側が書きかけを読まないように、別の名前で書いてから名前を変える。
    ///
    /// # Errors
    ///
    /// ファイルを書けないときにエラーを返す。
    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut content = format!("{}\n{}\n", self.pid, self.port).into_bytes();
        content.extend_from_slice(self.root.as_os_str().as_bytes());
        let tmp = dir.join(format!("{}.tmp", self.id));
        fs::write(&tmp, content)?;
        fs::rename(tmp, dir.join(&self.id))
    }

    /// ID の記録を読む。ないときや、読めないときは `None`。
    #[must_use]
    pub fn read(dir: &Path, id: &str) -> Option<Self> {
        let content = fs::read(dir.join(id)).ok()?;
        let mut lines = content.splitn(3, |&b| b == b'\n');
        let pid = std::str::from_utf8(lines.next()?).ok()?.parse().ok()?;
        let port = std::str::from_utf8(lines.next()?).ok()?.parse().ok()?;
        let root = PathBuf::from(std::ffi::OsStr::from_bytes(lines.next()?));
        Some(Self {
            id: id.to_string(),
            pid,
            port,
            root,
        })
    }

    /// このサーバーがまだ動いているか。PID が別のプロセスに使い回されていても間違えないように、
    /// そのプロセスの引数に ID があるかで確かめる(サーバーは `--server-id <ID>` 付きで動く)。
    #[must_use]
    pub fn is_alive(&self) -> bool {
        fs::read(format!("/proc/{}/cmdline", self.pid)).is_ok_and(|cmdline| {
            cmdline
                .split(|&b| b == 0)
                .any(|arg| arg == self.id.as_bytes())
        })
    }

    /// サーバーに SIGTERM を送って止め、記録を消す。
    ///
    /// # Errors
    ///
    /// `kill` コマンドを実行できないとき、`kill` が失敗したときにエラーを返す。
    pub fn stop(&self, dir: &Path) -> anyhow::Result<()> {
        let status = std::process::Command::new("kill")
            .arg(self.pid.to_string())
            .status()?;
        anyhow::ensure!(status.success(), "failed to stop server {}", self.id);
        remove(dir, &self.id);
        Ok(())
    }
}

/// ID の記録とログを消す。
pub fn remove(dir: &Path, id: &str) {
    let _ = fs::remove_file(dir.join(id));
    let _ = fs::remove_file(log_path(dir, id));
}

/// 動いているサーバーの記録を返す。死んでいるサーバーの記録は消す。
#[must_use]
pub fn list(dir: &Path) -> Vec<Record> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut records: Vec<Record> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            // ログ(`.log`)と書きかけ(`.tmp`)は飛ばす
            if name.contains('.') {
                return None;
            }
            let record = Record::read(dir, &name)?;
            if record.is_alive() {
                Some(record)
            } else {
                remove(dir, &record.id);
                None
            }
        })
        .collect();
    records.sort_by(|a, b| a.id.cmp(&b.id));
    records
}

/// 新しい ID。16 進数 4 文字で、記録のディレクトリにある ID とはぶつからない。
#[must_use]
pub fn new_id(dir: &Path) -> String {
    loop {
        let id = format!("{:04x}", RandomState::new().hash_one(()) & 0xffff);
        if !dir.join(&id).exists() && !log_path(dir, &id).exists() {
            return id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    fn empty_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 引数に `id` を含む、動き続けるプロセス。サーバーの代わりに使う。
    fn alive_process(id: &str) -> Child {
        Command::new("sh")
            .args(["-c", "sleep 30", id])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap()
    }

    fn record(id: &str, pid: u32) -> Record {
        Record {
            id: id.to_string(),
            pid,
            port: 41235,
            root: PathBuf::from("/home/me/docs"),
        }
    }

    #[test]
    fn written_record_can_be_read_back() {
        let dir = empty_dir("skimd-record-read");
        let record = record("a3f9", 1234);
        record.write(&dir).unwrap();
        assert_eq!(Record::read(&dir, "a3f9"), Some(record));
    }

    #[test]
    fn root_with_newline_can_be_read_back() {
        let dir = empty_dir("skimd-record-newline");
        let record = Record {
            root: PathBuf::from("/home/me/a\nb"),
            ..record("a3f9", 1234)
        };
        record.write(&dir).unwrap();
        assert_eq!(Record::read(&dir, "a3f9"), Some(record));
    }

    #[test]
    fn remove_deletes_record_and_log() {
        let dir = empty_dir("skimd-record-remove");
        record("a3f9", 1234).write(&dir).unwrap();
        fs::write(log_path(&dir, "a3f9"), "log").unwrap();
        remove(&dir, "a3f9");
        assert_eq!(Record::read(&dir, "a3f9"), None);
        assert!(!log_path(&dir, "a3f9").exists());
    }

    #[test]
    fn list_returns_only_alive_servers_and_removes_dead_records() {
        let dir = empty_dir("skimd-record-list");
        let mut alive = alive_process("aaaa");
        let mut dead = Command::new("true").spawn().unwrap();
        dead.wait().unwrap();
        record("aaaa", alive.id()).write(&dir).unwrap();
        record("dddd", dead.id()).write(&dir).unwrap();

        let ids: Vec<_> = list(&dir).into_iter().map(|r| r.id).collect();
        alive.kill().unwrap();
        alive.wait().unwrap();

        assert_eq!(ids, ["aaaa"]);
        assert_eq!(Record::read(&dir, "dddd"), None);
    }

    #[test]
    fn process_without_id_in_arguments_is_not_alive() {
        // PID が別のプロセスに使い回されたときに、生きているサーバーと見なさない
        let mut other = alive_process("bbbb");
        let alive = record("aaaa", other.id()).is_alive();
        other.kill().unwrap();
        other.wait().unwrap();
        assert!(!alive);
    }

    #[test]
    fn list_of_missing_dir_is_empty() {
        assert_eq!(list(Path::new("/no/such/dir")), []);
    }

    #[test]
    fn stop_terminates_server_and_removes_record() {
        let dir = empty_dir("skimd-record-stop");
        let mut server = alive_process("aaaa");
        let record = record("aaaa", server.id());
        record.write(&dir).unwrap();

        record.stop(&dir).unwrap();

        assert!(server.wait().is_ok_and(|status| !status.success()));
        assert_eq!(list(&dir), []);
    }

    #[test]
    fn new_id_differs_from_existing_ids() {
        let dir = empty_dir("skimd-record-id");
        let ids: Vec<_> = (0..100)
            .map(|_| {
                let id = new_id(&dir);
                fs::write(log_path(&dir, &id), "").unwrap();
                id
            })
            .collect();
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        assert!(ids.iter().all(|id| id.len() == 4));
    }
}
