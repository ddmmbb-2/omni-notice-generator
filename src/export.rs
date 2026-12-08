//! Minimal OOXML package. Only **bold** is interpreted, matching the original Python exporter.
use std::{io::{Cursor,Write},path::Path};
use zip::{write::FileOptions,ZipWriter};
fn xml(s:&str)->String {
    s.chars().filter(|&c| matches!(c,'\t'|'\n'|'\r') || (c>='\u{20}' && c!='\u{fffe}' && c!='\u{ffff}'))
        .map(|c|match c {'&'=>"&amp;".into(),'<'=>"&lt;".into(),'>'=>"&gt;".into(),'"'=>"&quot;".into(),_=>c.to_string()}).collect()
}
fn run(s:&str,bold:bool)->String {
    format!("<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>",if bold{"<w:rPr><w:b/></w:rPr>"}else{""},xml(s))
}
fn paragraph(mut s:&str)->String {
    let mut out=String::from("<w:p>");
    while let Some(a)=s.find("**") {
        let rest=&s[a+2..];
        let Some(b)=rest.find("**") else{break};
        out.push_str(&run(&s[..a],false));out.push_str(&run(&rest[..b],true));s=&rest[b+2..];
    }
    out.push_str(&run(s,false));out.push_str("</w:p>");out
}
fn package(text:&str)->Result<Vec<u8>,String> {
    let mut z=ZipWriter::new(Cursor::new(Vec::new()));
    let doc=format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#,text.split('\n').map(paragraph).collect::<String>());
    let entries=[
        ("[Content_Types].xml",r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#),
        ("_rels/.rels",r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
        ("word/document.xml",doc.as_str()),
    ];
    for (name,body) in entries {
        z.start_file(name,FileOptions::default().compression_method(zip::CompressionMethod::Deflated)).map_err(|e|e.to_string())?;
        z.write_all(body.as_bytes()).map_err(|e|e.to_string())?;
    }
    Ok(z.finish().map_err(|e|e.to_string())?.into_inner())
}
pub fn save(path:&Path,text:&str)->Result<(),String>{crate::data::write_atomic(path,&package(text)?)}
#[cfg(test)]
mod tests{
    use super::*;
    use std::io::Read;
    #[test]fn word_bold_and_escape(){
        let bytes=package("通知 **重要&事項**\n未配對 **").unwrap();
        let mut z=zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut s=String::new();z.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains("<w:b/>")&&s.contains("重要&amp;事項")&&s.contains("未配對 **"));
        assert_eq!(s.matches("<w:p>").count(),2);
    }
}
