//! Adapt legal prefixed SpreadsheetML to the unqualified names expected by umya.
//! Never modify the source ZIP, XML text, formulas or namespaced attributes.
use anyhow::{bail, Context, Result};
use quick_xml::{
    events::{attributes::Attribute, BytesEnd, BytesStart, Event},
    name::{QName, ResolveResult},
    NsReader, Writer,
};
use std::{
    borrow::Cow,
    fs::File,
    io::{Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;
use zip_data::{write::SimpleFileOptions, ZipArchive, ZipWriter};

const MAIN: &[u8] = b"http://schemas.openxmlformats.org/spreadsheetml/2006/main";

pub(crate) fn prepare(path: &Path) -> Result<Option<NamedTempFile>> {
    let mut source = ZipArchive::new(File::open(path)?)?;
    let mut output: Option<ZipWriter<NamedTempFile>> = None;
    let mut buffer = vec![0; 64 * 1024];
    for index in 0..source.len() {
        let mut part = source.by_index(index)?;
        let name = part.name()?.into_owned();
        let compression = part.compression();
        let candidate = name.ends_with(".xml") && needs_xml_check(&mut part, &mut buffer)?;
        drop(part);

        if candidate {
            let mut data = Vec::new();
            source.by_index(index)?.read_to_end(&mut data)?;
            if let Some(adapted) = normalize(&data).with_context(|| format!("XML 部件 {name}"))? {
                // Most archives need no adaptation. Only create a copy when
                // there is an actual replacement, then catch up earlier parts.
                if output.is_none() {
                    let mut writer = ZipWriter::new(NamedTempFile::new()?);
                    for previous in 0..index {
                        writer.raw_copy_file(source.by_index(previous)?)?;
                    }
                    output = Some(writer);
                }
                let writer = output.as_mut().unwrap();
                writer.start_file(
                    &name,
                    SimpleFileOptions::default().compression_method(compression),
                )?;
                writer.write_all(&adapted)?;
                continue;
            }
        }
        if let Some(writer) = &mut output {
            writer.raw_copy_file(source.by_index(index)?)?;
        }
    }
    Ok(output.map(ZipWriter::finish).transpose()?)
}

// A workbook commonly has a default SpreadsheetML namespace and unrelated
// prefixes (e.g. xmlns:r). That alone does not require parsing and rewriting
// each worksheet. Scan in bounded chunks, retaining partial URIs across reads.
// Anything other than an unambiguous default binding goes to the XML parser.
fn needs_xml_check(input: &mut impl Read, buffer: &mut [u8]) -> Result<bool> {
    let finder = memchr::memmem::Finder::new(MAIN);
    let mut carry = 0;
    loop {
        let size = input.read(&mut buffer[carry..])?;
        if size == 0 {
            return Ok(false);
        }
        let end = carry + size;
        for start in finder.find_iter(&buffer[..end]) {
            let prefix = &buffer[..start];
            let default = prefix
                .strip_suffix(b"\"")
                .or_else(|| prefix.strip_suffix(b"'"))
                .and_then(|s| s.trim_ascii_end().strip_suffix(b"="))
                .and_then(|s| s.trim_ascii_end().strip_suffix(b"xmlns"))
                .and_then(|s| s.last())
                .is_some_and(u8::is_ascii_whitespace);
            if !default {
                return Ok(true);
            }
        }
        carry = end.min(MAIN.len() - 1);
        buffer.copy_within(end - carry..end, 0);
    }
}

fn normalize(data: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut reader = NsReader::from_reader(data);
    let mut writer = Writer::new(Vec::with_capacity(data.len()));
    let mut stack: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let mut changed = false;
    loop {
        let (namespace, event) = reader.read_resolved_event()?;
        match event {
            Event::Start(ref element) | Event::Empty(ref element) => {
                let uri = match namespace {
                    ResolveResult::Bound(uri) => uri.as_ref().to_vec(),
                    ResolveResult::Unbound => Vec::new(),
                    ResolveResult::Unknown(prefix) => bail!(
                        "未声明的 XML 命名空间前缀：{}",
                        String::from_utf8_lossy(&prefix)
                    ),
                };
                let original = element.name();
                let name = if uri == MAIN {
                    element.local_name().as_ref().to_vec()
                } else {
                    original.as_ref().to_vec()
                };
                changed |= name != original.as_ref();
                let mut default = stack.last().map_or_else(Vec::new, |(_, ns)| ns.clone());
                for attribute in element.attributes() {
                    let attribute = attribute?;
                    if attribute.key.as_ref() == b"xmlns" {
                        default = attribute.value.into_owned();
                    }
                }
                // Removing a prefix changes how descendants inherit the default
                // namespace. Restore foreign/empty defaults at their boundaries.
                let override_default = !name.contains(&b':') && default != uri;
                if override_default {
                    default = uri;
                }
                let mut adapted = BytesStart::new(std::str::from_utf8(&name)?);
                for attribute in element.attributes() {
                    let attribute = attribute?;
                    if !override_default || attribute.key.as_ref() != b"xmlns" {
                        adapted.push_attribute(attribute);
                    }
                }
                if override_default {
                    adapted.push_attribute(Attribute {
                        key: QName(b"xmlns"),
                        value: Cow::Borrowed(&default),
                    });
                }
                if matches!(event, Event::Start(_)) {
                    writer.write_event(Event::Start(adapted))?;
                    stack.push((name, default));
                } else {
                    writer.write_event(Event::Empty(adapted))?;
                }
            }
            Event::End(_) => {
                let (name, _) = stack.pop().context("XML 结束标签没有开始标签")?;
                writer.write_event(Event::End(BytesEnd::new(std::str::from_utf8(&name)?)))?;
            }
            Event::Eof => {
                if !stack.is_empty() {
                    bail!("XML 包含未关闭的标签");
                }
                break;
            }
            other => writer.write_event(other)?,
        }
    }
    Ok(changed.then(|| writer.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elements(data: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut reader = NsReader::from_reader(data);
        let mut result = Vec::new();
        loop {
            match reader.read_resolved_event().unwrap() {
                (ns, Event::Start(e) | Event::Empty(e)) => {
                    let uri = match ns {
                        ResolveResult::Bound(ns) => ns.as_ref().to_vec(),
                        ResolveResult::Unbound => Vec::new(),
                        _ => panic!("unresolved namespace"),
                    };
                    result.push((uri, e.local_name().as_ref().to_vec()));
                }
                (_, Event::Eof) => break,
                _ => (),
            }
        }
        result
    }

    #[test]
    fn scans_default_and_nested_prefixed_bindings_across_chunk_boundaries() {
        let uri = std::str::from_utf8(MAIN).unwrap();
        let ordinary = format!(r#"<worksheet xmlns:r="urn:r" xmlns = '{uri}'><row/></worksheet>"#);
        assert!(!needs_xml_check(&mut ordinary.as_bytes(), &mut [0; 256]).unwrap());
        for padding in 0..=128 {
            let xml = format!(
                r#"<worksheet xmlns="{uri}">{}<a:row xmlns:a = "{uri}"/></worksheet>"#,
                " ".repeat(padding)
            );
            assert!(
                needs_xml_check(&mut xml.as_bytes(), &mut [0; 128]).unwrap(),
                "padding {padding}"
            );
        }
    }

    #[test]
    fn resolves_aliases_and_preserves_rebound_and_foreign_namespaces() {
        for prefix in ["x", "spreadsheet", "工作表"] {
            let source = format!(
                r#"<?xml version="1.0"?><{prefix}:worksheet xmlns:{prefix}="{}" xmlns="urn:foreign" xmlns:r="urn:relations"><{prefix}:sheetData><{prefix}:row r:id="x:sheet"><{prefix}:c><{prefix}:f><![CDATA[IF(A1="x:sheet",1,0)]]></{prefix}:f><{prefix}:v>&lt;x:row&gt;&amp;</{prefix}:v></{prefix}:c><plain/><{prefix}:c xmlns:{prefix}="urn:rebound"/><inner xmlns=""><empty/></inner></{prefix}:row></{prefix}:sheetData><!-- x:worksheet --></{prefix}:worksheet>"#,
                std::str::from_utf8(MAIN).unwrap()
            );
            let result = normalize(source.as_bytes()).unwrap().unwrap();
            assert_eq!(elements(source.as_bytes()), elements(&result));
            let result = String::from_utf8(result).unwrap();
            assert!(result.contains("r:id=\"x:sheet\""));
            assert!(result.contains("<![CDATA[IF(A1=\"x:sheet\",1,0)]]>"));
            assert!(result.contains("&lt;x:row&gt;&amp;"));
            assert!(result.contains("<!-- x:worksheet -->"));
        }
    }

    #[test]
    fn unchanged_xml_and_invalid_xml_are_not_silently_rewritten() {
        let ordinary = format!(
            r#"<worksheet xmlns="{}" xmlns:r="urn:r"><c>xmlns:x=&quot;x:sheet&quot;</c></worksheet>"#,
            std::str::from_utf8(MAIN).unwrap()
        );
        assert!(normalize(ordinary.as_bytes()).unwrap().is_none());
        let invalid = format!(
            r#"<x:worksheet xmlns:x="{}"><missing:c/></x:worksheet>"#,
            std::str::from_utf8(MAIN).unwrap()
        );
        assert!(normalize(invalid.as_bytes()).is_err());
    }
}
