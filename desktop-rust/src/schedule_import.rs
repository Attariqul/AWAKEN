use crate::models::ScheduleItemInput;
use calamine::{open_workbook_auto, Data, Reader};
use std::path::Path;

pub fn import_schedule_from_file(path: &Path) -> Result<Vec<ScheduleItemInput>, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext == "csv" {
        import_csv(path)
    } else if ext == "xlsx" || ext == "xls" || ext == "ods" {
        import_excel(path)
    } else {
        Err("Format file harus .xlsx, .xls, atau .csv".into())
    }
}

pub(crate) fn parse_csv_str(content: &str) -> Vec<ScheduleItemInput> {
    let cleaned = content.strip_prefix('\u{feff}').unwrap_or(content);
    let delimiter = if cleaned.lines().next().unwrap_or("").contains(';') {
        b';'
    } else {
        b','
    };
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(cleaned.as_bytes());
    let mut rows = Vec::new();
    for rec in rdr.records().flatten() {
        rows.push(rec.iter().map(|s| s.trim().to_string()).collect::<Vec<_>>());
    }
    parse_rows(&rows)
}

fn import_csv(path: &Path) -> Result<Vec<ScheduleItemInput>, String> {
    let content = std::fs::read_to_string(path).map_err(|e| format!("Gagal membaca CSV: {e}"))?;
    Ok(parse_csv_str(&content))
}

fn import_excel(path: &Path) -> Result<Vec<ScheduleItemInput>, String> {
    let mut workbook = open_workbook_auto(path).map_err(|e| format!("Gagal membuka Excel: {e}"))?;
    let mut out = Vec::new();
    for sheet_name in workbook.sheet_names().to_vec() {
        if let Ok(range) = workbook.worksheet_range(&sheet_name) {
            let rows: Vec<Vec<String>> = range
                .rows()
                .map(|r| r.iter().map(cell_to_string).collect())
                .collect();
            out.extend(parse_rows(&rows));
        }
    }
    Ok(out)
}

pub(crate) fn excel_fraction_to_hhmm(day_fraction: f64) -> String {
    let frac = day_fraction.rem_euclid(1.0);
    let total_min = ((frac * 1440.0).round() as u32) % 1440;
    format!("{:02}:{:02}", total_min / 60, total_min % 60)
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if *f > 0.0 && *f < 1.0 {
                excel_fraction_to_hhmm(*f)
            } else if f.fract() == 0.0 {
                format!("{}", *f as i64)
            } else {
                f.to_string()
            }
        }
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => {
            let v = dt.as_f64();
            if v >= 0.0 && (v < 1.0 || v.fract() > 1e-6) {
                excel_fraction_to_hhmm(v)
            } else {
                dt.to_string()
            }
        }
        _ => cell.to_string().trim().to_string(),
    }
}

fn parse_rows(rows: &[Vec<String>]) -> Vec<ScheduleItemInput> {
    if rows.is_empty() {
        return Vec::new();
    }

    // Detect weekly matrix header (contains day names across columns)
    for (r_idx, row) in rows.iter().enumerate().take(6) {
        let mut day_cols: Vec<(usize, i64)> = Vec::new();
        for (c_idx, cell) in row.iter().enumerate() {
            if let Some(day) = parse_day_of_week(cell) {
                day_cols.push((c_idx, day));
            }
        }
        if day_cols.len() >= 3 {
            return parse_matrix_rows(&rows[r_idx + 1..], &day_cols);
        }
    }

    // Standard tabular format: Title, Day, Start, End, Category, Location
    let mut items = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        if row.len() < 3 {
            continue;
        }
        let lower_first = row[0].to_lowercase();
        if idx == 0 && (lower_first.contains("judul") || lower_first.contains("mata") || lower_first.contains("title") || lower_first.contains("hari")) {
            continue;
        }
        if let Some(day) = parse_day_of_week(&row[1]) {
            if let Some(start) = normalize_hhmm(&row[2]) {
                let end = row.get(3).and_then(|s| normalize_hhmm(s)).unwrap_or_default();
                items.push(ScheduleItemInput {
                    title: row[0].clone(),
                    day_of_week: day,
                    start_time: start,
                    end_time: end,
                    category: row.get(4).cloned().unwrap_or_else(|| "Kuliah".into()),
                    location: row.get(5).cloned().unwrap_or_default(),
                    note: row.get(6).cloned().unwrap_or_default(),
                    source: "excel".into(),
                    linked_alarm_id: None,
                });
            }
        } else if let Some(day) = parse_day_of_week(&row[0]) {
            if let Some(start) = normalize_hhmm(&row[1]) {
                items.push(ScheduleItemInput {
                    title: row[2].clone(),
                    day_of_week: day,
                    start_time: start,
                    end_time: row.get(3).and_then(|s| normalize_hhmm(s)).unwrap_or_default(),
                    category: row.get(4).cloned().unwrap_or_else(|| "Kuliah".into()),
                    location: row.get(5).cloned().unwrap_or_default(),
                    note: String::new(),
                    source: "excel".into(),
                    linked_alarm_id: None,
                });
            }
        }
    }
    items
}

fn parse_matrix_rows(rows: &[Vec<String>], day_cols: &[(usize, i64)]) -> Vec<ScheduleItemInput> {
    let mut items = Vec::new();
    for row in rows {
        let time_hint = row.first().map(String::as_str).unwrap_or("");
        let (row_start, row_end) = parse_time_range(time_hint);
        for &(col_idx, day) in day_cols {
            let cell = row.get(col_idx).map(String::as_str).unwrap_or("").trim();
            if cell.is_empty() || cell == "-" {
                continue;
            }
            for block in cell.lines().map(str::trim).filter(|l| !l.is_empty()) {
                let (cell_start, cell_end) = parse_time_range(block);
                let start = cell_start.or_else(|| row_start.clone());
                let Some(start_hhmm) = start else { continue; };
                let end_hhmm = cell_end.or_else(|| row_end.clone()).unwrap_or_default();
                items.push(ScheduleItemInput {
                    title: block.to_string(),
                    day_of_week: day,
                    start_time: start_hhmm,
                    end_time: end_hhmm,
                    category: "Jadwal".into(),
                    location: String::new(),
                    note: String::new(),
                    source: "excel".into(),
                    linked_alarm_id: None,
                });
            }
        }
    }
    items
}

fn parse_day_of_week(raw: &str) -> Option<i64> {
    let s = raw.trim().to_lowercase();
    if s.contains("senin") || s == "sen" || s.contains("monday") || s == "mon" || s == "1" {
        Some(1)
    } else if s.contains("selasa") || s == "sel" || s.contains("tuesday") || s == "tue" || s == "2" {
        Some(2)
    } else if s.contains("rabu") || s == "rab" || s.contains("wednesday") || s == "wed" || s == "3" {
        Some(3)
    } else if s.contains("kamis") || s == "kam" || s.contains("thursday") || s == "thu" || s == "4" {
        Some(4)
    } else if s.contains("jumat") || s.contains("jum'at") || s == "jum" || s.contains("friday") || s == "fri" || s == "5" {
        Some(5)
    } else if s.contains("sabtu") || s == "sab" || s.contains("saturday") || s == "sat" || s == "6" {
        Some(6)
    } else if s.contains("minggu") || s.contains("ahad") || s == "min" || s.contains("sunday") || s == "sun" || s == "7" {
        Some(7)
    } else {
        None
    }
}

/// Extracts all valid `\b([01]?\d|2[0-3])[:.]([0-5]\d)\b` tokens in order without regex crate.
pub(crate) fn extract_hhmm_tokens(raw: &str) -> Vec<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // Word boundary before hour
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        // Try 2-digit hour then 1-digit hour
        let mut matched_end: Option<usize> = None;
        for h_len in [2usize, 1usize] {
            if i + h_len + 3 > bytes.len() {
                continue;
            }
            if !bytes[i..i + h_len].iter().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let sep = bytes[i + h_len];
            if sep != b':' && sep != b'.' {
                continue;
            }
            let m_start = i + h_len + 1;
            if m_start + 2 > bytes.len()
                || !bytes[m_start].is_ascii_digit()
                || !bytes[m_start + 1].is_ascii_digit()
            {
                continue;
            }
            // Word boundary after minute
            if m_start + 2 < bytes.len() && bytes[m_start + 2].is_ascii_alphanumeric() {
                continue;
            }
            let h = std::str::from_utf8(&bytes[i..i + h_len])
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(99);
            let m = std::str::from_utf8(&bytes[m_start..m_start + 2])
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(99);
            if h < 24 && m < 60 {
                out.push(format!("{h:02}:{m:02}"));
                matched_end = Some(m_start + 2);
                break;
            }
        }
        if let Some(end) = matched_end {
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

pub(crate) fn normalize_hhmm(raw: &str) -> Option<String> {
    extract_hhmm_tokens(raw).into_iter().next()
}

pub(crate) fn parse_time_range(raw: &str) -> (Option<String>, Option<String>) {
    let tokens = extract_hhmm_tokens(raw);
    let s = tokens.first().cloned();
    let e = tokens.get(1).cloned();
    (s, e)
}
