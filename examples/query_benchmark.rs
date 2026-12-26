//! Isolate analysis and paging from workbook I/O. The same fixture runs on 2.1.
use anyhow::Result;
use diff_excel::{
    analysis::{analyze, Cancellation, Query},
    workbook::{match_all, Workbook},
};
use std::time::Instant;

fn main() -> Result<()> {
    let mut old = Workbook {
        path: "old.xlsx".into(),
        book: umya_spreadsheet::new_file(),
        empty: false,
    };
    let mut new = old.clone();
    let a = old.book.sheet_mut(0).unwrap();
    let b = new.book.sheet_mut(0).unwrap();
    for row in 1..=100_000 {
        a.cell_mut((1, row)).set_value_number(row);
        b.cell_mut((1, row)).set_value_number(row);
        if row % 10 != 0 {
            a.cell_mut((2, row)).set_value(format!("原订单-{row}"));
        }
        b.cell_mut((2, row)).set_value(format!("订单-NEW-{row}"));
    }
    let cancel = Cancellation::default();
    let result = analyze(
        &old,
        &new,
        &match_all(&old.sheets(), &new.sheets()),
        &cancel,
        |_| {},
    )?;
    assert_eq!(result.summary.total, 100_000);
    println!("analyze_ms={:.3}", result.elapsed.as_secs_f64() * 1000.);
    for (name, kind, text, offset, total, first) in [
        ("first", 0, "", 0, 100_000, "B1"),
        ("last", 0, "", 99_800, 100_000, "B99801"),
        ("added_last", 1, "", 9_800, 10_000, "B98010"),
        ("search", 0, "new-9", 0, 11_111, "B9"),
        ("search_last", 0, "new-9", 11_000, 11_111, "B99889"),
    ] {
        let query = Query {
            kind,
            text: text.into(),
            offset,
            ..Query::default()
        };
        let start = Instant::now();
        let page = result.query(&query, &cancel)?;
        let elapsed = start.elapsed();
        assert_eq!(page.total, total);
        assert_eq!(page.rows.len(), query.limit.min(total - offset));
        assert_eq!(page.rows[0].cell, first);
        println!("{name}_ms={:.3}", elapsed.as_secs_f64() * 1000.);
    }
    Ok(())
}
