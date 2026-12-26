//! Keep cell contents on disk. A block covers at most 64 consecutive records
//! in one sheet, so one u64 per category is enough to locate and count matches.
use crate::{
    analysis::{Cancellation, Page, Query},
    compare::{Difference, Kind},
    workbook::SheetPair,
};
use anyhow::{Context, Result};
use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufRead, BufReader, BufWriter, Seek, SeekFrom, Write},
    sync::{Arc, Mutex},
};
use tempfile::NamedTempFile;

// Neither delimiter is a valid byte in UTF-8. Even line breaks, quotes and
// tabs are searchable verbatim, with no matches across field boundaries.
const FIELD_END: u8 = 0xfe;
const RECORD_END: u8 = 0xff;

#[derive(Serialize, Deserialize)]
pub(crate) struct StoredDifference {
    pub pair: usize,
    pub difference: Difference,
}

#[derive(Default, Debug)]
struct Block {
    offset: u64,
    pair: usize,
    added: u64,
    removed: u64,
    modified: u64,
}

impl Block {
    fn mask(&self, kind: usize) -> u64 {
        match kind {
            1 => self.added,
            2 => self.removed,
            3 => self.modified,
            _ => self.added | self.removed | self.modified,
        }
    }
}

pub(crate) struct ResultWriter {
    file: BufWriter<NamedTempFile>,
    search_file: BufWriter<NamedTempFile>,
    blocks: Vec<Block>,
    offset: u64,
    line: Vec<u8>,
}

impl ResultWriter {
    pub fn new() -> Result<Self> {
        let file = tempfile::Builder::new()
            .prefix("diff-excel-results-")
            .tempfile()
            .context("无法创建本地差异缓存")?;
        Ok(Self {
            file: BufWriter::new(file),
            search_file: BufWriter::new(NamedTempFile::new().context("无法创建本地搜索索引")?),
            blocks: Vec::new(),
            offset: 0,
            line: Vec::new(),
        })
    }

    pub fn push(&mut self, pair: usize, difference: Difference) -> Result<()> {
        if self
            .blocks
            .last()
            .is_none_or(|b| b.pair != pair || b.mask(0) == u64::MAX)
        {
            self.blocks.push(Block {
                pair,
                offset: self.offset,
                ..Block::default()
            });
        }
        let block = self.blocks.last_mut().unwrap();
        let bit = 1 << block.mask(0).count_ones();
        match difference.kind {
            Kind::Added | Kind::SheetAdded => block.added |= bit,
            Kind::Removed | Kind::SheetRemoved => block.removed |= bit,
            Kind::Modified => block.modified |= bit,
        }

        // Normalize once, not on each keystroke. This file only contains
        // searchable text and can be scanned without decoding the JSON rows.
        self.line.clear();
        for field in difference.search_fields() {
            if field.is_ascii() {
                let start = self.line.len();
                self.line.extend_from_slice(field.as_bytes());
                self.line[start..].make_ascii_lowercase();
            } else {
                self.line.extend_from_slice(field.to_lowercase().as_bytes());
            }
            self.line.push(FIELD_END);
        }
        self.line.push(RECORD_END);
        self.search_file.write_all(&self.line)?;

        self.line.clear();
        serde_json::to_writer(&mut self.line, &StoredDifference { pair, difference })?;
        self.line.push(b'\n');
        self.file.write_all(&self.line)?;
        self.offset += self.line.len() as u64;
        Ok(())
    }

    pub fn finish(self) -> Result<ResultStore> {
        Ok(ResultStore {
            file: self.file.into_inner().map_err(|e| e.into_error())?,
            search_file: self.search_file.into_inner().map_err(|e| e.into_error())?,
            blocks: self.blocks,
            last_search: Mutex::default(),
        })
    }
}

#[derive(Debug)]
pub(crate) struct ResultStore {
    file: NamedTempFile,
    search_file: NamedTempFile,
    blocks: Vec<Block>,
    // Only the last keyword is cached. Paging and changing filters share it.
    last_search: Mutex<Option<(String, Arc<[u64]>)>>,
}

impl ResultStore {
    fn reader(&self) -> Result<BufReader<File>> {
        Ok(BufReader::new(self.file.reopen()?))
    }

    pub fn rows(&self) -> Result<impl Iterator<Item = Result<StoredDifference>>> {
        Ok(self
            .reader()?
            .lines()
            .map(|line| Ok(serde_json::from_str(&line?)?)))
    }

    fn search(&self, keyword: &str, cancel: &Cancellation) -> Result<Arc<[u64]>> {
        let text = keyword.to_lowercase();
        if let Some((last, hits)) = &*self.last_search.lock().unwrap() {
            if last == &text {
                return Ok(Arc::clone(hits));
            }
        }
        // Never hold the cache lock while reading a file or matching text.
        let finder = Finder::new(text.as_bytes());
        let mut reader = BufReader::with_capacity(64 * 1024, self.search_file.reopen()?);
        let mut line = Vec::new();
        let mut hits = Vec::with_capacity(self.blocks.len());
        for block in &self.blocks {
            cancel.check()?;
            let mut mask = 0;
            for bit in 0..block.mask(0).count_ones() {
                line.clear();
                reader.read_until(RECORD_END, &mut line)?;
                anyhow::ensure!(
                    line.last() == Some(&RECORD_END),
                    "搜索索引不完整，请重新对比"
                );
                if finder.find(&line).is_some() {
                    mask |= 1 << bit;
                }
            }
            hits.push(mask);
        }
        let hits: Arc<[u64]> = hits.into();
        let mut cache = self.last_search.lock().unwrap();
        cancel.check()?;
        *cache = Some((text, Arc::clone(&hits)));
        Ok(hits)
    }

    pub fn query(&self, pairs: &[SheetPair], query: &Query, cancel: &Cancellation) -> Result<Page> {
        cancel.check()?;
        let sheets = query.sheet.as_ref().map(|name| {
            pairs
                .iter()
                .map(|pair| pair.label() == *name)
                .collect::<Vec<_>>()
        });
        let hits = (!query.text.is_empty())
            .then(|| self.search(&query.text, cancel))
            .transpose()?;
        let mut reader = self.reader()?;
        let mut line = Vec::new();
        let mut page = Page::default();
        let mut next_block = 0;
        for (index, block) in self.blocks.iter().enumerate() {
            cancel.check()?;
            if sheets
                .as_ref()
                .is_some_and(|selected| !selected[block.pair])
            {
                continue;
            }
            let matches = hits.as_ref().map_or(u64::MAX, |hits| hits[index]);
            page.counts.added += (block.added & matches).count_ones() as usize;
            page.counts.removed += (block.removed & matches).count_ones() as usize;
            page.counts.modified += (block.modified & matches).count_ones() as usize;
            let mask = block.mask(query.kind) & matches;
            let mut skip = query.offset.saturating_sub(page.total);
            let count = mask.count_ones() as usize;
            page.total += count;
            if skip >= count || page.rows.len() == query.limit {
                continue;
            }
            if next_block != index {
                reader.seek(SeekFrom::Start(block.offset))?;
            }
            next_block = index + 1;
            for bit in 0..block.mask(0).count_ones() {
                if page.rows.len() == query.limit {
                    break;
                }
                if mask & (1 << bit) == 0 || skip > 0 {
                    if mask & (1 << bit) != 0 {
                        skip -= 1;
                    }
                    reader.skip_until(b'\n')?;
                    continue;
                }
                line.clear();
                reader.read_until(b'\n', &mut line)?;
                page.rows
                    .push(serde_json::from_slice::<StoredDifference>(&line)?.difference);
            }
        }
        page.counts.total = page.counts.added + page.counts.removed + page.counts.modified;
        cancel.check()?;
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_queries_match_linear_scan_across_partial_blocks_and_concurrent_searches() {
        let mut writer = ResultWriter::new().unwrap();
        let mut pairs = Vec::new();
        let mut all = Vec::new();
        for (pair, len) in [63, 64, 65, 130].into_iter().enumerate() {
            let name = format!("清单{pair}");
            let sheet = SheetPair {
                old: (pair != 2).then(|| name.clone()),
                new: (pair != 3).then_some(name),
            };
            for row in 0..len {
                let kind = match (pair, row) {
                    (2, 0) => Kind::SheetAdded,
                    (3, 0) => Kind::SheetRemoved,
                    (2, _) => Kind::Added,
                    (3, _) => Kind::Removed,
                    (_, n) if n % 3 == 0 => Kind::Modified,
                    (_, n) if n % 3 == 1 => Kind::Added,
                    _ => Kind::Removed,
                };
                let d = Difference {
                    sheet: sheet.label(),
                    cell: format!("B{}", row + 1),
                    kind,
                    old: format!("ÉCOLE\n{row}\t甲"),
                    new: format!("乙\"İ😀-{row}"),
                    reason: "内容变化".into(),
                    old_type: "s".into(),
                    new_type: "s".into(),
                    alignment: None,
                };
                writer.push(pair, d.clone()).unwrap();
                all.push(d);
            }
            pairs.push(sheet);
        }
        let store = writer.finish().unwrap();
        let verify = |word: &str| {
            let text = word.to_lowercase();
            for kind in 0..=3 {
                for sheet in [None, Some(pairs[2].label()), Some(pairs[0].label())] {
                    let mut counts = [0; 4];
                    let expected: Vec<_> = all
                        .iter()
                        .filter(|d| {
                            sheet.as_ref().is_none_or(|s| *s == d.sheet)
                                && d.search_fields().any(|f| f.to_lowercase().contains(&text))
                        })
                        .filter(|d| {
                            let category = match d.kind {
                                Kind::Added | Kind::SheetAdded => 1,
                                Kind::Removed | Kind::SheetRemoved => 2,
                                Kind::Modified => 3,
                            };
                            counts[0] += 1;
                            counts[category] += 1;
                            kind == 0 || kind == category
                        })
                        .map(|d| (&d.sheet, &d.cell))
                        .collect();
                    for (offset, limit) in [(0, 0), (0, 75), (62, 130), (64, 1), (usize::MAX, 2)] {
                        let query = Query {
                            kind,
                            sheet: sheet.clone(),
                            text: word.into(),
                            offset,
                            limit,
                        };
                        let page = store
                            .query(&pairs, &query, &Cancellation::default())
                            .unwrap();
                        assert_eq!(page.total, expected.len(), "{query:?}");
                        let n = &page.counts;
                        assert_eq!([n.total, n.added, n.removed, n.modified], counts);
                        let actual = page.rows.iter().map(|d| (&d.sheet, &d.cell));
                        assert!(
                            actual.eq(expected.iter().copied().skip(offset).take(limit)),
                            "{query:?}"
                        );
                    }
                }
            }
        };
        std::thread::scope(|s| {
            for word in ["", "éColE\n1", "清单1", "乙\"İ😀", "\t甲", "甲乙", "B64"] {
                let verify = &verify;
                s.spawn(move || verify(word));
            }
        });
    }
}
