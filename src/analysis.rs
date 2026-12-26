//! Disk-backed comparison results. Only a page of matching rows enters the UI.
use crate::{
    alignment::{has_content, merge_by, visit_cells, KeyedRow, RowKey, RowSummary},
    compare::{display, CellAlignment, Difference, Kind},
    result_store::{ResultStore, ResultWriter, StoredDifference},
    workbook::{SheetPair, Workbook},
};
use anyhow::{bail, Context, Result};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use umya_spreadsheet::{helper::coordinate::coordinate_from_index, Cell, CellRawValue};

#[derive(Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);
impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            bail!("操作已取消")
        }
        Ok(())
    }
}
#[derive(Debug, Default, Clone)]
pub struct Summary {
    pub total: usize,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
}
impl Summary {
    pub fn add(&mut self, kind: &Kind) {
        self.total += 1;
        match kind {
            Kind::Added | Kind::SheetAdded => self.added += 1,
            Kind::Removed | Kind::SheetRemoved => self.removed += 1,
            Kind::Modified => self.modified += 1,
        }
    }
}
#[derive(Debug)]
pub struct Analysis {
    store: ResultStore,
    pub pairs: Vec<SheetPair>,
    pub summary: Summary,
    pub sheets: Vec<SheetSummary>,
    pub key: Option<RowKey>,
    pub elapsed: Duration,
}
#[derive(Debug, Default)]
pub struct SheetSummary {
    pub changes: Summary,
    pub rows: Option<RowSummary>,
    /// Header of a single-column key, when the sheet supplies one.
    pub key_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub kind: usize,
    pub sheet: Option<String>,
    pub text: String,
    pub offset: usize,
    pub limit: usize,
}
impl Default for Query {
    fn default() -> Self {
        Self {
            kind: 0,
            sheet: None,
            text: String::new(),
            offset: 0,
            limit: 200,
        }
    }
}
#[derive(Debug, Default)]
pub struct Page {
    pub rows: Vec<Difference>,
    pub total: usize,
    /// Counts for the current sheet and search text, before filtering by kind.
    pub counts: Summary,
}
/// Contents for a single inspector action. Moved records use the two row
/// addresses from the comparison, including when only one side still exists.
#[derive(Debug)]
pub struct RowPreview {
    pub old_row: Option<u32>,
    pub new_row: Option<u32>,
    pub focus: u32,
    pub fields: Vec<RowField>,
}

#[derive(Debug)]
pub struct RowField {
    pub column: u32,
    pub name: String,
    pub old: String,
    pub new: String,
    pub kind: Option<Kind>,
}

impl Analysis {
    pub fn row_preview(
        &self,
        old: &Workbook,
        new: &Workbook,
        diff: &Difference,
    ) -> Result<RowPreview> {
        use umya_spreadsheet::helper::coordinate::index_from_coordinate;
        if matches!(diff.kind, Kind::SheetAdded | Kind::SheetRemoved) {
            bail!("请选择一处单元格变化");
        }
        let pair = self
            .pairs
            .iter()
            .find(|pair| pair.label() == diff.sheet)
            .context("找不到工作表配对")?;
        let (col, row, ..) = index_from_coordinate(&diff.cell);
        let focus = col.context("请选择一处单元格变化")?;
        let before = crate::compare::sheet(old, &pair.old)?;
        let after = crate::compare::sheet(new, &pair.new)?;
        let (old_row, new_row) = if let Some(a) = &diff.alignment {
            let number = |cell: &String| index_from_coordinate(cell).1;
            (
                a.old_cell.as_ref().and_then(number),
                a.new_cell.as_ref().and_then(number),
            )
        } else {
            (before.and(row), after.and(row))
        };
        let header = self
            .key
            .as_ref()
            .filter(|_| diff.alignment.is_some())
            .map_or(0, RowKey::header_rows);
        let left = before
            .zip(old_row)
            .map(|(s, n)| s.collection_by_row(n))
            .unwrap_or_default();
        let right = after
            .zip(new_row)
            .map(|(s, n)| s.collection_by_row(n))
            .unwrap_or_default();
        let mut fields = vec![];
        for (a, b) in merge_by(left.into_iter(), right.into_iter(), |cell| {
            cell.coordinate().col_num()
        }) {
            let a = a.filter(|c| has_content(c));
            let b = b.filter(|c| has_content(c));
            let Some(source) = a.or(b) else { continue };
            let column = source.coordinate().col_num();
            let name = if header == 0 {
                String::new()
            } else {
                [after, before]
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s.cell((column, header)))
                    .map(Cell::value)
                    .find(|v| !v.is_empty())
                    .unwrap_or_default()
                    .into_owned()
            };
            fields.push(RowField {
                column,
                name,
                old: display(a),
                new: display(b),
                kind: classify(a, b).map(|v| v.0),
            });
        }
        Ok(RowPreview {
            old_row,
            new_row,
            focus,
            fields,
        })
    }

    pub(crate) fn rows(&self) -> Result<impl Iterator<Item = Result<StoredDifference>>> {
        self.store.rows()
    }
    pub fn query(&self, query: &Query, cancel: &Cancellation) -> Result<Page> {
        self.store.query(&self.pairs, query, cancel)
    }
}

pub fn analyze(
    old: &Workbook,
    new: &Workbook,
    pairs: &[SheetPair],
    cancel: &Cancellation,
    progress: impl FnMut(String),
) -> Result<Analysis> {
    analyze_with_key(old, new, pairs, None, cancel, progress)
}

pub fn analyze_with_key(
    old: &Workbook,
    new: &Workbook,
    pairs: &[SheetPair],
    key: Option<&RowKey>,
    cancel: &Cancellation,
    mut progress: impl FnMut(String),
) -> Result<Analysis> {
    let started = Instant::now();
    cancel.check()?;
    if pairs.is_empty() {
        bail!("请至少添加一组工作表");
    }
    let mut destinations = HashSet::new();
    for pair in pairs {
        if pair.old.is_none() && pair.new.is_none() {
            bail!("对比组的两侧不能同时为空");
        }
        crate::compare::sheet(old, &pair.old)?;
        crate::compare::sheet(new, &pair.new)?;
        if let Some(name) = &pair.new {
            if !destinations.insert(name.clone()) {
                bail!("新工作表 {name} 被重复配对，请为每张新工作表保留一组对比");
            }
        }
    }
    if let Some(key) = key {
        if !pairs.iter().any(|p| key.applies_to(p)) {
            bail!(
                "找不到可按主键对齐的工作表，请确认新旧两侧都已配对：{}",
                key.sheet().unwrap_or("全部工作表")
            );
        }
    }
    let mut sheets = Vec::with_capacity(pairs.len());
    let mut writer = ResultWriter::new()?;
    let mut summary = Summary::default();
    for (index, pair) in pairs.iter().enumerate() {
        cancel.check()?;
        progress(format!(
            "正在比较工作表 {}/{} · {}",
            index + 1,
            pairs.len(),
            pair.label()
        ));
        let before = crate::compare::sheet(old, &pair.old)?;
        let after = crate::compare::sheet(new, &pair.new)?;
        let mut stats = SheetSummary::default();
        let mut record = |difference: Difference| -> Result<()> {
            stats.changes.add(&difference.kind);
            summary.add(&difference.kind);
            writer.push(index, difference)
        };
        if pair.old.is_none() || pair.new.is_none() {
            record(Difference {
                sheet: pair.label(),
                cell: "—".into(),
                old: pair.old.clone().unwrap_or_default(),
                new: pair.new.clone().unwrap_or_default(),
                kind: if pair.old.is_none() {
                    Kind::SheetAdded
                } else {
                    Kind::SheetRemoved
                },
                reason: "工作表变化".into(),
                old_type: String::new(),
                new_type: String::new(),
                alignment: None,
            })?;
        }
        let label = pair.label();
        let row_key = key.filter(|k| k.applies_to(pair));
        // The last header row supplies field names. Prefer the new name,
        // falling back to the old one for removed or blank headings.
        let mut columns = HashMap::new();
        if let Some(header) = row_key.map(RowKey::header_rows).filter(|&n| n > 0) {
            for sheet in [before, after].into_iter().flatten() {
                for cell in sheet.collection_by_row(header) {
                    let name = cell.value();
                    if !name.is_empty() {
                        columns.insert(cell.coordinate().col_num(), name.into_owned());
                    }
                }
            }
        }
        let mut processed = 0;
        let rows = visit_cells(before, after, row_key, cancel, |a, b, row| {
            if processed % 4096 == 0 {
                cancel.check()?;
                progress(format!(
                    "正在比较工作表 {}/{} · {} · 已检查 {} 个单元格",
                    index + 1,
                    pairs.len(),
                    label,
                    processed
                ));
            }
            processed += 1;
            if let Some(diff) = cell_difference(&label, &columns, a, b, row) {
                record(diff)?;
            }
            Ok(())
        })
        .map_err(|e| anyhow::anyhow!("{label}：{e}"))?;
        stats.rows = row_key.map(|_| rows);
        stats.key_name = row_key
            .and_then(RowKey::single_column)
            .and_then(|index| columns.remove(&index));
        sheets.push(stats);
    }
    let store = writer.finish()?;
    cancel.check()?;
    Ok(Analysis {
        store,
        pairs: pairs.to_vec(),
        summary,
        sheets,
        key: key.cloned(),
        elapsed: started.elapsed(),
    })
}

fn cell_difference(
    sheet: &str,
    columns: &HashMap<u32, String>,
    a: Option<&Cell>,
    b: Option<&Cell>,
    row: Option<&KeyedRow>,
) -> Option<Difference> {
    let (kind, mut reason) = classify(a, b)?;
    let source = b.or(a)?.coordinate();
    let col = source.col_num();
    // Even when this cell was cleared, its record may exist at a new address.
    let destination = row.and_then(|r| r.new).unwrap_or(source.row_num());
    let alignment = row.map(|r| {
        if r.old.is_none() {
            reason = "整行新增";
        } else if r.new.is_none() {
            reason = "整行删除";
        }
        let address = |number| coordinate_from_index(col, number);
        CellAlignment {
            key: r.label.clone(),
            column: columns.get(&col).cloned().unwrap_or_default(),
            old_cell: r.old.map(address),
            new_cell: r.new.map(address),
        }
    });
    Some(Difference {
        sheet: sheet.into(),
        cell: coordinate_from_index(col, destination),
        old: display(a),
        new: display(b),
        kind,
        reason: reason.into(),
        old_type: a.map_or("", Cell::data_type).into(),
        new_type: b.map_or("", Cell::data_type).into(),
        alignment,
    })
}

// Most cells are identical. Compare their borrowed values first and only
// format changed cells. Rich text styling alone must not produce a difference.
fn classify(a: Option<&Cell>, b: Option<&Cell>) -> Option<(Kind, &'static str)> {
    let (a, b) = match (a, b) {
        (None, None) => return None,
        (None, Some(_)) => return Some((Kind::Added, "内容变化")),
        (Some(_), None) => return Some((Kind::Removed, "内容变化")),
        (Some(a), Some(b)) => (a, b),
    };
    let reason = if a.formula() != b.formula() {
        "公式变化"
    } else if a.data_type() != b.data_type() {
        "类型变化"
    } else {
        let equal = match (a.raw_value(), b.raw_value()) {
            (CellRawValue::RichText(_), _) | (_, CellRawValue::RichText(_)) => {
                a.value() == b.value()
            }
            (CellRawValue::Numeric(x), CellRawValue::Numeric(y)) => x.to_bits() == y.to_bits(),
            (x, y) => x == y,
        };
        if equal {
            return None;
        }
        if a.formula().is_empty() {
            "内容变化"
        } else {
            "计算结果变化"
        }
    };
    Some((Kind::Modified, reason))
}

/// Highlight the changed middle, respecting UTF-8 boundaries. Deliberately not a
/// character edit-distance matrix: very long spreadsheet cells stay cheap.
pub fn changed_parts<'a>(value: &'a str, other: &str) -> (&'a str, &'a str, &'a str) {
    let prefix: usize = value
        .chars()
        .zip(other.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum();
    let suffix: usize = value[prefix..]
        .chars()
        .rev()
        .zip(other[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum();
    (
        &value[..prefix],
        &value[prefix..value.len() - suffix],
        &value[value.len() - suffix..],
    )
}
