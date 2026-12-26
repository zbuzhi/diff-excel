use clap::Parser;
use diff_excel::{
    alignment::{RowKey, RowSummary},
    analysis::{analyze, analyze_with_key, Analysis, Cancellation, Query},
    cli::Args,
    compare::{export, Kind, Options},
    workbook::{match_all, SheetPair, Workbook},
};
use std::{path::Path, process::Command};
use umya_spreadsheet::{self as xlsx, Worksheet};

fn table(data: &[&[&str]]) -> Workbook {
    let mut book = xlsx::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    for (r, row) in data.iter().enumerate() {
        for (c, value) in row.iter().enumerate() {
            if !value.is_empty() {
                sheet
                    .cell_mut((c as u32 + 1, r as u32 + 1))
                    .set_value_string(*value);
            }
        }
    }
    Workbook {
        book,
        path: "table.xlsx".into(),
        empty: false,
    }
}

fn keyed(old: &Workbook, new: &Workbook, columns: &str, headers: u32) -> anyhow::Result<Analysis> {
    let key = RowKey::parse(columns, headers, None)?;
    analyze_with_key(
        old,
        new,
        &match_all(&old.sheets(), &new.sheets()),
        Some(&key),
        &Cancellation::default(),
        |_| {},
    )
}

fn color(sheet: &Worksheet, cell: &str) -> Option<String> {
    Some(
        sheet
            .style(cell)
            .fill()?
            .pattern_fill()?
            .foreground_color()?
            .argb_str(),
    )
}

fn save(book: &Workbook, path: &Path) -> Workbook {
    xlsx::writer::xlsx::write(&book.book, path).unwrap();
    Workbook::load(path).unwrap()
}

#[test]
fn reorder_alone_has_no_differences_and_does_not_change_default_mode() {
    let a = table(&[&["订单号", "客户"], &["001", "甲"], &["002", "乙"]]);
    let mut b = table(&[&["订单号", "客户"], &["002", "乙"], &[], &["001", "甲"]]);
    b.book
        .sheet_mut(0)
        .unwrap()
        .style_mut("D1048576")
        .font_mut()
        .set_bold(true);
    let result = keyed(&a, &b, "a", 1).unwrap();
    assert_eq!(result.summary.total, 0);
    assert_eq!(
        result.sheets[0].rows,
        Some(RowSummary {
            matched: 2,
            moved: 2,
            ..Default::default()
        })
    );
    let normal = analyze(
        &a,
        &b,
        &match_all(&a.sheets(), &b.sheets()),
        &Cancellation::default(),
        |_| {},
    )
    .unwrap();
    assert_eq!(normal.summary.total, 6);
    assert!(normal.sheets[0].rows.is_none());
}

#[test]
fn composite_keys_preserve_boundaries_headers_and_raw_value_types() {
    // Concatenating the two components with a delimiter would collide.
    let a = table(&[
        &["标题"],
        &["店铺", "货号", "数量"],
        &["a|b", "c", "12"],
        &["a", "b|c", "13"],
    ]);
    let mut b = table(&[
        &["新标题"],
        &["店铺", "货号", "数量"],
        &["a", "b|c", "13"],
        &["a|b", "c", "12"],
    ]);
    b.book
        .sheet_mut(0)
        .unwrap()
        .cell_mut("C4")
        .set_value_number(12);
    let result = keyed(&a, &b, "a， b", 2).unwrap();
    assert_eq!(result.key.as_ref().unwrap().columns(), "A,B");
    let page = result
        .query(&Query::default(), &Cancellation::default())
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.rows[0].cell, "A1");
    assert!(page.rows[0].alignment.is_none());
    assert_eq!(page.rows[1].location(), "C3 → C4");
    assert_eq!(page.rows[1].reason, "类型变化");
    assert_eq!(page.rows[1].alignment.as_ref().unwrap().key, "A=a|b · B=c");
    for word in ["A|B", "c3", "C4", "类型变化", "数量"] {
        let page = result
            .query(
                &Query {
                    text: word.into(),
                    ..Default::default()
                },
                &Cancellation::default(),
            )
            .unwrap();
        assert_eq!(page.total, 1, "{word}");
        assert_eq!(page.rows[0].cell, "C4");
    }
}

#[test]
fn inspector_follows_a_moved_record_including_unchanged_and_cleared_fields() {
    let old = table(&[
        &["编号", "名称", "说明", "数量"],
        &["K1", "甲", "已完成", "12"],
        &["K2", "乙", "保留", "31"],
    ]);
    let new = table(&[
        &["订单编号", "名称", "说明", "数量"],
        &["K3", "丙", "新增", "65"],
        &["K1", "甲", "", "13"],
    ]);
    let result = keyed(&old, &new, "A", 1).unwrap();
    assert_eq!(result.sheets[0].key_name.as_deref(), Some("订单编号"));
    let page = result
        .query(&Query::default(), &Cancellation::default())
        .unwrap();
    let inspect = |location: &str| {
        let diff = page.rows.iter().find(|d| d.location() == location).unwrap();
        result.row_preview(&old, &new, diff).unwrap()
    };
    let moved = inspect("C2 → C3");
    assert_eq!(
        (moved.old_row, moved.new_row, moved.focus),
        (Some(2), Some(3), 3)
    );
    let fields = moved
        .fields
        .iter()
        .map(|f| {
            (
                f.name.as_str(),
                f.old.as_str(),
                f.new.as_str(),
                f.kind.clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        fields,
        [
            ("订单编号", "K1", "K1", None),
            ("名称", "甲", "甲", None),
            ("说明", "已完成", "", Some(Kind::Removed)),
            ("数量", "12", "13", Some(Kind::Modified)),
        ]
    );
    let added = inspect("— → A2");
    let removed = inspect("A3 → —");
    assert_eq!((added.old_row, added.new_row), (None, Some(2)));
    assert_eq!((removed.old_row, removed.new_row), (Some(3), None));
    assert!(added
        .fields
        .iter()
        .all(|f| f.old.is_empty() && f.kind == Some(Kind::Added)));
    assert!(removed
        .fields
        .iter()
        .all(|f| f.new.is_empty() && f.kind == Some(Kind::Removed)));
    let header = inspect("A1");
    assert_eq!((header.old_row, header.new_row), (Some(1), Some(1)));
    assert_eq!(header.fields[0].name, "");
}

#[test]
fn inspector_respects_coordinates_and_single_sided_sheets() {
    let old = table(&[&["a", "unchanged"]]);
    let mut new = table(&[&["b", "unchanged"]]);
    new.book
        .new_sheet("新增")
        .unwrap()
        .cell_mut("C7")
        .set_value("新");
    let result = analyze(
        &old,
        &new,
        &match_all(&old.sheets(), &new.sheets()),
        &Cancellation::default(),
        |_| {},
    )
    .unwrap();
    let page = result
        .query(&Query::default(), &Cancellation::default())
        .unwrap();
    let preview = |i| result.row_preview(&old, &new, &page.rows[i]);
    let row = preview(0).unwrap();
    assert_eq!((row.old_row, row.new_row, row.focus), (Some(1), Some(1), 1));
    assert_eq!(row.fields[1].kind, None);
    assert_eq!(page.rows[1].kind, Kind::SheetAdded);
    assert!(preview(1).is_err());
    let row = preview(2).unwrap();
    assert_eq!((row.old_row, row.new_row, row.focus), (None, Some(7), 3));
    assert_eq!(row.fields[0].new, "新");
}

#[test]
fn raw_keys_keep_leading_zeroes_case_and_significant_spaces() {
    let mut old = table(&[&["12"], &["0012"], &["Ab"], &["X "]]);
    old.book
        .sheet_mut(0)
        .unwrap()
        .cell_mut("A1")
        .set_value_number(12);
    let new = table(&[&["0012"], &["12"], &["ab"], &["X"]]);
    let result = keyed(&old, &new, "A", 0).unwrap();
    assert_eq!(
        result.sheets[0].rows,
        Some(RowSummary {
            matched: 2,
            moved: 2,
            added: 2,
            removed: 2
        })
    );
    let page = result
        .query(&Query::default(), &Cancellation::default())
        .unwrap();
    assert_eq!(page.total, 5);
    assert_eq!(page.rows[0].reason, "类型变化");
    assert_eq!(page.rows[0].location(), "A1 → A2");
    assert_eq!(page.rows[0].old, page.rows[0].new);
    assert_eq!(page.rows[4].old, "X ");
}

#[test]
fn moved_rows_preserve_formula_text_and_distinguish_cached_values() {
    let mut old = table(&[&["编号", "数量", "金额"], &["X", "3"], &["Y", "3"]]);
    let mut new = table(&[&["编号", "数量", "金额"], &["Y", "3"], &["X", "3"]]);
    for (book, row, formula, cached) in [(&mut old, 2, "B2*2", 6), (&mut new, 3, "B3*2", 6)] {
        book.book
            .sheet_mut(0)
            .unwrap()
            .cell_mut((3, row))
            .set_formula(formula)
            .set_formula_result_number(cached);
    }
    old.book
        .sheet_mut(0)
        .unwrap()
        .cell_mut("C3")
        .set_formula("$F$1")
        .set_formula_result_number(10);
    new.book
        .sheet_mut(0)
        .unwrap()
        .cell_mut("C2")
        .set_formula("$F$1")
        .set_formula_result_number(11);
    let result = keyed(&old, &new, "A", 1).unwrap();
    let page = result
        .query(&Query::default(), &Cancellation::default())
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.rows[0].reason, "计算结果变化");
    assert_eq!(page.rows[0].location(), "C3 → C2");
    assert_eq!(page.rows[1].reason, "公式变化");
    assert_eq!(page.rows[1].location(), "C2 → C3");
    assert_eq!(page.rows[1].new, "=B3*2 [缓存值：6]");
}

#[test]
fn export_highlights_new_coordinates_and_keeps_deleted_rows_separate() {
    let temp = tempfile::tempdir().unwrap();
    let mut a = table(&[
        &["编号", "客户", "金额", "备注"],
        &["K1", "甲", "10", "旧备注"],
        &["K2", "乙", "20"],
        &["K3", "丙", "30"],
    ]);
    let mut b = table(&[
        &["编号", "客户", "金额", "备注"],
        &["K4", "丁", "40"],
        &["K3", "丙", "30"],
        &["K1", "甲", "11"],
    ]);
    let before = a.book.sheet_mut(0).unwrap();
    before.cell_mut("D3").set_formula("C3*2");
    before.cell_mut("C3").set_value_number(20);
    before.style_mut("B3").font_mut().set_bold(true);
    for book in [&mut a, &mut b] {
        book.book
            .new_sheet("已删行-Sheet1")
            .unwrap()
            .cell_mut("A1")
            .set_value("原有数据");
    }
    let old = save(&a, &temp.path().join("旧.xlsx"));
    let new = save(&b, &temp.path().join("新.xlsx"));
    let old_bytes = std::fs::read(&old.path).unwrap();
    let new_bytes = std::fs::read(&new.path).unwrap();
    let result = keyed(&old, &new, "A", 1).unwrap();
    assert_eq!(
        (
            result.summary.added,
            result.summary.removed,
            result.summary.modified
        ),
        (3, 5, 1)
    );
    assert_eq!(
        result.sheets[0].rows,
        Some(RowSummary {
            matched: 2,
            moved: 2,
            added: 1,
            removed: 1
        })
    );
    assert_eq!(result.sheets[0].changes.total, 9);
    assert_eq!(result.sheets[1].changes.total, 0);
    let page = result
        .query(&Query::default(), &Cancellation::default())
        .unwrap();
    let locations: Vec<_> = page.rows.iter().map(|d| d.location()).collect();
    assert_eq!(
        locations,
        [
            "— → A2",
            "— → B2",
            "— → C2",
            "C2 → C4",
            "D2 → D4",
            "A3 → —",
            "B3 → —",
            "C3 → —",
            "D3 → —"
        ]
    );
    assert_eq!(page.rows[4].kind, Kind::Removed);
    assert_eq!(page.rows[4].cell, "D4");
    for keep_format in [true, false] {
        let opts = Options {
            output: temp.path().join("reports"),
            keep_format,
            comments: keep_format,
            color: "#874BAC".into(),
        };
        let report = export(&old, &new, &result, &opts, &Cancellation::default(), |_| {}).unwrap();
        let out = xlsx::reader::xlsx::read(&report.excel).unwrap();
        let sheet = out.sheet_by_name("Sheet1").unwrap();
        assert_eq!(sheet.value("A3"), "K3");
        assert_eq!(sheet.value("C3"), "30");
        assert_eq!(sheet.value("C4"), "11");
        assert_ne!(color(sheet, "C3").as_deref(), Some("FF874BAC"));
        for cell in ["A2", "B2", "C2", "C4", "D4"] {
            assert_eq!(color(sheet, cell).as_deref(), Some("FF874BAC"), "{cell}");
        }
        assert_eq!(sheet.comments().len(), if keep_format { 2 } else { 0 });
        if keep_format {
            let comment = sheet
                .comments()
                .iter()
                .find(|c| c.coordinate().get_coordinate() == "D4")
                .unwrap();
            let note = comment.text().text().unwrap().value();
            assert!(note.contains("旧备注") && note.contains("D2 → D4") && note.contains("A=K1"));
        }
        assert_eq!(
            out.sheet_by_name("已删行-Sheet1").unwrap().value("A1"),
            "原有数据"
        );
        let removed = out.sheet_by_name("已删行-Sheet1 (1)").unwrap();
        assert_eq!(removed.value("B1"), "客户");
        assert_eq!(removed.value("A2"), "K2");
        assert_eq!(removed.value("B2"), "乙");
        assert_eq!(removed.value("E2"), "3");
        assert_eq!(removed.cell("C2").unwrap().data_type(), "n");
        assert!(removed.cell("D2").unwrap().formula().is_empty());
        assert!(removed.value("D2").starts_with("=C3*2"));
        assert_eq!(color(removed, "B2").as_deref(), Some("FF874BAC"));
        if keep_format {
            assert!(removed.style("B2").font().unwrap().bold());
        }
        let log = std::fs::read_to_string(report.log).unwrap();
        assert!(
            log.contains("C2 → C4") && log.contains("A=K1") && log.contains("已删行-Sheet1 (1)")
        );
        assert_eq!(log.lines().filter(|l| l.starts_with('[')).count(), 9);
    }
    assert_eq!(std::fs::read(&old.path).unwrap(), old_bytes);
    assert_eq!(std::fs::read(&new.path).unwrap(), new_bytes);
}

#[test]
fn invalid_keys_do_not_silently_switch_modes_or_publish_reports() {
    for columns in ["", "A,", " A, a ", "A0", "A:B", "9", "XFE", "ZZZZ", "编号"] {
        assert!(RowKey::parse(columns, 1, None).is_err(), "{columns}");
    }
    assert_eq!(RowKey::parse("xfd", 0, None).unwrap().columns(), "XFD");
    assert!(RowKey::parse("A", 1_048_576, None).is_err());
    let valid = table(&[&["a", "甲"], &["b", "乙"]]);
    let duplicate = table(&[&["a", "甲"], &["a", "乙"]]);
    for (a, b, side) in [(&valid, &duplicate, "新表"), (&duplicate, &valid, "旧表")] {
        let message = keyed(a, b, "A", 0).unwrap_err().to_string();
        for expected in ["Sheet1", side, "第 1 行", "第 2 行", "重复"] {
            assert!(message.contains(expected), "{message}");
        }
        assert!(keyed(a, b, "A,B", 0).is_ok());
    }
    let missing = table(&[&["   ", "甲"]]);
    let error = keyed(&missing, &valid, "A", 0).unwrap_err().to_string();
    assert!(error.contains("主键列 A 为空") && error.contains("第 1 行"));
    let mut formula = valid.clone();
    formula
        .book
        .sheet_mut(0)
        .unwrap()
        .cell_mut("A1")
        .set_formula("B1");
    assert!(keyed(&formula, &valid, "A", 0)
        .unwrap_err()
        .to_string()
        .contains("公式"));
    let mut invalid = valid.clone();
    invalid
        .book
        .sheet_mut(0)
        .unwrap()
        .cell_mut("A2")
        .set_error("#N/A");
    let message = keyed(&valid, &invalid, "A", 0).unwrap_err().to_string();
    assert!(message.contains("新表第 2 行") && message.contains("错误值"));
    let temp = tempfile::tempdir().unwrap();
    let a = save(&valid, &temp.path().join("a.xlsx"));
    let b = save(&duplicate, &temp.path().join("b.xlsx"));
    let output = temp.path().join("reports");
    let run = Command::new(env!("CARGO_BIN_EXE_diff-excel"))
        .args(["--headless", "--key", "A", "--header-rows", "0"])
        .arg(a.path)
        .arg(b.path)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("重复"));
    assert!(!output.exists());
}

#[test]
fn target_sheet_uses_new_name_and_unpaired_sheets_keep_coordinate_semantics() {
    let mut a = table(&[&["a"], &["b"]]);
    let mut b = table(&[&["b"], &["a"]]);
    b.book.sheet_mut(0).unwrap().set_name("订单");
    a.book
        .new_sheet("参数")
        .unwrap()
        .cell_mut("C1")
        .set_value("旧");
    b.book
        .new_sheet("参数")
        .unwrap()
        .cell_mut("C1")
        .set_value("新");
    b.book
        .new_sheet("新增")
        .unwrap()
        .cell_mut("B2")
        .set_value("一行");
    let pairs = [
        SheetPair {
            old: Some("Sheet1".into()),
            new: Some("订单".into()),
        },
        SheetPair {
            old: Some("参数".into()),
            new: Some("参数".into()),
        },
        SheetPair {
            old: None,
            new: Some("新增".into()),
        },
    ];
    let run = |name: &str| {
        analyze_with_key(
            &a,
            &b,
            &pairs,
            Some(&RowKey::parse("A", 0, Some(name.into())).unwrap()),
            &Cancellation::default(),
            |_| {},
        )
    };
    let result = run("订单").unwrap();
    assert_eq!(result.summary.total, 3);
    assert_eq!(result.sheets[0].rows.as_ref().unwrap().matched, 2);
    assert!(result.sheets[1].rows.is_none() && result.sheets[2].rows.is_none());
    assert!(run("Sheet1").is_err() && run("新增").is_err());
    for arg in ["--key-sheet", "--header-rows"] {
        assert!(Args::try_parse_from(["diff-excel", arg, "1"]).is_err());
    }
}
