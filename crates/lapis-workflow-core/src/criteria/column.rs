use super::{CriteriaError, error};

/// A resolved `column` of a filter row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Column {
    /// A column of the `notes` view, aliased `n`.
    File(&'static str),
    /// The tags of the note (`file.tags`).
    Tags,
    /// The links of the note (`file.links`).
    Links,
    /// A frontmatter property by lower-case name.
    Property(String),
}

impl Column {
    /// Columns holding times, which accept ISO dates.
    pub(super) fn is_time(&self) -> bool {
        matches!(self, Self::File("ctime" | "mtime"))
    }

    pub(super) fn is_number(&self) -> bool {
        matches!(self, Self::File("size" | "ctime" | "mtime"))
    }
}

pub(super) fn resolve(column: &str) -> Result<Column, CriteriaError> {
    let column = column.trim();
    if column.is_empty() {
        return error("a filter row needs a `column`");
    }
    if let Some(name) = column.strip_prefix("file.") {
        return match name {
            "name" => Ok(Column::File("name")),
            "path" => Ok(Column::File("path")),
            "folder" => Ok(Column::File("folder")),
            "ext" | "extension" => Ok(Column::File("extension")),
            "size" => Ok(Column::File("size")),
            "ctime" => Ok(Column::File("ctime")),
            "mtime" => Ok(Column::File("mtime")),
            "tags" => Ok(Column::Tags),
            "links" => Ok(Column::Links),
            other => error(format!("unknown file column `file.{other}`")),
        };
    }
    if column.starts_with("formula.") {
        return error(format!(
            "`{column}` is a formula, which workflows do not evaluate"
        ));
    }
    let name = column
        .strip_prefix("note.")
        .or_else(|| column.strip_prefix("property."))
        .unwrap_or(column);
    if name.is_empty() {
        return error("a property column needs a name");
    }
    Ok(Column::Property(name.to_lowercase()))
}
