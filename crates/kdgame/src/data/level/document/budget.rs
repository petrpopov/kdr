//! Бюджет разбора документа: ограничения на число записей, имён и путей.

use super::*;

#[derive(Clone, Copy)]
pub(super) enum MeshTarget {
    Shared { index: usize },
    StaticFloorBasis,
}

#[derive(Default)]
pub(super) struct DocumentBudget {
    pub(super) entries: usize,
    pub(super) total_path_bytes: usize,
}

impl DocumentBudget {
    pub(super) fn reserve_entry(
        &mut self,
        section: &str,
        offset: usize,
        level: &str,
        path_bytes: usize,
        child_count: u32,
    ) -> Result<(), LevelError> {
        let child_count = child_count as usize;
        let entries = self
            .entries
            .checked_add(1)
            .and_then(|value| value.checked_add(child_count))
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            })?;
        if entries > MAX_ENTRIES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            });
        }
        let total = self
            .total_path_bytes
            .checked_add(path_bytes)
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "total display path bytes",
                    limit: MAX_TOTAL_PATH_BYTES,
                },
            })?;
        if total > MAX_TOTAL_PATH_BYTES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "total display path bytes",
                    limit: MAX_TOTAL_PATH_BYTES,
                },
            });
        }
        self.entries += 1;
        self.total_path_bytes = total;
        Ok(())
    }
    pub(super) fn reserve_children(
        &self,
        section: &str,
        offset: usize,
        level: &str,
        child_count: u32,
    ) -> Result<(), LevelError> {
        let projected = self
            .entries
            .checked_add(child_count as usize)
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            })?;
        if projected > MAX_ENTRIES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            });
        }
        Ok(())
    }
}
