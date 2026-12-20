//! Conversions between the editor's TipTap JSON and Markdown. Markdown is
//! what agents (ntscli-task) read and write and what the Markdown export contains.
//! Images point at attachments by sha256: `![alt](attachments/<sha256>)`.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde_json::{Map, Value, json};

// ---------------------------------------------------------------- to Markdown

/// Renders a TipTap document as Markdown. `image_url` maps an attachment's
/// sha256 to the link written for it.
pub fn to_markdown(doc: &Value, image_url: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let r = Renderer { image_url };
    r.blocks(children(doc), "", &mut out);
    out.trim_end().to_string()
}

/// Markdown for a stored document string; empty for null or unreadable JSON.
pub fn json_str_to_markdown(json: Option<&str>) -> String {
    json.and_then(|s| serde_json::from_str::<Value>(s).ok())
        .map(|v| to_markdown(&v, &|sha| format!("attachments/{sha}")))
        .unwrap_or_default()
}

fn children(v: &Value) -> &[Value] {
    v.get("content")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn kind(v: &Value) -> &str {
    v.get("type").and_then(Value::as_str).unwrap_or("")
}

fn attr<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get("attrs")
        .and_then(|a| a.get(k))
        .filter(|x| !x.is_null())
}

struct Renderer<'a> {
    image_url: &'a dyn Fn(&str) -> String,
}

impl Renderer<'_> {
    fn blocks(&self, nodes: &[Value], indent: &str, out: &mut String) {
        for (i, n) in nodes.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            self.block(n, indent, out);
        }
    }

    fn line(out: &mut String, indent: &str, text: &str) {
        for (i, l) in text.split('\n').enumerate() {
            if i > 0 || !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            if !l.is_empty() {
                out.push_str(indent);
            }
            out.push_str(l);
        }
        out.push('\n');
    }

    fn block(&self, n: &Value, indent: &str, out: &mut String) {
        match kind(n) {
            "paragraph" => Self::line(out, indent, &self.inline(children(n))),
            "heading" => {
                let level = attr(n, "level")
                    .and_then(Value::as_u64)
                    .unwrap_or(2)
                    .clamp(1, 6);
                let hashes = "#".repeat(usize::try_from(level).unwrap_or(2));
                Self::line(
                    out,
                    indent,
                    &format!("{hashes} {}", self.inline(children(n))),
                );
            }
            "bulletList" | "orderedList" | "taskList" => self.list(n, indent, out),
            "blockquote" => {
                let mut inner = String::new();
                self.blocks(children(n), "", &mut inner);
                let quoted: Vec<String> = inner
                    .trim_end()
                    .split('\n')
                    .map(|l| {
                        if l.is_empty() {
                            ">".into()
                        } else {
                            format!("> {l}")
                        }
                    })
                    .collect();
                Self::line(out, indent, &quoted.join("\n"));
            }
            "codeBlock" => {
                let lang = attr(n, "language").and_then(Value::as_str).unwrap_or("");
                let code: String = children(n)
                    .iter()
                    .filter_map(|t| t.get("text").and_then(Value::as_str))
                    .collect();
                let fence = if code.contains("```") { "~~~" } else { "```" };
                Self::line(out, indent, &format!("{fence}{lang}\n{code}\n{fence}"));
            }
            "horizontalRule" => Self::line(out, indent, "---"),
            "table" => self.table(n, indent, out),
            "image" => Self::line(out, indent, &self.image(n)),
            _ => {
                let text = self.inline(children(n));
                if !text.is_empty() {
                    Self::line(out, indent, &text);
                }
            }
        }
    }

    fn list(&self, n: &Value, indent: &str, out: &mut String) {
        let ordered = kind(n) == "orderedList";
        let mut num = attr(n, "start").and_then(Value::as_u64).unwrap_or(1);
        for item in children(n) {
            let marker = if kind(item) == "taskItem" {
                let checked = attr(item, "checked")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                format!("- [{}] ", if checked { "x" } else { " " })
            } else if ordered {
                let m = format!("{num}. ");
                num += 1;
                m
            } else {
                "- ".into()
            };
            let mut inner = String::new();
            let pad = " ".repeat(marker.len());
            for (i, b) in children(item).iter().enumerate() {
                if i > 0 && !matches!(kind(b), "bulletList" | "orderedList" | "taskList") {
                    inner.push('\n');
                }
                self.block(b, "", &mut inner);
            }
            let body = inner.trim_end();
            for (i, l) in body.split('\n').enumerate() {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                if i == 0 {
                    out.push_str(indent);
                    out.push_str(&marker);
                } else if !l.is_empty() {
                    out.push_str(indent);
                    out.push_str(&pad);
                }
                out.push_str(l);
                out.push('\n');
            }
            if body.is_empty() {
                out.push_str(indent);
                out.push_str(marker.trim_end());
                out.push('\n');
            }
        }
    }

    fn table(&self, n: &Value, indent: &str, out: &mut String) {
        let rows: Vec<Vec<String>> = children(n)
            .iter()
            .map(|row| {
                children(row)
                    .iter()
                    .map(|cell| {
                        let mut s = String::new();
                        for (i, p) in children(cell).iter().enumerate() {
                            if i > 0 {
                                s.push_str("<br>");
                            }
                            s.push_str(&self.inline(children(p)));
                        }
                        s.replace('|', "\\|").replace('\n', " ")
                    })
                    .collect()
            })
            .collect();
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return;
        }
        let mut lines = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            let mut cells = r.clone();
            cells.resize(width, String::new());
            lines.push(format!("| {} |", cells.join(" | ")));
            if i == 0 {
                lines.push(format!("|{}|", vec![" --- "; width].join("|")));
            }
        }
        Self::line(out, indent, &lines.join("\n"));
    }

    fn image(&self, n: &Value) -> String {
        let alt = attr(n, "alt").and_then(Value::as_str).unwrap_or("image");
        let alt = escape(alt);
        match attr(n, "sha256").and_then(Value::as_str) {
            Some(sha) => format!("![{alt}]({})", (self.image_url)(sha)),
            None => match attr(n, "src").and_then(Value::as_str) {
                Some(src) => format!("![{alt}]({src})"),
                None => String::new(),
            },
        }
    }

    fn inline(&self, nodes: &[Value]) -> String {
        let mut s = String::new();
        for n in nodes {
            match kind(n) {
                "text" => {
                    let text = n.get("text").and_then(Value::as_str).unwrap_or("");
                    s.push_str(&marked(text, n.get("marks").and_then(Value::as_array)));
                }
                "hardBreak" => s.push_str("  \n"),
                "image" => s.push_str(&self.image(n)),
                _ => s.push_str(&self.inline(children(n))),
            }
        }
        s
    }
}

fn escape(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '~') {
            s.push('\\');
        }
        s.push(c);
    }
    // A line that would start a block (heading, quote, list) is escaped.
    let starts_block = s.starts_with('#')
        || s.starts_with('>')
        || s.starts_with("- ")
        || s.starts_with("+ ")
        || s.find(". ")
            .is_some_and(|i| i > 0 && s[..i].chars().all(|c| c.is_ascii_digit()));
    if starts_block {
        s.insert(0, '\\');
    }
    s
}

fn marked(text: &str, marks: Option<&Vec<Value>>) -> String {
    let Some(marks) = marks else {
        return escape(text);
    };
    let has = |k: &str| marks.iter().any(|m| kind(m) == k);
    if has("code") {
        let ticks = if text.contains('`') { "``" } else { "`" };
        let pad = if text.starts_with('`') || text.ends_with('`') {
            " "
        } else {
            ""
        };
        return format!("{ticks}{pad}{text}{pad}{ticks}");
    }
    let mut s = escape(text);
    if s.trim().is_empty() {
        return s;
    }
    if has("strike") {
        s = format!("~~{s}~~");
    }
    if has("italic") {
        s = format!("*{s}*");
    }
    if has("bold") {
        s = format!("**{s}**");
    }
    if let Some(href) = marks
        .iter()
        .find(|m| kind(m) == "link")
        .and_then(|m| attr(m, "href"))
        .and_then(Value::as_str)
    {
        s = format!("[{s}]({href})");
    }
    s
}

// -------------------------------------------------------------- from Markdown

/// Parses Markdown into a TipTap document. Images that point at an
/// attachment (`attachments/<sha256>` or `nts:<sha256>`) become image nodes;
/// other images become links, so a document never loads remote content.
pub fn from_markdown(md: &str) -> Value {
    let mut b = Builder::default();
    let opts = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    for ev in Parser::new_ext(md, opts) {
        b.event(ev);
    }
    b.finish()
}

/// Stored form of [`from_markdown`]: None for an empty document.
pub fn markdown_to_json_str(md: &str) -> Option<String> {
    if md.trim().is_empty() {
        return None;
    }
    Some(from_markdown(md).to_string())
}

/// sha256 from an attachment link, if it is one.
pub fn attachment_sha(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("attachments/")
        .or_else(|| url.strip_prefix("nts:"))
        .or_else(|| url.strip_prefix("nts://localhost/"))
        .or_else(|| url.strip_prefix("http://nts.localhost/"))?;
    let sha = rest.split(['.', '?', '#']).next()?;
    (sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit())).then_some(sha)
}

struct Frame {
    node: Map<String, Value>,
    /// Paragraph opened implicitly for inline content (tight lists, cells).
    auto: bool,
}

#[derive(Default)]
struct Builder {
    stack: Vec<Frame>,
    root: Vec<Value>,
    marks: Vec<Value>,
    in_table_head: bool,
    /// Collecting an image's alt text: (url, alt).
    image: Option<(String, String)>,
}

fn node(kind: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("type".into(), Value::from(kind));
    m
}

impl Builder {
    fn top_kind(&self) -> &str {
        self.stack
            .last()
            .and_then(|f| f.node.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("doc")
    }

    fn push(&mut self, n: Map<String, Value>, auto: bool) {
        self.stack.push(Frame { node: n, auto });
    }

    fn append(&mut self, v: Value) {
        let target = match self.stack.last_mut() {
            Some(f) => f
                .node
                .entry("content")
                .or_insert_with(|| Value::Array(Vec::new())),
            None => {
                self.root.push(v);
                return;
            }
        };
        if let Value::Array(a) = target {
            a.push(v);
        }
    }

    fn pop(&mut self) {
        if let Some(f) = self.stack.pop() {
            let empty_auto = f.auto && !f.node.contains_key("content");
            if !empty_auto {
                self.append(Value::Object(f.node));
            }
        }
    }

    fn close_auto(&mut self) {
        if self.stack.last().is_some_and(|f| f.auto) {
            self.pop();
        }
    }

    /// Makes sure the top of the stack accepts inline content.
    fn inline_target(&mut self) {
        match self.top_kind() {
            "paragraph" | "heading" | "codeBlock" => {}
            _ => self.push(node("paragraph"), true),
        }
    }

    fn text(&mut self, text: &str, extra_mark: Option<&str>) {
        if let Some((_, alt)) = &mut self.image {
            alt.push_str(text);
            return;
        }
        if text.is_empty() {
            return;
        }
        self.inline_target();
        let mut t = node("text");
        t.insert("text".into(), Value::from(text));
        if self.top_kind() != "codeBlock" {
            let mut marks = self.marks.clone();
            if let Some(m) = extra_mark {
                marks = vec![json!({ "type": m })];
            }
            if !marks.is_empty() {
                t.insert("marks".into(), Value::Array(marks));
            }
        }
        self.append(Value::Object(t));
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                self.close_auto();
                self.push(node("paragraph"), false);
            }
            Tag::Heading { level, .. } => {
                self.close_auto();
                let mut n = node("heading");
                let l = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                n.insert("attrs".into(), json!({ "level": l }));
                self.push(n, false);
            }
            Tag::BlockQuote(_) => {
                self.close_auto();
                self.push(node("blockquote"), false);
            }
            Tag::CodeBlock(k) => {
                self.close_auto();
                let mut n = node("codeBlock");
                let lang = match k {
                    CodeBlockKind::Fenced(l) => {
                        l.split_whitespace().next().unwrap_or("").to_string()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                n.insert(
                    "attrs".into(),
                    json!({ "language": if lang.is_empty() { Value::Null } else { Value::from(lang) } }),
                );
                self.push(n, false);
            }
            Tag::List(start) => {
                self.close_auto();
                let mut n = node(if start.is_some() {
                    "orderedList"
                } else {
                    "bulletList"
                });
                if let Some(s) = start {
                    n.insert("attrs".into(), json!({ "start": s }));
                }
                self.push(n, false);
            }
            Tag::Item => {
                self.close_auto();
                self.push(node("listItem"), false);
            }
            Tag::Table(_) => {
                self.close_auto();
                self.push(node("table"), false);
            }
            Tag::TableHead => {
                self.in_table_head = true;
                self.push(node("tableRow"), false);
            }
            Tag::TableRow => self.push(node("tableRow"), false),
            Tag::TableCell => {
                let k = if self.in_table_head {
                    "tableHeader"
                } else {
                    "tableCell"
                };
                self.push(node(k), false);
            }
            Tag::Emphasis => self.marks.push(json!({ "type": "italic" })),
            Tag::Strong => self.marks.push(json!({ "type": "bold" })),
            Tag::Strikethrough => self.marks.push(json!({ "type": "strike" })),
            Tag::Link { dest_url, .. } => self
                .marks
                .push(json!({ "type": "link", "attrs": { "href": dest_url.to_string() } })),
            Tag::Image { dest_url, .. } => self.image = Some((dest_url.to_string(), String::new())),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => {
                self.marks.pop();
            }
            TagEnd::Image => {
                if let Some((url, alt)) = self.image.take() {
                    self.inline_target();
                    if let Some(sha) = attachment_sha(&url) {
                        self.append(json!({
                            "type": "image",
                            "attrs": { "sha256": sha, "alt": if alt.is_empty() { Value::Null } else { Value::from(alt) } }
                        }));
                    } else {
                        let label = if alt.is_empty() { url.clone() } else { alt };
                        self.marks
                            .push(json!({ "type": "link", "attrs": { "href": url } }));
                        self.text(&label, None);
                        self.marks.pop();
                    }
                }
            }
            TagEnd::TableHead => {
                self.close_auto();
                self.pop();
                self.in_table_head = false;
            }
            TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::BlockQuote(_)
            | TagEnd::CodeBlock
            | TagEnd::List(_)
            | TagEnd::Item
            | TagEnd::Table
            | TagEnd::TableRow
            | TagEnd::TableCell => {
                self.close_auto();
                if matches!(tag, TagEnd::CodeBlock) {
                    self.trim_code();
                }
                self.pop();
            }
            _ => {}
        }
    }

    fn trim_code(&mut self) {
        if let Some(Value::Array(a)) = self
            .stack
            .last_mut()
            .and_then(|f| f.node.get_mut("content"))
        {
            if let Some(Value::Object(t)) = a.last_mut()
                && let Some(Value::String(s)) = t.get_mut("text")
            {
                while s.ends_with('\n') {
                    s.pop();
                }
            }
            a.retain(|t| {
                t.get("text")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
            });
        }
    }

    /// `- [x]` marks the enclosing item (and its list) as a checklist.
    fn task_marker(&mut self, checked: bool) {
        let Some(i) = self
            .stack
            .iter()
            .rposition(|f| f.node.get("type").and_then(Value::as_str) == Some("listItem"))
        else {
            return;
        };
        self.stack[i]
            .node
            .insert("type".into(), Value::from("taskItem"));
        self.stack[i]
            .node
            .insert("attrs".into(), json!({ "checked": checked }));
        if i > 0 {
            self.stack[i - 1]
                .node
                .insert("type".into(), Value::from("taskList"));
            self.stack[i - 1].node.remove("attrs");
        }
    }

    fn event(&mut self, ev: Event<'_>) {
        match ev {
            Event::Start(t) => self.start(t),
            Event::End(t) => self.end(t),
            Event::Text(t) => self.text(&t, None),
            Event::Code(t) => self.text(&t, Some("code")),
            Event::Html(t) | Event::InlineHtml(t) => {
                let t = t.trim_end_matches('\n');
                if t.eq_ignore_ascii_case("<br>") || t.eq_ignore_ascii_case("<br/>") {
                    self.inline_target();
                    self.append(json!({ "type": "hardBreak" }));
                } else {
                    self.text(t, None);
                }
            }
            Event::SoftBreak => self.text(" ", None),
            Event::HardBreak => {
                self.inline_target();
                self.append(json!({ "type": "hardBreak" }));
            }
            Event::Rule => {
                self.close_auto();
                self.append(json!({ "type": "horizontalRule" }));
            }
            Event::TaskListMarker(checked) => self.task_marker(checked),
            _ => {}
        }
    }

    fn finish(mut self) -> Value {
        while !self.stack.is_empty() {
            self.pop();
        }
        let content = if self.root.is_empty() {
            vec![json!({ "type": "paragraph" })]
        } else {
            self.root
        };
        json!({ "type": "doc", "content": content })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(v: &Value) -> String {
        to_markdown(v, &|sha| format!("attachments/{sha}"))
    }

    #[test]
    fn round_trips_common_markdown() {
        let src = "# Title\n\nSome **bold**, *italic*, `code` and [a link](https://example.com).\n\n- one\n- two\n  - nested\n\n1. first\n2. second\n\n- [x] done\n- [ ] todo\n\n> quoted\n\n```rust\nfn main() {}\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
        let doc = from_markdown(src);
        let out = md(&doc);
        assert!(out.contains("# Title"), "{out}");
        assert!(out.contains("**bold**"), "{out}");
        assert!(out.contains("*italic*"), "{out}");
        assert!(out.contains("`code`"), "{out}");
        assert!(out.contains("[a link](https://example.com)"), "{out}");
        assert!(out.contains("- one\n- two\n  - nested"), "{out}");
        assert!(out.contains("1. first\n2. second"), "{out}");
        assert!(out.contains("- [x] done\n- [ ] todo"), "{out}");
        assert!(out.contains("> quoted"), "{out}");
        assert!(out.contains("```rust\nfn main() {}\n```"), "{out}");
        assert!(out.contains("| A | B |\n| --- | --- |\n| 1 | 2 |"), "{out}");
        // Second pass is stable.
        assert_eq!(md(&from_markdown(&out)), out);
    }

    #[test]
    fn task_lists_become_task_nodes() {
        let doc = from_markdown("- [x] shipped\n- [ ] not yet");
        let list = &doc["content"][0];
        assert_eq!(list["type"], "taskList");
        assert_eq!(list["content"][0]["type"], "taskItem");
        assert_eq!(list["content"][0]["attrs"]["checked"], true);
        assert_eq!(list["content"][0]["content"][0]["type"], "paragraph");
    }

    #[test]
    fn images_only_from_attachments() {
        let sha = "a".repeat(64);
        let doc = from_markdown(&format!(
            "![shot](attachments/{sha}) ![x](https://evil.example/p.png)"
        ));
        let p = &doc["content"][0]["content"];
        assert_eq!(p[0]["type"], "image");
        assert_eq!(p[0]["attrs"]["sha256"], sha.as_str());
        // The remote image is a link, not an image.
        assert!(
            p.as_array()
                .unwrap()
                .iter()
                .all(|n| n["type"] != "image" || n["attrs"]["sha256"] == sha.as_str())
        );
        assert!(md(&doc).contains(&format!("![shot](attachments/{sha})")));
    }

    #[test]
    fn escapes_markdown_in_plain_text() {
        let doc = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"# not a heading *really*"}]}]});
        assert_eq!(md(&doc), "\\# not a heading \\*really\\*");
        assert_eq!(md(&from_markdown(&md(&doc))), md(&doc));
    }

    #[test]
    fn empty_input() {
        assert_eq!(markdown_to_json_str("  "), None);
        assert_eq!(json_str_to_markdown(None), "");
        assert_eq!(json_str_to_markdown(Some("not json")), "");
    }
}
