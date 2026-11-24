use slint::{Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tracing_subscriber::{Layer, layer::Context};

/// Only finite codes and counts cross the visible UI boundary. Technical strings never do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum NoticeCode {
    Saved = 1,
    Opened,
    Created,
    OpenFailed,
    SaveFailed,
    DialogFailed,
    ResolveEditors,
    Converted,
    Diagnostic,
    Edited,
    SettingsFailed,
    SaveConflict,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeSeverity {
    Info,
    Warning,
    Error,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserNotice {
    pub severity: NoticeSeverity,
    pub code: NoticeCode,
    pub warnings: usize,
}
impl UserNotice {
    pub fn new(code: NoticeCode) -> Self {
        Self {
            severity: match code {
                NoticeCode::OpenFailed
                | NoticeCode::SaveFailed
                | NoticeCode::SaveConflict
                | NoticeCode::DialogFailed
                | NoticeCode::SettingsFailed => NoticeSeverity::Error,
                NoticeCode::ResolveEditors | NoticeCode::Converted => NoticeSeverity::Warning,
                _ => NoticeSeverity::Info,
            },
            code,
            warnings: 0,
        }
    }
    pub fn conversion(report: &crate::infrastructure::sqlite_v2::ConversionReport) -> Self {
        Self {
            warnings: report.warnings.len(),
            ..Self::new(NoticeCode::Converted)
        }
    }
}
/// Oldest first, capped at exactly 500; VecModel emits individual remove/insert notifications.
#[derive(Clone, Default)]
pub struct OperationLog {
    rows: Rc<VecModel<super::LogRow>>,
    sequences: Rc<RefCell<VecDeque<u64>>>,
}
// One ordering clock for both ingress paths. No user data is encoded in the sequence.
static NEXT_SEQUENCE: AtomicU64 = AtomicU64::new(0);
struct LogEntry {
    sequence: u64,
    notice: UserNotice,
    timestamp: String,
}
impl LogEntry {
    fn new(notice: UserNotice) -> Self {
        Self {
            sequence: NEXT_SEQUENCE.fetch_add(1, Ordering::Relaxed),
            notice,
            timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
        }
    }
}
impl OperationLog {
    pub fn model(&self) -> ModelRc<super::LogRow> {
        self.rows.clone().into()
    }
    pub fn push(&self, notice: UserNotice) {
        self.merge(LogEntry::new(notice));
    }
    fn merge(&self, entry: LogEntry) {
        // A delayed trace must never evict a newer direct operation. Merge before notifying.
        if self.rows.row_count() == 500
            && self
                .sequences
                .borrow()
                .front()
                .is_some_and(|oldest| entry.sequence < *oldest)
        {
            return;
        }
        if self.rows.row_count() == 500 {
            self.sequences.borrow_mut().pop_front();
            self.rows.remove(0);
        }
        let index = self
            .sequences
            .borrow()
            .partition_point(|sequence| *sequence < entry.sequence);
        self.sequences.borrow_mut().insert(index, entry.sequence);
        let notice = entry.notice;
        self.rows.insert(
            index,
            super::LogRow {
                timestamp: entry.timestamp.into(),
                level: match notice.severity {
                    NoticeSeverity::Info => 0,
                    NoticeSeverity::Warning => 1,
                    NoticeSeverity::Error => 2,
                },
                code: notice.code as i32,
                warnings: notice.warnings.try_into().unwrap_or(i32::MAX),
            },
        );
    }
    pub fn drain(&self, layer: &SafeLogLayer) {
        let entries =
            { std::mem::take(&mut *layer.entries.lock().unwrap_or_else(|e| e.into_inner())) };
        for entry in entries {
            self.merge(entry);
        }
    }
}
/// Thread-safe bounded diagnostic bridge. Never formats event fields, and never emits tracing
/// events itself. App file notices are inserted directly and excluded to avoid duplicates.
#[derive(Clone, Default)]
pub struct SafeLogLayer {
    entries: Arc<Mutex<VecDeque<LogEntry>>>,
}
impl<S: tracing::Subscriber> Layer<S> for SafeLogLayer {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        if event.metadata().target() == "file_actions" {
            return;
        }
        let level = *event.metadata().level();
        let mut notice = UserNotice::new(if event.metadata().target() == "document_session" {
            NoticeCode::Edited
        } else {
            NoticeCode::Diagnostic
        });
        notice.severity = if level == tracing::Level::ERROR {
            NoticeSeverity::Error
        } else if level == tracing::Level::WARN {
            NoticeSeverity::Warning
        } else {
            NoticeSeverity::Info
        };
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() == 500 {
            entries.pop_front();
        }
        entries.push_back(LogEntry::new(notice));
    }
}
