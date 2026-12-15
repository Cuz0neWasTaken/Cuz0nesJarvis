//! 1:1 port of `actions/file_processor.py` covering all 11 file categories:
//! image, pdf, docx, text, csv/excel, json/xml, code, audio, video, archive, pptx, unknown.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use calamine::{open_workbook_auto, Reader};
use image::imageops::FilterType;
use image::ImageFormat;
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use serde_json::Value;

use crate::core::gemini_rest::{self, MODEL_FLASH};
use crate::core::paths::{configure_hidden, find_python, is_within_home};
use crate::ui::UiBridge;

fn detect_type(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tiff" | "svg" | "ico" => "image",
        "pdf" => "pdf",
        "docx" | "doc" => "docx",
        "txt" | "md" | "rst" | "log" => "text",
        "csv" | "tsv" => "csv",
        "xlsx" | "xls" | "ods" => "excel",
        "json" => "json",
        "xml" => "xml",
        "py" | "js" | "ts" | "jsx" | "tsx" | "html" | "css" | "java" | "c" | "cpp" | "cs"
        | "go" | "rs" | "rb" | "php" | "swift" | "kt" | "sh" | "bash" | "ps1" | "lua" | "r"
        | "m" | "sql" | "yaml" | "toml" => "code",
        "mp3" | "wav" | "ogg" | "m4a" | "aac" | "flac" | "wma" | "opus" => "audio",
        "mp4" | "avi" | "mov" | "mkv" | "wmv" | "flv" | "webm" | "m4v" | "3gp" => "video",
        "zip" | "rar" | "tar" | "gz" | "7z" | "bz2" | "xz" => "archive",
        "pptx" | "ppt" => "pptx",
        _ => "unknown",
    }
}

fn fmt_size(b: u64) -> String {
    if b < 1024 {
        format!("{b} B")
    } else if b < 1024 * 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else if b < 1024 * 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", b as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn out_path(src: &Path, suffix: &str, new_ext: Option<&str>) -> PathBuf {
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = new_ext
        .map(|e| {
            if e.starts_with('.') {
                e.to_string()
            } else {
                format!(".{e}")
            }
        })
        .unwrap_or_else(|| {
            src.extension()
                .and_then(|s| s.to_str())
                .map(|e| format!(".{e}"))
                .unwrap_or_default()
        });
    src.with_file_name(format!("{stem}_{suffix}{ext}"))
}

fn extract_xml_text(xml: &str, tag: &str) -> String {
    let mut reader = XmlReader::from_str(xml);
    let mut in_tag = false;
    let mut parts = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if name == tag || name.ends_with(&format!(":{tag}")) {
                    in_tag = true;
                }
            }
            Ok(Event::End(_)) => {
                in_tag = false;
            }
            Ok(Event::Text(e)) if in_tag => {
                if let Ok(t) = e.unescape() {
                    parts.push(t.to_string());
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    parts.join(" ")
}

fn read_docx_text(path: &Path) -> anyhow::Result<String> {
    let f = File::open(path)?;
    let mut archive = zip::ZipArchive::new(f)?;
    let mut doc = archive.by_name("word/document.xml")?;
    let mut xml = String::new();
    doc.read_to_string(&mut xml)?;
    Ok(extract_xml_text(&xml, "t"))
}

pub(crate) fn pptx_slide_number(name: &str) -> usize {
    name.rsplit('/')
        .next()
        .unwrap_or(name)
        .strip_prefix("slide")
        .and_then(|s| s.strip_suffix(".xml"))
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(usize::MAX)
}

pub(crate) fn csv_cell_matches(cell: &str, cond: &str, val: &str) -> bool {
    match cond {
        "contains" => cell.to_lowercase().contains(&val.to_lowercase()),
        "gt" => matches!(
            (cell.trim().parse::<f64>(), val.trim().parse::<f64>()),
            (Ok(a), Ok(b)) if a > b
        ),
        "lt" => matches!(
            (cell.trim().parse::<f64>(), val.trim().parse::<f64>()),
            (Ok(a), Ok(b)) if a < b
        ),
        _ => cell.eq_ignore_ascii_case(val),
    }
}

fn read_pptx_text(path: &Path) -> anyhow::Result<String> {
    let f = File::open(path)?;
    let mut archive = zip::ZipArchive::new(f)?;
    let mut slide_names: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            let n = archive.by_index(i).ok()?.name().to_string();
            if n.starts_with("ppt/slides/slide") && n.ends_with(".xml") {
                Some(n)
            } else {
                None
            }
        })
        .collect();
    slide_names.sort_by_key(|n| pptx_slide_number(n));
    let mut out = String::new();
    for (idx, name) in slide_names.iter().enumerate() {
        if let Ok(mut entry) = archive.by_name(name) {
            let mut xml = String::new();
            let _ = entry.read_to_string(&mut xml);
            let txt = extract_xml_text(&xml, "t");
            out.push_str(&format!("--- Slide {} ---\n{txt}\n\n", idx + 1));
        }
    }
    Ok(out)
}

fn read_pdf_text(path: &Path) -> anyhow::Result<(String, usize)> {
    let doc = lopdf::Document::load(path)?;
    let pages = doc.get_pages();
    let count = pages.len();
    let mut page_nums: Vec<u32> = pages.keys().copied().collect();
    page_nums.sort();
    let text = doc.extract_text(&page_nums).unwrap_or_default();
    let clipped: String = text.chars().take(50_000).collect();
    Ok((clipped, count))
}

pub async fn run(params: &Value, ui: &UiBridge) -> String {
    let raw_path = params
        .get("file_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| ui.current_file());

    let Some(fp) = raw_path else {
        return "No file path provided.".to_string();
    };
    let path = PathBuf::from(&fp);
    if !path.exists() {
        return format!("File not found: {fp}");
    }
    if !path.is_file() {
        return format!("Path is not a file: {fp}");
    }

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let ftype = detect_type(&ext);
    let action = params
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let instruction = params
        .get("instruction")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let save = params.get("save").and_then(|v| v.as_bool()).unwrap_or(true);
    let size_bytes = path.metadata().map(|m| m.len()).unwrap_or(0);

    ui.write_log(&format!(
        "[FileProcessor] {} | {} | action={}",
        ftype.to_uppercase(),
        path.file_name().and_then(|s| s.to_str()).unwrap_or(""),
        if action.is_empty() { "auto" } else { &action }
    ));

    match ftype {
        "image" => {
            let act = if action.is_empty() { "describe" } else { &action };
            match act {
                "info" => match image::open(&path) {
                    Ok(img) => format!(
                        "Image info: {}, {}x{}px, size: {}",
                        ext.to_uppercase(),
                        img.width(),
                        img.height(),
                        fmt_size(size_bytes)
                    ),
                    Err(e) => format!("Failed reading image: {e}"),
                },
                "resize" => match image::open(&path) {
                    Ok(img) => {
                        let (ow, oh) = (img.width(), img.height());
                        let (nw, nh) = if let Some(sc) = params.get("scale").and_then(|v| v.as_f64()) {
                            (((ow as f64) * sc).max(1.0) as u32, ((oh as f64) * sc).max(1.0) as u32)
                        } else {
                            let w = params.get("width").and_then(|v| v.as_u64()).map(|n| n as u32);
                            let h = params.get("height").and_then(|v| v.as_u64()).map(|n| n as u32);
                            match (w, h) {
                                (Some(ww), Some(hh)) => (ww, hh),
                                (Some(ww), None) => (ww, ((oh as f64) * (ww as f64 / ow.max(1) as f64)) as u32),
                                (None, Some(hh)) => (((ow as f64) * (hh as f64 / oh.max(1) as f64)) as u32, hh),
                                (None, None) => (ow / 2, oh / 2),
                            }
                        };
                        let resized = img.resize_exact(nw.max(1), nh.max(1), FilterType::Lanczos3);
                        let dest = out_path(&path, &format!("resized_{nw}x{nh}"), None);
                        match resized.save(&dest) {
                            Ok(()) => format!("Resized to {nw}x{nh}. Saved: {}", dest.display()),
                            Err(e) => format!("Resize save failed: {e}"),
                        }
                    }
                    Err(e) => format!("Failed opening image: {e}"),
                },
                "convert" => {
                    let fmt_str = params
                        .get("format")
                        .and_then(|v| v.as_str())
                        .unwrap_or("png")
                        .to_lowercase();
                    let dest = out_path(&path, "converted", Some(&fmt_str));
                    match image::open(&path) {
                        Ok(img) => {
                            let res = if matches!(fmt_str.as_str(), "jpg" | "jpeg") {
                                img.to_rgb8().save_with_format(&dest, ImageFormat::Jpeg)
                            } else {
                                img.save(&dest)
                            };
                            match res {
                                Ok(()) => format!("Converted to {fmt_str}. Saved: {}", dest.display()),
                                Err(e) => format!("Convert failed: {e}"),
                            }
                        }
                        Err(e) => format!("Failed opening image: {e}"),
                    }
                }
                "compress" => {
                    let q = params
                        .get("quality")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(70)
                        .clamp(1, 100) as u8;
                    let dest = out_path(&path, &format!("compressed_q{q}"), Some("jpg"));
                    match image::open(&path) {
                        Ok(img) => {
                            let rgb = img.to_rgb8();
                            if let Ok(mut f) = File::create(&dest) {
                                let mut enc =
                                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, q);
                                if enc.encode_image(&rgb).is_ok() {
                                    let after = dest.metadata().map(|m| m.len()).unwrap_or(0);
                                    return format!(
                                        "Compressed: {} → {}. Saved: {}",
                                        fmt_size(size_bytes),
                                        fmt_size(after),
                                        dest.file_name().and_then(|s| s.to_str()).unwrap_or("")
                                    );
                                }
                            }
                            "Image compression failed.".to_string()
                        }
                        Err(e) => format!("Failed opening image: {e}"),
                    }
                }
                _ => {
                    let prompt = if !instruction.is_empty() {
                        instruction
                    } else if act == "ocr" || act == "extract_text" {
                        "Extract all visible text from this image accurately.".into()
                    } else {
                        "Describe and analyze this image in detail.".into()
                    };
                    let bytes = fs::read(&path).unwrap_or_default();
                    let mime = match ext.as_str() {
                        "png" => "image/png",
                        "webp" => "image/webp",
                        "gif" => "image/gif",
                        _ => "image/jpeg",
                    };
                    match gemini_rest::generate_multimodal(MODEL_FLASH, &prompt, mime, &bytes).await {
                        Ok(res) => {
                            if res.len() > 500 && save {
                                let dest = out_path(&path, "result", Some("txt"));
                                let _ = fs::write(&dest, &res);
                                let prev: String = res.chars().take(300).collect();
                                format!("{prev}...\n\nFull result saved to: {}", dest.display())
                            } else {
                                res
                            }
                        }
                        Err(e) => format!("Image analysis failed: {e}"),
                    }
                }
            }
        }
        "pdf" => {
            let act = if action.is_empty() { "summarize" } else { &action };
            let (text, pages) = match read_pdf_text(&path) {
                Ok(v) => v,
                Err(e) => return format!("PDF read failed: {e}"),
            };
            match act {
                "info" => format!("PDF: {pages} pages, size: {}", fmt_size(size_bytes)),
                "extract_text" => {
                    let dest = out_path(&path, "text", Some("txt"));
                    let _ = fs::write(&dest, &text);
                    format!(
                        "Text extracted ({} chars). Saved: {}",
                        text.chars().count(),
                        dest.file_name().and_then(|s| s.to_str()).unwrap_or("")
                    )
                }
                _ => {
                    let prompt = if !instruction.is_empty() {
                        format!("{instruction}\n\n{text}")
                    } else {
                        format!("Task ({act}) on this PDF text:\n\n{text}")
                    };
                    match gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
                        Ok(res) => {
                            if res.len() > 600 && save {
                                let dest = out_path(&path, act, Some("txt"));
                                let _ = fs::write(&dest, &res);
                                let prev: String = res.chars().take(400).collect();
                                format!(
                                    "{prev}...\n\nFull result saved: {}",
                                    dest.file_name().and_then(|s| s.to_str()).unwrap_or("")
                                )
                            } else {
                                res
                            }
                        }
                        Err(e) => format!("PDF processing failed: {e}"),
                    }
                }
            }
        }
        "docx" | "text" => {
            let act = if action.is_empty() { "summarize" } else { &action };
            let content = if ftype == "docx" {
                read_docx_text(&path).unwrap_or_default()
            } else {
                fs::read(&path)
                    .map(|b| String::from_utf8_lossy(&b).to_string())
                    .unwrap_or_default()
            };
            if content.trim().is_empty() {
                return "File appears to be empty.".to_string();
            }
            match act {
                "word_count" => {
                    let words = content.split_whitespace().count();
                    let chars = content.chars().count();
                    let lines = content.lines().count();
                    format!("Word count: {words} words, {chars} characters, {lines} lines.")
                }
                "extract_text" => {
                    let dest = out_path(&path, "extracted", Some("txt"));
                    let _ = fs::write(&dest, &content);
                    format!(
                        "Extracted text saved: {}",
                        dest.file_name().and_then(|s| s.to_str()).unwrap_or("")
                    )
                }
                _ => {
                    let cut: String = content.chars().take(40_000).collect();
                    let prompt = if !instruction.is_empty() {
                        format!("{instruction}\n\n{cut}")
                    } else {
                        format!("Perform '{act}' on the following text:\n\n{cut}")
                    };
                    match gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
                        Ok(res) => {
                            if res.len() > 600 && save {
                                let dest = out_path(&path, act, Some("txt"));
                                let _ = fs::write(&dest, &res);
                                let prev: String = res.chars().take(400).collect();
                                format!(
                                    "{prev}...\n\nFull result saved: {}",
                                    dest.file_name().and_then(|s| s.to_str()).unwrap_or("")
                                )
                            } else {
                                res
                            }
                        }
                        Err(e) => format!("Document processing failed: {e}"),
                    }
                }
            }
        }
        "csv" | "excel" => {
            let act = if action.is_empty() { "analyze" } else { &action };
            let mut rows: Vec<Vec<String>> = Vec::new();
            if ftype == "excel" {
                if let Ok(mut wb) = open_workbook_auto(&path) {
                    if let Some(sheet_name) = wb.sheet_names().first().cloned() {
                        if let Ok(range) = wb.worksheet_range(&sheet_name) {
                            for r in range.rows() {
                                rows.push(r.iter().map(|c| c.to_string()).collect());
                            }
                        }
                    }
                }
            } else if let Ok(mut rdr) = csv::ReaderBuilder::new().has_headers(false).from_path(&path) {
                for r in rdr.records().flatten() {
                    rows.push(r.iter().map(String::from).collect());
                }
            }
            if rows.is_empty() {
                return "Spreadsheet appears to be empty.".to_string();
            }
            let headers = rows[0].clone();
            let data_rows = &rows[1..];
            match act {
                "info" => format!(
                    "Rows: {}, Columns: {}\nColumns: {}\nSize: {}",
                    data_rows.len(),
                    headers.len(),
                    headers.join(", "),
                    fmt_size(size_bytes)
                ),
                "to_json" | "convert" if params.get("format").and_then(|v| v.as_str()) == Some("json") || act == "to_json" => {
                    let objs: Vec<Value> = data_rows
                        .iter()
                        .map(|r| {
                            let mut m = serde_json::Map::new();
                            for (i, h) in headers.iter().enumerate() {
                                m.insert(
                                    h.clone(),
                                    Value::String(r.get(i).cloned().unwrap_or_default()),
                                );
                            }
                            Value::Object(m)
                        })
                        .collect();
                    let dest = out_path(&path, "converted", Some("json"));
                    let _ = fs::write(&dest, serde_json::to_string_pretty(&objs).unwrap_or_default());
                    format!("Converted to JSON. Saved: {}", dest.display())
                }
                "to_csv" | "convert" => {
                    let dest = out_path(&path, "converted", Some("csv"));
                    if let Ok(mut wtr) = csv::Writer::from_path(&dest) {
                        for r in &rows {
                            let _ = wtr.write_record(r);
                        }
                    }
                    format!("Converted to CSV. Saved: {}", dest.display())
                }
                "filter" => {
                    let col = params.get("column").and_then(|v| v.as_str()).unwrap_or("");
                    let val = params.get("value").and_then(|v| v.as_str()).unwrap_or("");
                    let cond = params
                        .get("condition")
                        .and_then(|v| v.as_str())
                        .unwrap_or("equals");
                    let col_idx = headers.iter().position(|h| h.eq_ignore_ascii_case(col)).unwrap_or(0);
                    let matched: Vec<&Vec<String>> = data_rows
                        .iter()
                        .filter(|r| {
                            let cell = r.get(col_idx).map(|s| s.as_str()).unwrap_or("");
                            csv_cell_matches(cell, cond, val)
                        })
                        .collect();
                    let dest = out_path(&path, "filtered", Some("csv"));
                    if let Ok(mut wtr) = csv::Writer::from_path(&dest) {
                        let _ = wtr.write_record(&headers);
                        for r in &matched {
                            let _ = wtr.write_record(*r);
                        }
                    }
                    format!(
                        "Filtered: {} rows match. Saved: {}",
                        matched.len(),
                        dest.file_name().and_then(|s| s.to_str()).unwrap_or("")
                    )
                }
                _ => {
                    let preview: String = rows
                        .iter()
                        .take(50)
                        .map(|r| r.join(", "))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let prompt = format!(
                        "Analyze this tabular data (action: {act}, instruction: {instruction}):\n\n{preview}"
                    );
                    gemini_rest::generate_text(MODEL_FLASH, &prompt, None)
                        .await
                        .unwrap_or_else(|e| format!("Tabular analysis failed: {e}"))
                }
            }
        }
        "json" | "xml" => {
            let act = if action.is_empty() { "analyze" } else { &action };
            let raw = fs::read_to_string(&path).unwrap_or_default();
            match act {
                "validate" => match serde_json::from_str::<Value>(&raw) {
                    Ok(v) => {
                        let kind = if v.is_array() {
                            "array"
                        } else if v.is_object() {
                            "object"
                        } else {
                            "value"
                        };
                        format!("Valid JSON. Type: {kind}, size: {}", fmt_size(size_bytes))
                    }
                    Err(e) => format!("Invalid JSON: {e}"),
                },
                "format" => match serde_json::from_str::<Value>(&raw) {
                    Ok(v) => {
                        let dest = out_path(&path, "formatted", Some("json"));
                        let _ = fs::write(&dest, serde_json::to_string_pretty(&v).unwrap_or_default());
                        format!("Formatted JSON saved: {}", dest.display())
                    }
                    Err(e) => format!("Invalid JSON: {e}"),
                },
                _ => {
                    let prev: String = raw.chars().take(8000).collect();
                    let prompt = format!("Analyze this {ftype} file ({act} {instruction}):\n\n{prev}");
                    gemini_rest::generate_text(MODEL_FLASH, &prompt, None)
                        .await
                        .unwrap_or_else(|e| format!("JSON/XML analysis failed: {e}"))
                }
            }
        }
        "code" => {
            let act = if action.is_empty() { "explain" } else { &action };
            let content = fs::read_to_string(&path).unwrap_or_default();
            match act {
                "info" => format!(
                    "Code file: {} lines, {} words, {}",
                    content.lines().count(),
                    content.split_whitespace().count(),
                    fmt_size(size_bytes)
                ),
                "run" => {
                    if ext != "py" {
                        return format!("Direct execution not supported for .{ext} files.");
                    }
                    let Some(py) = find_python() else {
                        return "Python is not installed on this PC.".to_string();
                    };
                    let mut cmd = Command::new(py);
                    configure_hidden(&mut cmd);
                    match cmd.arg(&path).output() {
                        Ok(o) => {
                            let s = String::from_utf8_lossy(&o.stdout);
                            let e = String::from_utf8_lossy(&o.stderr);
                            let combined = if !s.trim().is_empty() { s } else { e };
                            if combined.trim().is_empty() {
                                "No output.".to_string()
                            } else {
                                combined.chars().take(2000).collect()
                            }
                        }
                        Err(e) => format!("Execution failed: {e}"),
                    }
                }
                _ => {
                    let cut: String = content.chars().take(30_000).collect();
                    let prompt = format!(
                        "Task: {act} {instruction}\nFile ({ext}):\n```{ext}\n{cut}\n```"
                    );
                    match gemini_rest::generate_text(MODEL_FLASH, &prompt, None).await {
                        Ok(res) => {
                            if matches!(act, "fix" | "optimize" | "document") && save {
                                let dest = out_path(&path, act, None);
                                let code_clean = gemini_rest::strip_code_fences(&res);
                                let _ = fs::write(&dest, &code_clean);
                                format!("Saved {act} code to: {}", dest.display())
                            } else {
                                res
                            }
                        }
                        Err(e) => format!("Code analysis failed: {e}"),
                    }
                }
            }
        }
        "audio" => {
            let act = if action.is_empty() { "transcribe" } else { &action };
            match act {
                "transcribe" => {
                    let bytes = fs::read(&path).unwrap_or_default();
                    let mime = match ext.as_str() {
                        "wav" => "audio/wav",
                        "ogg" => "audio/ogg",
                        "flac" => "audio/flac",
                        "m4a" => "audio/mp4",
                        "aac" => "audio/aac",
                        _ => "audio/mp3",
                    };
                    match gemini_rest::generate_multimodal(
                        MODEL_FLASH,
                        "Transcribe this audio accurately.",
                        mime,
                        &bytes,
                    )
                    .await
                    {
                        Ok(res) => {
                            if save {
                                let dest = out_path(&path, "transcript", Some("txt"));
                                let _ = fs::write(&dest, &res);
                                let prev: String = res.chars().take(300).collect();
                                format!(
                                    "Transcription saved: {}\n\nPreview: {prev}",
                                    dest.file_name().and_then(|s| s.to_str()).unwrap_or("")
                                )
                            } else {
                                res
                            }
                        }
                        Err(e) => format!("Transcription failed: {e}"),
                    }
                }
                "convert" => {
                    let fmt = params.get("format").and_then(|v| v.as_str()).unwrap_or("mp3");
                    let dest = out_path(&path, "converted", Some(fmt));
                    let mut cmd = Command::new("ffmpeg");
                    configure_hidden(&mut cmd);
                    match cmd
                        .args(["-y", "-i", path.to_str().unwrap_or(""), dest.to_str().unwrap_or("")])
                        .output()
                    {
                        Ok(o) if o.status.success() => format!("Converted audio: {}", dest.display()),
                        _ => "Audio conversion requires ffmpeg on PATH.".to_string(),
                    }
                }
                _ => format!("Audio file: {} ({})", path.display(), fmt_size(size_bytes)),
            }
        }
        "video" => {
            let act = if action.is_empty() { "info" } else { &action };
            match act {
                "extract_audio" => {
                    let dest = out_path(&path, "audio", Some("mp3"));
                    let mut cmd = Command::new("ffmpeg");
                    configure_hidden(&mut cmd);
                    match cmd
                        .args([
                            "-y",
                            "-i",
                            path.to_str().unwrap_or(""),
                            "-q:a",
                            "0",
                            "-map",
                            "a",
                            dest.to_str().unwrap_or(""),
                        ])
                        .output()
                    {
                        Ok(o) if o.status.success() => format!("Extracted audio: {}", dest.display()),
                        _ => "Video audio extraction requires ffmpeg.".to_string(),
                    }
                }
                "extract_frame" => {
                    let ts = params
                        .get("timestamp")
                        .and_then(|v| v.as_str())
                        .unwrap_or("00:00:01");
                    let dest = out_path(&path, &format!("frame_{}", ts.replace(':', "")), Some("jpg"));
                    let mut cmd = Command::new("ffmpeg");
                    configure_hidden(&mut cmd);
                    match cmd
                        .args([
                            "-y",
                            "-i",
                            path.to_str().unwrap_or(""),
                            "-ss",
                            ts,
                            "-vframes",
                            "1",
                            dest.to_str().unwrap_or(""),
                        ])
                        .output()
                    {
                        Ok(o) if o.status.success() => format!("Frame saved: {}", dest.display()),
                        _ => "Frame extraction requires ffmpeg.".to_string(),
                    }
                }
                _ => format!("Video file: {} ({})", path.display(), fmt_size(size_bytes)),
            }
        }
        "archive" => {
            let act = if action.is_empty() { "list" } else { &action };
            if ext != "zip" {
                return format!("Archive .{ext} inspection currently supports .zip natively.");
            }
            let Ok(f) = File::open(&path) else {
                return "Could not open archive.".to_string();
            };
            let Ok(mut arc) = zip::ZipArchive::new(f) else {
                return "Invalid ZIP archive.".to_string();
            };
            match act {
                "list" => {
                    let total = arc.len();
                    let names: Vec<String> = (0..total.min(30))
                        .filter_map(|i| arc.by_index(i).ok().map(|e| e.name().to_string()))
                        .collect();
                    let mut out = names.join("\n");
                    if total > 30 {
                        out.push_str(&format!("\n... and {} more", total - 30));
                    }
                    out
                }
                "extract" => {
                    let dest = params
                        .get("destination")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(PathBuf::from)
                        .unwrap_or_else(|| {
                            path.with_file_name(
                                path.file_stem().and_then(|s| s.to_str()).unwrap_or("extracted"),
                            )
                        });
                    if !is_within_home(&dest) {
                        return format!("Access denied (destination outside home): {}", dest.display());
                    }
                    let _ = fs::create_dir_all(&dest);
                    match arc.extract(&dest) {
                        Ok(()) => format!("Extracted to: {}", dest.display()),
                        Err(e) => format!("Extraction failed: {e}"),
                    }
                }
                _ => format!("Unknown archive action: '{act}'. Try: list, extract"),
            }
        }
        "pptx" => {
            let act = if action.is_empty() { "summarize" } else { &action };
            let text = match read_pptx_text(&path) {
                Ok(t) => t,
                Err(e) => return format!("PPTX read failed: {e}"),
            };
            match act {
                "extract_text" => {
                    let dest = out_path(&path, "text", Some("txt"));
                    let _ = fs::write(&dest, &text);
                    format!("PPTX text saved: {}", dest.display())
                }
                _ => {
                    let cut: String = text.chars().take(30_000).collect();
                    gemini_rest::generate_text(
                        MODEL_FLASH,
                        &format!("Task ({act}) on this presentation:\n\n{cut}"),
                        None,
                    )
                    .await
                    .unwrap_or_else(|e| format!("PPTX analysis failed: {e}"))
                }
            }
        }
        _ => {
            let raw = fs::read(&path)
                .map(|b| String::from_utf8_lossy(&b).chars().take(10_000).collect::<String>())
                .unwrap_or_default();
            let prompt = format!(
                "{}\n\n{raw}",
                if !instruction.is_empty() {
                    instruction
                } else {
                    "Describe what this file contains and what can be done with it.".into()
                }
            );
            gemini_rest::generate_text(MODEL_FLASH, &prompt, None)
                .await
                .unwrap_or_else(|e| format!("File analysis failed: {e}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pptx_numeric_slide_order_and_csv_numeric_filter() {
        assert!(pptx_slide_number("ppt/slides/slide2.xml") < pptx_slide_number("ppt/slides/slide10.xml"));
        assert!(!csv_cell_matches("not_a_number", "lt", "10"));
        assert!(!csv_cell_matches("not_a_number", "gt", "10"));
        assert!(csv_cell_matches("5.5", "lt", "10"));
        assert!(csv_cell_matches("12", "gt", "10"));
    }
}
