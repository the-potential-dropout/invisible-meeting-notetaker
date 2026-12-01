//! Local SQLite vault with FTS5 full-text search across titles, notes, summaries and transcripts.

use anyhow::Result;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub struct Db {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub duration_ms: i64,
    pub notes: String,
    pub summary: String,
    pub summary_source: String,
    pub status: String,
    pub has_audio: bool,
    /// Exported recording file(s), newline-separated.
    pub recording_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Segment {
    pub id: i64,
    pub meeting_id: String,
    pub channel: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub pass: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub meeting: Meeting,
    /// Snippet with \u{1}…\u{2} around matches.
    pub snippet: String,
}

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS meetings (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    ended_at INTEGER,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    notes TEXT NOT NULL DEFAULT '',
    summary TEXT NOT NULL DEFAULT '',
    summary_source TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'idle',
    has_audio INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS segments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    channel TEXT NOT NULL,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    text TEXT NOT NULL,
    pass TEXT NOT NULL DEFAULT 'live'
);
CREATE INDEX IF NOT EXISTS idx_segments_meeting ON segments(meeting_id, start_ms);
CREATE TABLE IF NOT EXISTS chat_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    meeting_id TEXT NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE VIRTUAL TABLE IF NOT EXISTS meetings_fts USING fts5(
    meeting_id UNINDEXED, title, notes, summary, transcript,
    tokenize = 'porter unicode61'
);
"#;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn row_to_meeting(r: &rusqlite::Row) -> rusqlite::Result<Meeting> {
    Ok(Meeting {
        id: r.get(0)?,
        title: r.get(1)?,
        created_at: r.get(2)?,
        started_at: r.get(3)?,
        ended_at: r.get(4)?,
        duration_ms: r.get(5)?,
        notes: r.get(6)?,
        summary: r.get(7)?,
        summary_source: r.get(8)?,
        status: r.get(9)?,
        has_audio: r.get::<_, i64>(10)? != 0,
        recording_path: r.get(11)?,
    })
}

const MEETING_COLS: &str = "id, title, created_at, started_at, ended_at, duration_ms, notes, summary, summary_source, status, has_audio, recording_path";

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        // v0.3: exported recording paths.
        let has_col: bool = conn
            .prepare("SELECT 1 FROM pragma_table_info('meetings') WHERE name = 'recording_path'")?
            .exists([])?;
        if !has_col {
            conn.execute("ALTER TABLE meetings ADD COLUMN recording_path TEXT NOT NULL DEFAULT ''", [])?;
        }
        // Anything left "recording"/"processing" after a crash is finished as-is.
        conn.execute(
            "UPDATE meetings SET status = 'done' WHERE status IN ('recording', 'processing', 'paused')",
            [],
        )?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn create_meeting(&self, title: &str) -> Result<Meeting> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        self.conn.lock().execute(
            "INSERT INTO meetings (id, title, created_at) VALUES (?1, ?2, ?3)",
            params![id, title, now],
        )?;
        self.reindex(&id)?;
        self.get_meeting(&id)?.ok_or_else(|| anyhow::anyhow!("meeting vanished"))
    }

    pub fn get_meeting(&self, id: &str) -> Result<Option<Meeting>> {
        let c = self.conn.lock();
        Ok(c.query_row(
            &format!("SELECT {MEETING_COLS} FROM meetings WHERE id = ?1"),
            [id],
            row_to_meeting,
        )
        .optional()?)
    }

    pub fn list_meetings(&self) -> Result<Vec<Meeting>> {
        let c = self.conn.lock();
        let mut st = c.prepare(&format!(
            "SELECT {MEETING_COLS} FROM meetings ORDER BY COALESCE(started_at, created_at) DESC"
        ))?;
        let rows = st.query_map([], row_to_meeting)?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn update_title_notes(&self, id: &str, title: Option<&str>, notes: Option<&str>) -> Result<()> {
        {
            let c = self.conn.lock();
            if let Some(t) = title {
                c.execute("UPDATE meetings SET title = ?2 WHERE id = ?1", params![id, t])?;
            }
            if let Some(n) = notes {
                c.execute("UPDATE meetings SET notes = ?2 WHERE id = ?1", params![id, n])?;
            }
        }
        self.reindex(id)
    }

    pub fn set_summary(&self, id: &str, summary: &str, source: &str) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE meetings SET summary = ?2, summary_source = ?3 WHERE id = ?1",
            params![id, summary, source],
        )?;
        self.reindex(id)
    }

    pub fn set_status(&self, id: &str, status: &str) -> Result<()> {
        self.conn
            .lock()
            .execute("UPDATE meetings SET status = ?2 WHERE id = ?1", params![id, status])?;
        Ok(())
    }

    pub fn mark_started(&self, id: &str) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE meetings SET started_at = COALESCE(started_at, ?2), status = 'recording' WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }

    pub fn mark_stopped(&self, id: &str, duration_ms: i64, has_audio: bool) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE meetings SET ended_at = ?2, duration_ms = duration_ms + ?3, status = 'processing', has_audio = ?4 WHERE id = ?1",
            params![id, now_ms(), duration_ms, has_audio as i64],
        )?;
        Ok(())
    }

    pub fn set_has_audio(&self, id: &str, has_audio: bool) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE meetings SET has_audio = ?2 WHERE id = ?1",
            params![id, has_audio as i64],
        )?;
        Ok(())
    }

    pub fn set_recording_path(&self, id: &str, paths: &str) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE meetings SET recording_path = ?2 WHERE id = ?1",
            params![id, paths],
        )?;
        Ok(())
    }

    pub fn delete_meeting(&self, id: &str) -> Result<()> {
        let c = self.conn.lock();
        c.execute("DELETE FROM meetings_fts WHERE meeting_id = ?1", [id])?;
        c.execute("DELETE FROM meetings WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn insert_segment(&self, meeting_id: &str, channel: &str, start_ms: i64, end_ms: i64, text: &str, pass: &str) -> Result<Segment> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO segments (meeting_id, channel, start_ms, end_ms, text, pass) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![meeting_id, channel, start_ms, end_ms, text, pass],
        )?;
        Ok(Segment {
            id: c.last_insert_rowid(),
            meeting_id: meeting_id.into(),
            channel: channel.into(),
            start_ms,
            end_ms,
            text: text.into(),
            pass: pass.into(),
        })
    }

    pub fn delete_segment(&self, id: i64) -> Result<()> {
        self.conn.lock().execute("DELETE FROM segments WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn update_segment_text(&self, id: i64, text: &str) -> Result<()> {
        self.conn
            .lock()
            .execute("UPDATE segments SET text = ?2 WHERE id = ?1", params![id, text])?;
        Ok(())
    }

    /// Atomically replace the segments of a meeting whose start lies in `[from_ms, to_ms)`
    /// (used by the high-accuracy final pass, one recording take at a time).
    pub fn replace_segments(&self, meeting_id: &str, from_ms: i64, to_ms: Option<i64>, segs: &[(String, i64, i64, String)]) -> Result<()> {
        {
            let mut c = self.conn.lock();
            let tx = c.transaction()?;
            tx.execute(
                "DELETE FROM segments WHERE meeting_id = ?1 AND start_ms >= ?2 AND start_ms < ?3",
                params![meeting_id, from_ms, to_ms.unwrap_or(i64::MAX)],
            )?;
            {
                let mut st = tx.prepare(
                    "INSERT INTO segments (meeting_id, channel, start_ms, end_ms, text, pass) VALUES (?1, ?2, ?3, ?4, ?5, 'final')",
                )?;
                for (ch, s, e, t) in segs {
                    st.execute(params![meeting_id, ch, s, e, t])?;
                }
            }
            tx.commit()?;
        }
        self.reindex(meeting_id)
    }

    pub fn last_end_ms(&self, meeting_id: &str) -> Result<i64> {
        Ok(self.conn.lock().query_row(
            "SELECT COALESCE(MAX(end_ms), 0) FROM segments WHERE meeting_id = ?1",
            [meeting_id],
            |r| r.get(0),
        )?)
    }

    pub fn segments(&self, meeting_id: &str) -> Result<Vec<Segment>> {
        let c = self.conn.lock();
        let mut st = c.prepare(
            "SELECT id, meeting_id, channel, start_ms, end_ms, text, pass FROM segments WHERE meeting_id = ?1 ORDER BY start_ms, id",
        )?;
        let rows = st.query_map([meeting_id], |r| {
            Ok(Segment {
                id: r.get(0)?,
                meeting_id: r.get(1)?,
                channel: r.get(2)?,
                start_ms: r.get(3)?,
                end_ms: r.get(4)?,
                text: r.get(5)?,
                pass: r.get(6)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn add_chat(&self, meeting_id: &str, role: &str, content: &str) -> Result<ChatMessage> {
        let c = self.conn.lock();
        let now = now_ms();
        c.execute(
            "INSERT INTO chat_messages (meeting_id, role, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![meeting_id, role, content, now],
        )?;
        Ok(ChatMessage {
            id: c.last_insert_rowid(),
            role: role.into(),
            content: content.into(),
            created_at: now,
        })
    }

    pub fn chat(&self, meeting_id: &str) -> Result<Vec<ChatMessage>> {
        let c = self.conn.lock();
        let mut st = c.prepare(
            "SELECT id, role, content, created_at FROM chat_messages WHERE meeting_id = ?1 ORDER BY id",
        )?;
        let rows = st.query_map([meeting_id], |r| {
            Ok(ChatMessage {
                id: r.get(0)?,
                role: r.get(1)?,
                content: r.get(2)?,
                created_at: r.get(3)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Rebuild the FTS row for one meeting.
    pub fn reindex(&self, meeting_id: &str) -> Result<()> {
        let Some(m) = self.get_meeting(meeting_id)? else { return Ok(()) };
        let transcript = self
            .segments(meeting_id)?
            .into_iter()
            .map(|s| s.text)
            .collect::<Vec<_>>()
            .join("\n");
        let c = self.conn.lock();
        c.execute("DELETE FROM meetings_fts WHERE meeting_id = ?1", [meeting_id])?;
        c.execute(
            "INSERT INTO meetings_fts (meeting_id, title, notes, summary, transcript) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![meeting_id, m.title, m.notes, m.summary, transcript],
        )?;
        Ok(())
    }

    pub fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let fts = to_fts_query(query);
        if fts.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<(String, String)> = {
            let c = self.conn.lock();
            let mut st = c.prepare(
                "SELECT meeting_id, snippet(meetings_fts, -1, char(1), char(2), '…', 14)
                 FROM meetings_fts WHERE meetings_fts MATCH ?1 ORDER BY rank LIMIT 100",
            )?;
            let rows = st.query_map([fts], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.filter_map(|r| r.ok()).collect()
        };
        let mut hits = Vec::new();
        for (id, snippet) in ids {
            if let Some(meeting) = self.get_meeting(&id)? {
                hits.push(SearchHit { meeting, snippet });
            }
        }
        Ok(hits)
    }
}

/// Turn free text into a safe FTS5 query: every word becomes a quoted prefix term.
fn to_fts_query(q: &str) -> String {
    q.split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric() || *c == '\'' || *c == '-').collect::<String>())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_transcript_text() {
        let dir = std::env::temp_dir().join(format!("imn-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("t.db")).unwrap();
        let m = db.create_meeting("Weekly sync").unwrap();
        db.insert_segment(&m.id, "others", 0, 1000, "We should ship the onboarding redesign on Friday", "live").unwrap();
        db.reindex(&m.id).unwrap();
        let hits = db.search("onboard fri").unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.contains('\u{1}'));
        assert!(db.search("\"); DROP TABLE meetings; --").unwrap().is_empty());
    }
}
