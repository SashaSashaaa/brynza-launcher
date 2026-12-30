use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogLine {
    pub level: String,
    pub source: String,
    pub text: String,
}

const MAX_EVENT: usize = 1024 * 1024;

/// Гра з конфігурацією Mojang пише журнал у XML (log4j). Перетворює його на
/// звичайні рядки; усе, що не XML, лишає як є.
#[derive(Default)]
pub struct LogParser {
    buffer: Option<String>,
}

impl LogParser {
    pub fn feed(&mut self, line: &str) -> Option<LogLine> {
        if self.buffer.is_none() && !line.trim_start().starts_with("<log4j:Event") {
            if line.trim().is_empty() {
                return None;
            }
            return Some(plain(line));
        }
        let buf = self.buffer.get_or_insert_with(String::new);
        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(line);
        if line.trim_end().ends_with("</log4j:Event>") || buf.len() > MAX_EVENT {
            return self.flush();
        }
        None
    }

    /// Віддає незавершену подію, якщо гра зупинилася посеред запису.
    pub fn flush(&mut self) -> Option<LogLine> {
        let xml = self.buffer.take()?;
        let mut text = body(&xml, "Message").unwrap_or_else(|| xml.clone());
        if let Some(trace) = body(&xml, "Throwable") {
            text.push('\n');
            text.push_str(trace.trim_end());
        }
        Some(LogLine {
            level: attr(&xml, "level").unwrap_or_else(|| "INFO".into()),
            source: attr(&xml, "logger").unwrap_or_default(),
            text,
        })
    }
}

fn plain(line: &str) -> LogLine {
    let level = ["FATAL", "ERROR", "WARN"]
        .into_iter()
        .find(|l| line.contains(&format!("/{l}]")) || line.contains(&format!("[{l}]")))
        .unwrap_or("INFO");
    LogLine {
        level: level.into(),
        source: String::new(),
        text: line.to_string(),
    }
}

fn attr(xml: &str, name: &str) -> Option<String> {
    let head = &xml[..xml.find('>')?];
    let start = head.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = head[start..].find('"')? + start;
    Some(head[start..end].to_string())
}

fn body(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<log4j:{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</log4j:{tag}>"))? + start;
    let inner = xml[start..end].trim();
    let inner = inner
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(inner);
    Some(inner.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xml_with_stacktrace_and_plain_lines() {
        let mut p = LogParser::default();
        let src = [
            "<log4j:Event logger=\"net.minecraft.Main\" timestamp=\"1\" level=\"ERROR\" thread=\"main\">",
            "  <log4j:Message><![CDATA[Щось <зламалося>]]></log4j:Message>",
            "  <log4j:Throwable><![CDATA[java.lang.Error: x",
            "\tat a.b.C(D.java:1)",
            "]]></log4j:Throwable>",
        ];
        for l in src {
            assert_eq!(p.feed(l), None);
        }
        let e = p.feed("</log4j:Event>").unwrap();
        assert_eq!(e.level, "ERROR");
        assert_eq!(e.source, "net.minecraft.Main");
        assert_eq!(
            e.text,
            "Щось <зламалося>\njava.lang.Error: x\n\tat a.b.C(D.java:1)"
        );
        assert_eq!(p.feed("[12:00:00] [main/WARN]: hi").unwrap().level, "WARN");
        assert_eq!(p.feed(""), None);
    }

    #[test]
    fn flushes_unfinished_event() {
        let mut p = LogParser::default();
        p.feed("<log4j:Event logger=\"a\" level=\"INFO\">");
        p.feed("<log4j:Message><![CDATA[last words]]></log4j:Message>");
        assert_eq!(p.flush().unwrap().text, "last words");
    }
}
