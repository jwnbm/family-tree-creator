//! Test-only v1 project creation; production retains only read-only v1 conversion.

pub fn create_empty(path: &std::path::Path) -> rusqlite::Result<()> {
    rusqlite::Connection::open(path)?
        .execute_batch(include_str!("../fixtures/legacy_v1_schema.sql"))
}
