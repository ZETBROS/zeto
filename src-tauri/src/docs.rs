use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn sanitize_slug(title: &str) -> String {
    let slug: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "document".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn excel_col_name(mut idx: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'A' + (idx % 26) as u8) as char);
        if idx < 26 {
            break;
        }
        idx = idx / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

fn split_csv_row(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && cur.trim().is_empty() {
            cur.clear();
            in_quotes = true;
        } else if c == ',' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn build_pdf_bytes(title: &str, content: &str) -> Vec<u8> {
    let mut lines: Vec<String> = vec![title.to_string(), String::new()];
    for raw in content.lines() {
        let mut cur = raw.trim_end().to_string();
        while cur.chars().count() > 86 {
            let chunk: String = cur.chars().take(86).collect();
            lines.push(chunk);
            cur = cur.chars().skip(86).collect();
        }
        lines.push(cur);
    }

    const LINES_PER_PAGE: usize = 46;
    let chunks: Vec<&[String]> = if lines.is_empty() {
        vec![&[][..]]
    } else {
        lines.chunks(LINES_PER_PAGE).collect()
    };
    let page_count = chunks.len();
    let font_obj_id = 3 + page_count * 2;
    let mut objs = Vec::with_capacity(font_obj_id);
    objs.push("1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n".to_string());
    let kids = (0..page_count)
        .map(|p| format!("{} 0 R", 3 + p * 2))
        .collect::<Vec<_>>()
        .join(" ");
    objs.push(format!(
        "2 0 obj << /Type /Pages /Kids [{kids}] /Count {page_count} >> endobj\n"
    ));

    for (p_idx, chunk) in chunks.iter().enumerate() {
        let page_id = 3 + p_idx * 2;
        let content_id = page_id + 1;
        let mut stream = String::from("BT\n/F1 11 Tf\n54 740 Td\n15 TL\n");
        for (l_idx, line) in chunk.iter().enumerate() {
            let safe = line
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)");
            if p_idx == 0 && l_idx == 0 {
                stream.push_str(&format!("/F1 16 Tf ({safe}) Tj T*\n/F1 11 Tf\n"));
            } else {
                stream.push_str(&format!("({safe}) Tj T*\n"));
            }
        }
        stream.push_str("ET\n");
        objs.push(format!(
            "{page_id} 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {content_id} 0 R /Resources << /Font << /F1 {font_obj_id} 0 R >> >> >> endobj\n"
        ));
        objs.push(format!(
            "{content_id} 0 obj << /Length {} >> stream\n{}endstream endobj\n",
            stream.len(),
            stream
        ));
    }
    objs.push(format!(
        "{font_obj_id} 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> endobj\n"
    ));

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = vec![0usize];
    for o in &objs {
        offsets.push(pdf.len());
        pdf.extend_from_slice(o.as_bytes());
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

fn build_zip(entries: Vec<(&str, String)>) -> Result<Vec<u8>, String> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            zip.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

fn build_docx_bytes(title: &str, content: &str) -> Result<Vec<u8>, String> {
    let mut paras = format!(
        "<w:p><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>{}</w:t></w:r></w:p>",
        xml_escape(title)
    );
    for line in content.lines() {
        paras.push_str(&format!(
            "<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            xml_escape(line)
        ));
    }
    let doc_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
        <w:body>{paras}<w:sectPr/></w:body></w:document>"
    );
    build_zip(vec![
        (
            "[Content_Types].xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
            <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
            <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
            <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
            <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
            </Types>".to_string(),
        ),
        (
            "_rels/.rels",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
            <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
            <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
            </Relationships>".to_string(),
        ),
        ("word/document.xml", doc_xml),
    ])
}

fn build_xlsx_bytes(title: &str, content: &str) -> Result<Vec<u8>, String> {
    let mut rows_xml = String::new();
    for (r_idx, line) in content.lines().enumerate() {
        let row_num = r_idx + 1;
        rows_xml.push_str(&format!("<row r=\"{row_num}\">"));
        for (c_idx, cell) in split_csv_row(line).into_iter().enumerate() {
            let col = excel_col_name(c_idx);
            rows_xml.push_str(&format!(
                "<c r=\"{col}{row_num}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                xml_escape(&cell)
            ));
        }
        rows_xml.push_str("</row>");
    }
    let sheet_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
        <sheetData>{rows_xml}</sheetData></worksheet>"
    );
    let wb_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
        <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
        <sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        xml_escape(&title.chars().take(28).collect::<String>())
    );
    build_zip(vec![
        (
            "[Content_Types].xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
            <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
            <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
            <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
            <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
            <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
            </Types>".to_string(),
        ),
        (
            "_rels/.rels",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
            <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
            <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
            </Relationships>".to_string(),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
            <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
            <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
            </Relationships>".to_string(),
        ),
        ("xl/workbook.xml", wb_xml),
        ("xl/worksheets/sheet1.xml", sheet_xml),
    ])
}

fn build_orkas_motion_html(title: &str, subtitle: &str) -> String {
    let safe_title = xml_escape(title);
    let safe_sub = xml_escape(subtitle);
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"/>\
        <title>{safe_title} — Orkas Motions</title>\
        <style>body{{margin:0;background:#141416;color:#eef4f6;font-family:'Segoe UI Variable Text','Segoe UI',sans-serif;display:flex;flex-direction:column;height:100vh}}\
        header{{padding:12px 18px;border-bottom:1px solid #2b2b30;display:flex;justify-content:space-between;align-items:center}}\
        canvas{{flex:1;width:100%;display:block}}</style></head><body>\
        <header><strong>{safe_title}</strong><span style=\"color:#9aa7b0;font-size:12px\">Orkas Motions · {safe_sub}</span></header>\
        <canvas id=\"c\"></canvas><script>\
        const c=document.getElementById('c'),x=c.getContext('2d');let t=0;\
        function r(){{c.width=c.clientWidth*devicePixelRatio;c.height=c.clientHeight*devicePixelRatio;}}\
        addEventListener('resize',r);r();\
        function draw(){{t+=0.016;const w=c.width,h=c.height;x.fillStyle='#141416';x.fillRect(0,0,w,h);\
        for(let i=0;i<7;i++){{const a=t*1.1+i*0.9;const px=w/2+Math.cos(a)*w*0.22;const py=h/2+Math.sin(a*1.3)*h*0.2;\
        x.beginPath();x.arc(px,py,18+Math.sin(t*2+i)*6,0,Math.PI*2);x.fillStyle=i%2?'#22c5d4':'#e07c42';x.globalAlpha=0.82;x.fill();}}\
        x.globalAlpha=1;requestAnimationFrame(draw);}}draw();</script></body></html>"
    )
}

pub fn generate_document(artifacts_dir: &Path, kind: &str, title: &str, content: &str) -> Result<Value, String> {
    let _ = fs::create_dir_all(artifacts_dir);
    let slug = sanitize_slug(title);
    let ts = chrono::Utc::now().timestamp_millis();
    let (ext, bytes): (&str, Vec<u8>) = match kind.to_lowercase().as_str() {
        "pdf" => ("pdf", build_pdf_bytes(title, content)),
        "docx" | "word" => ("docx", build_docx_bytes(title, content)?),
        "xlsx" | "excel" => ("xlsx", build_xlsx_bytes(title, content)?),
        "csv" => ("csv", format!("\u{FEFF}{content}").into_bytes()),
        "orkas" | "motion" | "animation" | "html" => {
            ("html", build_orkas_motion_html(title, content).into_bytes())
        }
        _ => ("md", format!("# {title}\n\n{content}\n").into_bytes()),
    };

    let filename = format!("{slug}-{ts}.{ext}");
    let full_path = artifacts_dir.join(&filename);
    fs::write(&full_path, &bytes).map_err(|e| format!("Failed writing artifact: {e}"))?;

    let download_url = format!("/api/docs/{filename}");
    let doc_id = format!("doc-{ts}");
    let file_path = full_path.to_string_lossy().to_string();
    let artifact = json!({
        "id": doc_id,
        "kind": kind,
        "title": title,
        "filename": filename,
        "filePath": file_path,
        "sizeBytes": bytes.len(),
        "downloadUrl": download_url,
        "url": download_url,
    });
    Ok(json!({
        "ok": true,
        "id": doc_id,
        "kind": kind,
        "title": title,
        "filename": filename,
        "filePath": file_path,
        "sizeBytes": bytes.len(),
        "downloadUrl": download_url,
        "artifact": artifact,
        "artifactBlock": ""
    }))
}
