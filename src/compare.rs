use crate::alignment::RowKey;
use crate::analysis::{analyze_with_key, Analysis, Cancellation};
use crate::workbook::{safe_sheet_name, SheetPair, Workbook};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use umya_spreadsheet::{Cell, Comment, SheetStateValues, Worksheet};

pub const PREVIEW_LIMIT: usize = 5_000;

#[derive(Clone, PartialEq, Eq)]
pub struct Options {
    pub output: PathBuf,
    pub keep_format: bool,
    pub comments: bool,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Added,
    Removed,
    Modified,
    SheetAdded,
    SheetRemoved,
}

impl Kind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Added => "新增",
            Self::Removed => "删除",
            Self::Modified => "修改",
            Self::SheetAdded => "新增工作表",
            Self::SheetRemoved => "删除工作表",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Difference {
    pub sheet: String,
    pub cell: String,
    pub old: String,
    pub new: String,
    pub kind: Kind,
    pub reason: String,
    pub old_type: String,
    pub new_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<CellAlignment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellAlignment {
    pub key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub column: String,
    pub old_cell: Option<String>,
    pub new_cell: Option<String>,
}

impl Difference {
    /// The table and log show both coordinates if a row changed position.
    pub fn location(&self) -> std::borrow::Cow<'_, str> {
        if let Some(a) = &self.alignment {
            if a.old_cell != a.new_cell {
                return format!(
                    "{} → {}",
                    a.old_cell.as_deref().unwrap_or("—"),
                    a.new_cell.as_deref().unwrap_or("—")
                )
                .into();
            }
        }
        (&self.cell).into()
    }

    pub(crate) fn search_fields(&self) -> impl Iterator<Item = &str> {
        [
            self.sheet.as_str(),
            self.cell.as_str(),
            self.old.as_str(),
            self.new.as_str(),
            self.reason.as_str(),
        ]
        .into_iter()
        .chain(self.alignment.iter().flat_map(|a| {
            [
                a.key.as_str(),
                a.column.as_str(),
                a.old_cell.as_deref().unwrap_or(""),
            ]
        }))
    }
}

#[derive(Debug)]
pub struct Report {
    pub excel: PathBuf,
    pub log: PathBuf,
    pub preview: Vec<Difference>,
    pub total: usize,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
    pub sheets: usize,
    pub elapsed: Duration,
}

pub fn parse_color(color: &str) -> Result<String> {
    let color = color.strip_prefix('#').unwrap_or(color);
    if color.len() != 6 || !color.bytes().all(|c| c.is_ascii_hexdigit()) {
        bail!("高亮颜色需为 #RRGGBB，例如 #FFF0BD");
    }
    Ok(format!("FF{}", color.to_ascii_uppercase()))
}

pub(crate) fn display(cell: Option<&Cell>) -> String {
    cell.map(|c| {
        if c.formula().is_empty() {
            c.value().into_owned()
        } else {
            format!("={} [缓存值：{}]", c.formula(), c.value())
        }
    })
    .unwrap_or_default()
}

pub(crate) fn sheet<'a>(
    book: &'a Workbook,
    name: &Option<String>,
) -> Result<Option<&'a Worksheet>> {
    name.as_deref()
        .map(|n| {
            book.book
                .sheet_by_name(n)
                .with_context(|| format!("找不到工作表：{n}"))
        })
        .transpose()
}

pub fn compare(
    old: &Workbook,
    new: &Workbook,
    pairs: &[SheetPair],
    options: &Options,
    progress: impl FnMut(String),
) -> Result<Report> {
    compare_with_key(old, new, pairs, None, options, progress)
}

pub fn compare_with_key(
    old: &Workbook,
    new: &Workbook,
    pairs: &[SheetPair],
    key: Option<&RowKey>,
    options: &Options,
    mut progress: impl FnMut(String),
) -> Result<Report> {
    let started = Instant::now();
    parse_color(&options.color)?;
    let cancel = Cancellation::default();
    let analysis = analyze_with_key(old, new, pairs, key, &cancel, &mut progress)?;
    let mut report = export(old, new, &analysis, options, &cancel, progress)?;
    report.elapsed = started.elapsed();
    Ok(report)
}

/// Export an existing result, without comparing input cells again.
pub fn export(
    old: &Workbook,
    new: &Workbook,
    analysis: &Analysis,
    options: &Options,
    cancel: &Cancellation,
    mut progress: impl FnMut(String),
) -> Result<Report> {
    let started = Instant::now();
    cancel.check()?;
    let color = parse_color(&options.color)?;
    let pairs = &analysis.pairs;
    std::fs::create_dir_all(&options.output).context("无法创建输出目录，请选择可写目录")?;
    // Work in a private staging directory; publish only after both outputs succeed.
    let staging = tempfile::Builder::new()
        .prefix(".diff-excel-")
        .tempdir_in(&options.output)?;
    let excel = staging.path().join("diff.xlsx");
    let log = staging.path().join("changes.txt");
    let mut writer = BufWriter::new(std::fs::File::create(&log)?);
    writeln!(
        writer,
        "Diff Excel 2\n旧文件：{}\n新文件：{}\n",
        old.path.display(),
        new.path.display()
    )?;
    if let Some(key) = &analysis.key {
        writeln!(
            writer,
            "按主键 {} 对齐 · {} · 前 {} 行按坐标比较。仅行号变化不计入差异。",
            key.columns(),
            key.sheet().unwrap_or("全部双侧配对工作表"),
            key.header_rows()
        )?;
        writeln!(
            writer,
            "位置显示旧坐标 → 新坐标。整行删除另存到已删行工作表，其他工作表按坐标比较。"
        )?;
    } else {
        writeln!(writer, "按坐标比较值、类型和公式，忽略纯样式变化。")?;
    }
    let mut output = if options.keep_format && !new.empty {
        new.book.clone()
    } else {
        let mut plain = umya_spreadsheet::new_file_empty_worksheet();
        plain.set_date1904(new.book.date1904());
        plain.set_defined_names(new.book.defined_names().to_vec());
        // Keep formula dependencies even when exporting without formatting.
        for source in new.book.sheet_collection() {
            let target = plain.new_sheet(source.name())?;
            target.set_defined_names(source.defined_names().to_vec());
            for (i, cell) in source.collection_to_hashmap().values().enumerate() {
                if i % 4096 == 0 {
                    cancel.check()?;
                }
                let c = cell.coordinate();
                target
                    .cell_mut((c.col_num(), c.row_num()))
                    .set_cell_value(cell.cell_value().clone());
            }
        }
        plain
    };
    let mut used: HashSet<String> = output
        .sheet_collection()
        .iter()
        .map(|s| s.name().to_lowercase())
        .collect();
    let mut report = Report {
        excel: PathBuf::new(),
        log: PathBuf::new(),
        preview: Vec::new(),
        total: 0,
        added: 0,
        removed: 0,
        modified: 0,
        sheets: pairs.len(),
        elapsed: Duration::ZERO,
    };

    let mut changes = analysis.rows()?;
    let mut next = changes.next().transpose()?;
    for (index, pair) in pairs.iter().enumerate() {
        cancel.check()?;
        progress(format!(
            "正在准备导出 {}/{} · {}",
            index + 1,
            pairs.len(),
            pair.label()
        ));
        let old_sheet = sheet(old, &pair.old)?;
        let output_name = if let Some(name) = &pair.new {
            name.clone()
        } else {
            let base = format!("{}（已删除）", pair.old.as_deref().unwrap());
            let name = safe_sheet_name(&base, &mut used);
            let target = output.new_sheet(&name)?;
            if options.keep_format {
                let source = old_sheet.unwrap();
                // Copy presentation only. Cloning an old worksheet wholesale
                // could duplicate table names and old workbook-scoped objects.
                for (i, cell) in source.collection_to_hashmap().values().enumerate() {
                    if i % 4096 == 0 {
                        cancel.check()?;
                    }
                    let c = cell.coordinate();
                    target
                        .cell_mut((c.col_num(), c.row_num()))
                        .set_style(cell.style().clone());
                }
                *target.column_dimensions_mut() = source.column_dimensions().to_vec();
                *target.row_dimensions_to_hashmap_mut() =
                    source.row_dimensions_to_hashmap().clone();
                *target.merge_cells_mut() = source.merge_cells().to_vec();
                *target.comments_mut() = source.comments().to_vec();
                target.set_sheet_format_properties(source.sheet_format_properties().clone());
            }
            name
        };
        writeln!(writer, "\n=== {} | 输出：{} ===", pair.label(), output_name)?;
        if let Some(rows) = &analysis.sheets[index].rows {
            writeln!(
                writer,
                "匹配 {} 行，其中 {} 行位置变化，新增 {} 行，删除 {} 行",
                rows.matched, rows.moved, rows.added, rows.removed
            )?;
        }
        let mut removed_rows = Vec::new();
        let target = output.sheet_by_name_mut(&output_name)?;
        let mut comment_indices: HashMap<String, usize> = target
            .comments()
            .iter()
            .enumerate()
            .map(|(i, c)| (c.coordinate().get_coordinate(), i))
            .collect();
        while next.as_ref().is_some_and(|r| r.pair == index) {
            cancel.check()?;
            let diff = next.take().unwrap().difference;
            next = changes.next().transpose()?;
            if matches!(diff.kind, Kind::SheetAdded | Kind::SheetRemoved) {
                record(&mut report, &mut writer, diff)?;
                continue;
            }
            if diff
                .alignment
                .as_ref()
                .is_some_and(|a| a.new_cell.is_none())
            {
                // A different record may now occupy the old address. Never
                // highlight or clear that address in the new worksheet.
                let original = old_sheet
                    .and_then(|s| s.cell(diff.cell.as_str()))
                    .context("找不到已删除行的原始单元格")?;
                let row = original.coordinate().row_num();
                if removed_rows.last() != Some(&row) {
                    removed_rows.push(row);
                }
                record(&mut report, &mut writer, diff)?;
                continue;
            }
            let cell = &diff.cell;
            // The new workbook already contains the right value (including
            // blanks). Only add the highlight and optional note.
            target
                .style_mut(cell.as_str())
                .set_background_color_solid(&color);
            if options.comments && diff.kind != Kind::Added {
                let existing = comment_indices.get(cell).copied();
                let mut note = format!("Diff Excel · {} · {}", diff.kind.label(), diff.reason);
                if let Some(a) = &diff.alignment {
                    note.push_str(&format!("\n主键：{}\n位置：{}", a.key, diff.location()));
                    if !a.column.is_empty() {
                        note.push_str(&format!("\n字段：{}", a.column));
                    }
                }
                note.push_str(&format!("\n旧内容：{}\n新内容：{}", diff.old, diff.new));
                if let Some(index) = existing {
                    let comment = &mut target.comments_mut()[index];
                    let text = comment.text();
                    let previous = text
                        .text()
                        .map(|t| t.value().to_owned())
                        .or_else(|| text.rich_text().map(|r| r.text().into_owned()))
                        .unwrap_or_default();
                    comment.text_mut().remove_rich_text();
                    comment.set_text_string(format!("{previous}\n\n{note}"));
                } else {
                    let mut comment = Comment::default();
                    comment
                        .new_comment(cell.as_str())
                        .set_author("Diff Excel")
                        .set_text_string(note);
                    comment_indices.insert(cell.clone(), target.comments().len());
                    target.comments_mut().push(comment);
                }
            }
            record(&mut report, &mut writer, diff)?;
        }
        if !removed_rows.is_empty() {
            let source = old_sheet.context("找不到已删除行的原始工作表")?;
            let name = safe_sheet_name(&format!("已删行-{}", source.name()), &mut used);
            let target = output.new_sheet(&name)?;
            let headers = analysis.key.as_ref().unwrap().header_rows();
            write_removed_rows(
                source,
                target,
                &removed_rows,
                headers,
                options.keep_format,
                &color,
                cancel,
            )?;
            writeln!(
                writer,
                "已删除的 {} 行保存在「{}」中，旧公式以文本保留。",
                removed_rows.len(),
                name
            )?;
        }
    }
    cancel.check()?;
    // Excel requires at least one visible worksheet.
    let visible = output
        .sheet_collection()
        .iter()
        .position(|s| matches!(s.state(), SheetStateValues::Visible));
    if visible.is_none() {
        output
            .sheet_mut(0)
            .unwrap()
            .set_state(SheetStateValues::Visible);
    }
    output.set_active_sheet(visible.unwrap_or(0) as u32);
    progress("正在保存 Excel 和完整差异日志…".to_owned());
    umya_spreadsheet::writer::xlsx::write(&output, &excel).context("写入差异 Excel 失败")?;
    writeln!(
        writer,
        "\n总差异：{}，新增：{}，删除：{}，修改：{}",
        report.total, report.added, report.removed, report.modified
    )?;
    cancel.check()?;
    writer.flush()?;
    drop(writer);
    cancel.check()?;
    // Reserve a unique final name. Rename within the same filesystem is atomic.
    let final_dir = tempfile::Builder::new()
        .prefix("comparison-")
        .tempdir_in(&options.output)?;
    std::fs::rename(&excel, final_dir.path().join("diff.xlsx"))?;
    std::fs::rename(&log, final_dir.path().join("changes.txt"))?;
    let final_path = final_dir.keep();
    report.excel = final_path.join("diff.xlsx");
    report.log = final_path.join("changes.txt");
    report.elapsed = started.elapsed();
    Ok(report)
}

// Compact the deleted records below the original headers. A formula moved to
// another worksheet must be text: recalculating it there could give a new value.
fn write_removed_rows(
    source: &Worksheet,
    target: &mut Worksheet,
    rows: &[u32],
    headers: u32,
    keep_format: bool,
    color: &str,
    cancel: &Cancellation,
) -> Result<()> {
    if keep_format {
        *target.column_dimensions_mut() = source.column_dimensions().to_vec();
    }
    let mut last_col = 0;
    for (i, cell) in source.collection_to_hashmap().values().enumerate() {
        if i % 4096 == 0 {
            cancel.check()?;
        }
        let coord = cell.coordinate();
        let row = coord.row_num();
        let dest = if row <= headers {
            row
        } else if let Ok(index) = rows.binary_search(&row) {
            headers + 1 + index as u32
        } else {
            continue;
        };
        if !crate::alignment::has_content(cell) {
            continue;
        }
        let col = coord.col_num();
        last_col = last_col.max(col);
        let out = target.cell_mut((col, dest));
        if cell.formula().is_empty() {
            out.set_cell_value(cell.cell_value().clone());
        } else {
            out.set_value_string(display(Some(cell)));
        }
        if keep_format {
            out.set_style(cell.style().clone());
        }
        if row > headers {
            out.style_mut().set_background_color_solid(color);
        }
    }
    if headers > 0 && last_col < 16_384 {
        target
            .cell_mut((last_col + 1, headers))
            .set_value_string("旧表行号");
        for (i, &row) in rows.iter().enumerate() {
            if i % 4096 == 0 {
                cancel.check()?;
            }
            target
                .cell_mut((last_col + 1, headers + 1 + i as u32))
                .set_value_number(row);
        }
    }
    Ok(())
}

fn record(report: &mut Report, writer: &mut impl Write, diff: Difference) -> Result<()> {
    report.total += 1;
    match diff.kind {
        Kind::Added | Kind::SheetAdded => report.added += 1,
        Kind::Removed | Kind::SheetRemoved => report.removed += 1,
        Kind::Modified => report.modified += 1,
    }
    // Debug string escaping keeps tabs/newlines in cells from corrupting the log.
    write!(
        writer,
        "[{}] {} {} | {:?} → {:?}",
        diff.kind.label(),
        diff.sheet,
        diff.location(),
        diff.old,
        diff.new
    )?;
    if let Some(a) = &diff.alignment {
        write!(writer, " | 主键 {:?}", a.key)?;
        if !a.column.is_empty() {
            write!(writer, " | 字段 {:?}", a.column)?;
        }
    }
    if diff.reason == "类型变化" {
        write!(writer, " | 类型变化 {} → {}", diff.old_type, diff.new_type)?;
    } else if diff.reason != "内容变化" {
        write!(writer, " | {}", diff.reason)?;
    }
    writeln!(writer)?;
    if report.preview.len() < PREVIEW_LIMIT {
        report.preview.push(diff);
    }
    Ok(())
}
