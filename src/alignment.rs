//! Align data rows by an explicit, unique key. Headers and unselected sheets
//! retain coordinate semantics. Never guess a pairing when data is ambiguous.
use crate::{analysis::Cancellation, workbook::SheetPair};
use anyhow::{bail, ensure, Result};
use std::collections::{HashMap, HashSet};
use umya_spreadsheet::{
    helper::coordinate::{column_index_from_string, string_from_column_index},
    Cell, CellRawValue, Worksheet,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowKey {
    columns: Vec<u32>,
    header_rows: u32,
    sheet: Option<String>,
}

impl RowKey {
    pub fn parse(columns: &str, header_rows: u32, sheet: Option<String>) -> Result<Self> {
        ensure!(header_rows < 1_048_576, "表头行数应在 0 到 1048575 之间");
        let mut indices = Vec::new();
        let mut seen = HashSet::new();
        for column in columns.split([',', '，']) {
            let name = column.trim().to_ascii_uppercase();
            ensure!(
                (1..=3).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_uppercase()),
                "请填写有效的主键列字母，例如 A 或 A,C"
            );
            let index = column_index_from_string(&name);
            ensure!(index <= 16_384, "主键列 {name} 超出 Excel 范围 A 到 XFD");
            ensure!(seen.insert(index), "主键列 {name} 重复，请只填写一次");
            indices.push(index);
        }
        Ok(Self {
            columns: indices,
            header_rows,
            sheet,
        })
    }

    pub fn columns(&self) -> String {
        self.columns
            .iter()
            .copied()
            .map(string_from_column_index)
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn single_column(&self) -> Option<u32> {
        (self.columns.len() == 1).then(|| self.columns[0])
    }

    pub fn header_rows(&self) -> u32 {
        self.header_rows
    }

    pub fn sheet(&self) -> Option<&str> {
        self.sheet.as_deref()
    }

    pub fn applies_to(&self, pair: &SheetPair) -> bool {
        pair.old.is_some()
            && pair
                .new
                .as_ref()
                .is_some_and(|name| self.sheet.as_ref().is_none_or(|sheet| sheet == name))
    }

    fn values(&self, cells: &[&Cell]) -> Result<Vec<String>> {
        let mut values = Vec::with_capacity(self.columns.len());
        for &col in &self.columns {
            let cell = cells
                .binary_search_by_key(&col, |c| c.coordinate().col_num())
                .ok()
                .map(|i| cells[i]);
            if cell.is_some_and(|c| !c.formula().is_empty() || c.raw_value().is_error()) {
                bail!(
                    "主键列 {} 含公式或错误值，请选择稳定的编号列",
                    string_from_column_index(col)
                );
            }
            let value = cell.map(|c| c.value().into_owned()).unwrap_or_default();
            ensure!(
                !value.trim().is_empty(),
                "主键列 {} 为空，请补全编号或调整表头行数",
                string_from_column_index(col)
            );
            values.push(value);
        }
        Ok(values)
    }

    fn label(&self, values: &[String]) -> String {
        self.columns
            .iter()
            .zip(values)
            .map(|(&col, value)| format!("{}={value}", string_from_column_index(col)))
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct RowSummary {
    pub matched: usize,
    pub moved: usize,
    pub added: usize,
    pub removed: usize,
}

pub(crate) fn has_content(cell: &Cell) -> bool {
    !cell.formula().is_empty()
        || match cell.raw_value() {
            CellRawValue::Empty => false,
            CellRawValue::String(value) => !value.is_empty(),
            CellRawValue::RichText(_) | CellRawValue::Lazy(_) => !cell.value().is_empty(),
            _ => true,
        }
}

// Merge already-sorted sparse rows or columns. Neither a second coordinate
// tree nor a rectangular scan up to the last populated Excel cell is needed.
pub(crate) fn merge_by<T>(
    left: impl Iterator<Item = T>,
    right: impl Iterator<Item = T>,
    key: impl Fn(&T) -> u32,
) -> impl Iterator<Item = (Option<T>, Option<T>)> {
    let mut a = left.peekable();
    let mut b = right.peekable();
    std::iter::from_fn(move || match (a.peek().map(&key), b.peek().map(&key)) {
        (None, None) => None,
        (Some(x), Some(y)) if x == y => Some((a.next(), b.next())),
        (Some(x), y) if y.is_none_or(|n| x < n) => Some((a.next(), None)),
        _ => Some((None, b.next())),
    })
}

fn row(cells: &[&Cell]) -> u32 {
    cells[0].coordinate().row_num()
}

fn rows<'a>(cells: &'a [&'a Cell]) -> impl Iterator<Item = &'a [&'a Cell]> {
    cells.chunk_by(|a, b| a.coordinate().row_num() == b.coordinate().row_num())
}

pub(crate) struct KeyedRow {
    pub label: String,
    pub old: Option<u32>,
    pub new: Option<u32>,
}

pub(crate) fn visit_cells(
    before: Option<&Worksheet>,
    after: Option<&Worksheet>,
    key: Option<&RowKey>,
    cancel: &Cancellation,
    mut visit: impl FnMut(Option<&Cell>, Option<&Cell>, Option<&KeyedRow>) -> Result<()>,
) -> Result<RowSummary> {
    let mut visit_row = |left: &[&Cell], right: &[&Cell], keyed: Option<KeyedRow>| -> Result<()> {
        for (a, b) in merge_by(left.iter().copied(), right.iter().copied(), |cell| {
            cell.coordinate().col_num()
        }) {
            visit(
                a.filter(|c| has_content(c)),
                b.filter(|c| has_content(c)),
                keyed.as_ref(),
            )?;
        }
        Ok(())
    };
    let a = before.map(Worksheet::cells_sorted).unwrap_or_default();
    cancel.check()?;
    let b = after.map(Worksheet::cells_sorted).unwrap_or_default();
    cancel.check()?;
    let headers = |cells: &[&Cell]| {
        key.map_or(cells.len(), |k| {
            cells.partition_point(|c| c.coordinate().row_num() <= k.header_rows)
        })
    };
    let (a_header, a_data) = a.split_at(headers(&a));
    let (b_header, b_data) = b.split_at(headers(&b));
    for (left, right) in merge_by(rows(a_header), rows(b_header), |cells| row(cells)) {
        visit_row(left.unwrap_or_default(), right.unwrap_or_default(), None)?;
    }
    let mut summary = RowSummary::default();
    let Some(key) = key else { return Ok(summary) };

    // Tuple components are separate values, so punctuation in keys cannot
    // accidentally merge records. Only use the formatted label for display.
    let read_key = |side: &str, cells: &[&Cell]| {
        key.values(cells)
            .map_err(|e| anyhow::anyhow!("{side}第 {} 行的{e}", row(cells)))
    };
    let mut old = HashMap::new();
    for cells in rows(a_data) {
        cancel.check()?;
        if !cells.iter().any(|c| has_content(c)) {
            continue;
        }
        let values = read_key("旧表", cells)?;
        if let Some(first) = old.insert(values, cells) {
            bail!(
                "旧表第 {} 行与第 {} 行的主键重复，请检查数据或增加主键列",
                row(first),
                row(cells)
            );
        }
    }
    let mut seen = HashMap::new();
    for cells in rows(b_data) {
        cancel.check()?;
        if !cells.iter().any(|c| has_content(c)) {
            continue;
        }
        let values = read_key("新表", cells)?;
        let previous = old.remove(&values);
        let label = key.label(&values);
        if let Some(first) = seen.insert(values, row(cells)) {
            bail!(
                "新表第 {first} 行与第 {} 行的主键重复，请检查数据或增加主键列",
                row(cells)
            );
        }
        if let Some(previous) = previous {
            summary.matched += 1;
            summary.moved += usize::from(row(previous) != row(cells));
        } else {
            summary.added += 1;
        }
        let aligned = KeyedRow {
            label,
            old: previous.map(row),
            new: Some(row(cells)),
        };
        visit_row(previous.unwrap_or_default(), cells, Some(aligned))?;
    }
    // Emit unmatched old rows last, in their original order.
    summary.removed = old.len();
    let mut deleted: Vec<_> = old.into_iter().collect();
    deleted.sort_unstable_by_key(|(_, cells)| row(cells));
    for (values, cells) in deleted {
        cancel.check()?;
        let aligned = KeyedRow {
            label: key.label(&values),
            old: Some(row(cells)),
            new: None,
        };
        visit_row(cells, &[], Some(aligned))?;
    }
    Ok(summary)
}
