//! Tiny dependency-free syntax highlighter for Markdown fenced code blocks.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HighlightKind {
    Keyword,
    String,
    Number,
    Comment,
    Function,
    Type,
    Tag,
    Attribute,
    Operator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub kind: HighlightKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Rust,
    Python,
    JsTs,
    Json,
    Shell,
    Html,
    Css,
    Sql,
    Yaml,
    Toml,
    CLike,
    Plain,
}

fn family(language: Option<&str>) -> Family {
    let Some(raw) = language else {
        return Family::Plain;
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "rust" | "rs" => Family::Rust,
        "python" | "py" | "python3" | "py3" => Family::Python,
        "js" | "javascript" | "jsx" | "mjs" | "cjs" | "ts" | "typescript" | "tsx" => Family::JsTs,
        "json" | "jsonc" => Family::Json,
        "bash" | "sh" | "shell" | "zsh" | "fish" | "console" => Family::Shell,
        "html" | "htm" | "xml" | "svg" | "xhtml" => Family::Html,
        "css" | "scss" | "sass" | "less" => Family::Css,
        "sql" | "postgres" | "postgresql" | "sqlite" | "mysql" => Family::Sql,
        "yaml" | "yml" => Family::Yaml,
        "toml" | "ini" | "conf" => Family::Toml,
        "c" | "h" | "cpp" | "c++" | "cc" | "cxx" | "go" | "golang" | "java" | "kotlin" | "kt"
        | "swift" | "php" | "cs" | "csharp" | "zig" | "dart" => Family::CLike,
        _ => Family::Plain,
    }
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "Some", "None", "Ok", "Err",
];

const RUST_TYPES: &[&str] = &[
    "bool", "char", "str", "String", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16",
    "u32", "u64", "u128", "usize", "f32", "f64", "Option", "Result", "Vec", "Box", "Rc", "Arc",
    "HashMap", "BTreeMap", "HashSet", "Path", "PathBuf", "Self",
];

const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield", "match", "case",
];

const JS_KEYWORDS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "from",
    "function",
    "get",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "of",
    "private",
    "protected",
    "public",
    "readonly",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "type",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

const JS_TYPES: &[&str] = &[
    "string", "number", "boolean", "any", "unknown", "never", "object", "Array", "Promise",
    "Record", "Map", "Set", "Date", "RegExp", "Error", "string", "boolean", "number",
];

const SHELL_KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "until", "case",
    "esac", "function", "return", "export", "local", "readonly", "declare", "unset", "true",
    "false", "source", "alias", "echo", "cd", "pwd", "exit", "set", "shift", "trap",
];

const SQL_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "INSERT",
    "INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE",
    "CREATE",
    "ALTER",
    "DROP",
    "TABLE",
    "INDEX",
    "VIEW",
    "JOIN",
    "LEFT",
    "RIGHT",
    "INNER",
    "OUTER",
    "FULL",
    "ON",
    "AS",
    "AND",
    "OR",
    "NOT",
    "NULL",
    "IS",
    "IN",
    "EXISTS",
    "GROUP",
    "BY",
    "ORDER",
    "ASC",
    "DESC",
    "LIMIT",
    "OFFSET",
    "HAVING",
    "DISTINCT",
    "UNION",
    "ALL",
    "CASE",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "PRIMARY",
    "KEY",
    "FOREIGN",
    "REFERENCES",
    "DEFAULT",
    "CONSTRAINT",
    "UNIQUE",
    "CHECK",
    "CASCADE",
    "RETURNING",
    "WITH",
    "COUNT",
    "SUM",
    "AVG",
    "MIN",
    "MAX",
    "TRUE",
    "FALSE",
];

const C_KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "defer",
    "delete",
    "do",
    "double",
    "else",
    "enum",
    "export",
    "extends",
    "extern",
    "false",
    "final",
    "finally",
    "float",
    "for",
    "func",
    "function",
    "go",
    "goto",
    "if",
    "implements",
    "import",
    "inline",
    "int",
    "interface",
    "let",
    "long",
    "map",
    "namespace",
    "new",
    "nil",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "range",
    "return",
    "select",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "template",
    "this",
    "throw",
    "true",
    "try",
    "typedef",
    "typename",
    "union",
    "unsigned",
    "using",
    "var",
    "virtual",
    "void",
    "volatile",
    "while",
    "bool",
    "boolean",
    "byte",
    "const",
    "mut",
    "impl",
    "trait",
    "type",
    "fun",
    "val",
    "when",
    "object",
    "is",
    "as",
    "async",
    "await",
    "yield",
];

const HTML_BLOCK_TAGS: &[&str] = &[];

fn first_non_ws_byte(code: &str, mut at: usize) -> Option<u8> {
    let bytes = code.as_bytes();
    while at < bytes.len() && bytes[at].is_ascii_whitespace() {
        at += 1;
    }
    bytes.get(at).copied()
}

fn push(spans: &mut Vec<HighlightSpan>, start: usize, end: usize, kind: HighlightKind) {
    if end > start {
        spans.push(HighlightSpan { start, end, kind });
    }
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$'
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

fn scan_quoted(bytes: &[u8], start: usize, quote: u8, triple: bool) -> usize {
    let len = bytes.len();
    let marker_len = if triple { 3 } else { 1 };
    let mut i = (start + marker_len).min(len);
    while i < len {
        let b = bytes[i];
        if b == b'\\' && quote != b'\'' {
            i = (i + 2).min(len);
            continue;
        }
        if b == b'\\' && quote == b'\'' && bytes.get(i + 1) == Some(&quote) {
            i += 2;
            continue;
        }
        if triple {
            if i + 3 <= len && bytes[i] == quote && bytes[i + 1] == quote && bytes[i + 2] == quote {
                return i + 3;
            }
        } else if b == quote {
            return i + 1;
        } else if b == b'\n' && quote != b'`' {
            // Unterminated single-line string: stop at the line end instead of swallowing
            // the rest of the code block.
            return i;
        }
        i += 1;
    }
    len
}

fn scan_line_end(bytes: &[u8], start: usize) -> usize {
    bytes[start..]
        .iter()
        .position(|b| *b == b'\n')
        .map(|p| start + p)
        .unwrap_or(bytes.len())
}

/// Tokenizes code into highlighted byte spans. Gaps are unstyled base text.
pub fn highlight(code: &str, language: Option<&str>) -> Vec<HighlightSpan> {
    let fam = family(language);
    if fam == Family::Plain {
        return Vec::new();
    }
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut spans = Vec::new();
    if fam == Family::Html {
        highlight_html(code, &mut spans);
        return spans;
    }
    let line_comment: Option<&[u8]> = match fam {
        Family::Rust | Family::JsTs | Family::CLike => Some(b"//"),
        Family::Python | Family::Shell | Family::Yaml | Family::Toml => Some(b"#"),
        Family::Sql => Some(b"--"),
        Family::Json => None,
        Family::Css => None,
        _ => None,
    };
    let block_comment = matches!(
        fam,
        Family::Rust | Family::JsTs | Family::Css | Family::Sql | Family::CLike
    );
    let mut i = 0usize;
    let mut prev_word = String::new();
    let mut css_in_value = false;
    while i < len {
        let byte = bytes[i];
        if byte == b'\n' {
            css_in_value = false;
            i += 1;
            continue;
        }
        if byte.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if let Some(marker) = line_comment
            && bytes[i..].starts_with(marker)
        {
            let end = scan_line_end(bytes, i);
            push(&mut spans, i, end, HighlightKind::Comment);
            i = end;
            continue;
        }
        if block_comment && bytes[i..].starts_with(b"/*") {
            let end = code[i + 2..]
                .find("*/")
                .map(|p| i + 2 + p + 2)
                .unwrap_or(len);
            push(&mut spans, i, end, HighlightKind::Comment);
            i = end;
            continue;
        }
        if fam == Family::Python
            && (bytes[i..].starts_with(b"'''") || bytes[i..].starts_with(b"\"\"\""))
        {
            let quote = byte;
            let end = scan_quoted(bytes, i, quote, true);
            push(&mut spans, i, end, HighlightKind::String);
            i = end;
            continue;
        }
        if fam == Family::Rust && byte == b'\'' {
            let after = i + 1;
            let is_char = bytes.get(after) == Some(&b'\\') || bytes.get(after + 1) == Some(&b'\'');
            if is_char {
                let end = scan_quoted(bytes, i, b'\'', false).max(i + 1);
                push(&mut spans, i, end, HighlightKind::String);
                i = end;
            } else if after < len && (bytes[after].is_ascii_alphabetic() || bytes[after] == b'_') {
                let mut end = after + 1;
                while end < len && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                    end += 1;
                }
                push(&mut spans, i, end, HighlightKind::Type);
                i = end;
            } else {
                push(&mut spans, i, i + 1, HighlightKind::String);
                i += 1;
            }
            continue;
        }
        if byte == b'"'
            || (byte == b'\'' && fam != Family::Rust)
            || (byte == b'`' && fam == Family::JsTs)
        {
            // Shell single quotes do not process backslash escapes.
            let no_escape_single = fam == Family::Shell && byte == b'\'';
            let end = if no_escape_single {
                bytes[i + 1..]
                    .iter()
                    .position(|b| *b == b'\'')
                    .map(|p| i + 1 + p + 1)
                    .unwrap_or(len)
            } else {
                scan_quoted(bytes, i, byte, false)
            };
            let kind = if fam == Family::Json && first_non_ws_byte(code, end) == Some(b':') {
                HighlightKind::Attribute
            } else if fam == Family::Yaml || fam == Family::Toml {
                if first_non_ws_byte(code, end) == Some(b':') {
                    HighlightKind::Attribute
                } else {
                    HighlightKind::String
                }
            } else {
                HighlightKind::String
            };
            push(&mut spans, i, end, kind);
            i = end;
            continue;
        }
        if fam == Family::Css && byte == b'#' {
            let mut end = i + 1;
            while end < len && bytes[end].is_ascii_hexdigit() {
                end += 1;
            }
            push(&mut spans, i, end, HighlightKind::Number);
            i = end;
            continue;
        }
        if byte.is_ascii_digit() {
            let mut end = i + 1;
            if fam == Family::Css {
                while end < len && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
                    end += 1;
                }
            } else {
                while end < len
                    && (bytes[end].is_ascii_alphanumeric()
                        || matches!(bytes[end], b'_' | b'.' | b'x' | b'X'))
                {
                    end += 1;
                }
            }
            push(&mut spans, i, end, HighlightKind::Number);
            i = end;
            continue;
        }
        if is_ident_start(byte) {
            let mut end = i + 1;
            while end < len && is_ident_continue(bytes[end]) {
                end += 1;
            }
            let word = &code[i..end];
            let upper = word.to_ascii_uppercase();
            let lookup = if fam == Family::Sql {
                upper.as_str()
            } else {
                word
            };
            let next = first_non_ws_byte(code, end);
            let mut kind = None;
            match fam {
                Family::Rust => {
                    if RUST_KEYWORDS.contains(&lookup) {
                        kind = Some(HighlightKind::Keyword);
                    } else if RUST_TYPES.contains(&lookup) {
                        kind = Some(HighlightKind::Type);
                    } else if prev_word == "fn" || bytes.get(end) == Some(&b'!') {
                        kind = Some(HighlightKind::Function);
                    } else if matches!(
                        prev_word.as_str(),
                        "struct" | "enum" | "trait" | "type" | "impl"
                    ) {
                        kind = Some(HighlightKind::Type);
                    } else if next == Some(b'(') {
                        kind = Some(HighlightKind::Function);
                    }
                }
                Family::Python => {
                    if PYTHON_KEYWORDS.contains(&lookup) {
                        kind = Some(HighlightKind::Keyword);
                    } else if prev_word == "def" || prev_word == "class" {
                        kind = Some(if prev_word == "def" {
                            HighlightKind::Function
                        } else {
                            HighlightKind::Type
                        });
                    } else if next == Some(b'(') {
                        kind = Some(HighlightKind::Function);
                    }
                }
                Family::JsTs => {
                    if JS_KEYWORDS.contains(&lookup) {
                        kind = Some(HighlightKind::Keyword);
                    } else if JS_TYPES.contains(&lookup)
                        || (word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                            && !word.chars().all(|c| c.is_ascii_uppercase()))
                    {
                        kind = Some(HighlightKind::Type);
                    } else if matches!(prev_word.as_str(), "function" | "class") {
                        kind = Some(if prev_word == "function" {
                            HighlightKind::Function
                        } else {
                            HighlightKind::Type
                        });
                    } else if next == Some(b'(') {
                        kind = Some(HighlightKind::Function);
                    }
                }
                Family::Json => {
                    if word == "true" || word == "false" || word == "null" {
                        kind = Some(HighlightKind::Keyword);
                    }
                }
                Family::Shell => {
                    if SHELL_KEYWORDS.contains(&lookup) {
                        kind = Some(HighlightKind::Keyword);
                    } else if prev_word == "function" {
                        kind = Some(HighlightKind::Function);
                    } else if next == Some(b'(')
                        || next == Some(b'=') && upper.chars().all(|c| c.is_ascii_uppercase())
                    {
                        kind = if next == Some(b'(') {
                            Some(HighlightKind::Function)
                        } else {
                            Some(HighlightKind::Attribute)
                        };
                    }
                }
                Family::Sql => {
                    if SQL_KEYWORDS.contains(&lookup) {
                        kind = Some(HighlightKind::Keyword);
                    } else if next == Some(b'(') {
                        kind = Some(HighlightKind::Function);
                    }
                }
                Family::Yaml | Family::Toml => {
                    if matches!(lookup, "true" | "false" | "null" | "yes" | "no" | "~") {
                        kind = Some(HighlightKind::Keyword);
                    } else if next == Some(if fam == Family::Toml { b'=' } else { b':' })
                        || next == Some(b':')
                        || next == Some(b'=')
                    {
                        kind = Some(HighlightKind::Attribute);
                    }
                }
                Family::Css => {
                    if byte == b'@' {
                        kind = Some(HighlightKind::Keyword);
                    } else if !css_in_value && next == Some(b':') {
                        kind = Some(HighlightKind::Attribute);
                    } else if next == Some(b'(') {
                        kind = Some(HighlightKind::Function);
                    } else if matches!(
                        word,
                        "px" | "em"
                            | "rem"
                            | "vh"
                            | "vw"
                            | "auto"
                            | "none"
                            | "inherit"
                            | "solid"
                            | "flex"
                            | "grid"
                            | "block"
                            | "inline"
                            | "center"
                    ) {
                        kind = Some(HighlightKind::Keyword);
                    }
                }
                Family::CLike => {
                    if C_KEYWORDS.contains(&lookup) {
                        kind = Some(HighlightKind::Keyword);
                    } else if (word.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                        && !word.chars().all(|c| c.is_ascii_uppercase()))
                        || matches!(
                            prev_word.as_str(),
                            "class" | "struct" | "enum" | "interface" | "type"
                        )
                    {
                        kind = Some(HighlightKind::Type);
                    } else if next == Some(b'(') {
                        kind = Some(HighlightKind::Function);
                    }
                }
                _ => {}
            }
            // Shell variables `$HOME`.
            if fam == Family::Shell && byte == b'$' {
                push(&mut spans, i, end, HighlightKind::Attribute);
                prev_word = word.to_string();
                i = end;
                continue;
            }
            if let Some(kind) = kind {
                push(&mut spans, i, end, kind);
            }
            prev_word = word.to_string();
            if fam == Family::Css && next == Some(b':') {
                css_in_value = true;
            }
            i = end;
            continue;
        }
        if fam == Family::Css && byte == b'}' {
            css_in_value = false;
        }
        if fam == Family::Css && byte == b':' {
            css_in_value = true;
        }
        if fam == Family::Css && byte == b'@' {
            let mut end = i + 1;
            while end < len && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-') {
                end += 1;
            }
            push(&mut spans, i, end, HighlightKind::Keyword);
            i = end;
            continue;
        }
        // Small operator set renders in the secondary text tone.
        let rest = &bytes[i..];
        let op_len = if rest.starts_with(b"===") || rest.starts_with(b"!==") {
            3
        } else if rest.starts_with(b"==")
            || rest.starts_with(b"=>")
            || rest.starts_with(b"->")
            || rest.starts_with(b"::")
            || rest.starts_with(b"!=")
            || rest.starts_with(b"<=")
            || rest.starts_with(b">=")
            || rest.starts_with(b"&&")
            || rest.starts_with(b"||")
        {
            2
        } else {
            0
        };
        if op_len > 0 {
            push(&mut spans, i, i + op_len, HighlightKind::Operator);
            i += op_len;
            continue;
        }
        // Advance one UTF-8 scalar safely.
        let ch_len = code[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i += ch_len.max(1);
    }
    spans
}

fn highlight_html(code: &str, spans: &mut Vec<HighlightSpan>) {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut in_tag = false;
    let _ = HTML_BLOCK_TAGS;
    while i < len {
        if bytes[i..].starts_with(b"<!--") {
            let end = code[i + 4..]
                .find("-->")
                .map(|p| i + 4 + p + 3)
                .unwrap_or(len);
            push(spans, i, end, HighlightKind::Comment);
            i = end;
            continue;
        }
        if bytes[i] == b'<' {
            in_tag = true;
            let mut end = i + 1;
            if end < len && bytes[end] == b'/' {
                end += 1;
            }
            if end < len && (bytes[end] == b'!' || bytes[end] == b'?') {
                let close = bytes[i..]
                    .iter()
                    .position(|b| *b == b'>')
                    .map(|p| i + p + 1)
                    .unwrap_or(len);
                push(spans, i, close, HighlightKind::Keyword);
                i = close;
                in_tag = false;
                continue;
            }
            let name_start = end;
            while end < len
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'-' | b':' | b'_'))
            {
                end += 1;
            }
            if end > name_start {
                push(spans, i, end, HighlightKind::Tag);
                i = end;
            } else {
                push(spans, i, i + 1, HighlightKind::Operator);
                i += 1;
            }
            continue;
        }
        if in_tag {
            if bytes[i] == b'>' {
                in_tag = false;
                push(spans, i, i + 1, HighlightKind::Operator);
                i += 1;
                continue;
            }
            if bytes[i] == b'/' {
                push(spans, i, i + 1, HighlightKind::Operator);
                i += 1;
                continue;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let end = scan_quoted(bytes, i, bytes[i], false);
                push(spans, i, end, HighlightKind::String);
                i = end;
                continue;
            }
            if bytes[i] == b'=' {
                push(spans, i, i + 1, HighlightKind::Operator);
                i += 1;
                continue;
            }
            if bytes[i].is_ascii_alphabetic() || bytes[i] == b':' || bytes[i] == b'-' {
                let start = i;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'-' | b':' | b'_'))
                {
                    i += 1;
                }
                push(spans, start, i, HighlightKind::Attribute);
                continue;
            }
            let step = code[i..].chars().next().map(char::len_utf8).unwrap_or(1);
            i += step.max(1);
            continue;
        }
        let ch_len = code[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i += ch_len.max(1);
    }
}

/// Human-readable language label for the code block header.
pub fn language_label(language: Option<&str>) -> Option<String> {
    let raw = language?.trim();
    if raw.is_empty() {
        return None;
    }
    let label = match raw.to_ascii_lowercase().as_str() {
        "rs" | "rust" => "Rust",
        "py" | "python" | "python3" => "Python",
        "js" | "javascript" | "mjs" | "cjs" => "JavaScript",
        "jsx" => "JSX",
        "ts" | "typescript" => "TypeScript",
        "tsx" => "TSX",
        "json" | "jsonc" => "JSON",
        "bash" | "sh" | "shell" | "zsh" => "Shell",
        "html" | "htm" => "HTML",
        "xml" => "XML",
        "css" => "CSS",
        "scss" => "SCSS",
        "sql" | "postgresql" | "postgres" => "SQL",
        "yaml" | "yml" => "YAML",
        "toml" => "TOML",
        "c" | "h" => "C",
        "cpp" | "c++" | "cc" => "C++",
        "go" | "golang" => "Go",
        "java" => "Java",
        "kotlin" | "kt" => "Kotlin",
        "swift" => "Swift",
        "php" => "PHP",
        "cs" | "csharp" => "C#",
        other => return Some(other.to_string()),
    };
    Some(label.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(code: &str, language: &str) -> Vec<(HighlightKind, String)> {
        highlight(code, Some(language))
            .into_iter()
            .map(|s| (s.kind, code[s.start..s.end].to_string()))
            .collect()
    }

    #[test]
    fn rust_keywords_functions_strings_numbers_and_comments() {
        let code = "fn main() {\n    let x = 42; // note\n    println!(\"hi\");\n}";
        let spans = kinds(code, "rust");
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "fn")
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "let")
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Function && t == "main")
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Number && t == "42")
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Comment && t.contains("note"))
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::String && t == "\"hi\"")
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Function && t == "println")
        );
    }

    #[test]
    fn python_json_sql_shell_and_clike() {
        let py = kinds("def greet(name):\n    # hi\n    return \"hello\"", "python");
        assert!(
            py.iter()
                .any(|(k, t)| *k == HighlightKind::Function && t == "greet")
        );
        assert!(
            py.iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "return")
        );
        assert!(
            py.iter()
                .any(|(k, t)| *k == HighlightKind::Comment && t.contains("hi"))
        );
        assert!(
            py.iter()
                .any(|(k, t)| *k == HighlightKind::String && t == "\"hello\"")
        );

        let json = kinds("{\"name\": \"sol\", \"stars\": 12, \"ok\": true}", "json");
        assert!(
            json.iter()
                .filter(|(k, _)| *k == HighlightKind::Attribute)
                .count()
                >= 3
        );
        assert!(
            json.iter()
                .any(|(k, t)| *k == HighlightKind::String && t == "\"sol\"")
        );
        assert!(
            json.iter()
                .any(|(k, t)| *k == HighlightKind::Number && t == "12")
        );
        assert!(
            json.iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "true")
        );

        let sql = kinds("SELECT id FROM users WHERE name = 'Ada' -- find", "sql");
        assert!(
            sql.iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "SELECT")
        );
        assert!(
            sql.iter()
                .any(|(k, t)| *k == HighlightKind::String && t == "'Ada'")
        );
        assert!(sql.iter().any(|(k, _)| *k == HighlightKind::Comment));

        let sh = kinds("if [ -f \"$HOME/x\" ]; then echo $HOME; fi # done", "bash");
        assert!(
            sh.iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "if")
        );
        assert!(
            sh.iter()
                .any(|(k, t)| *k == HighlightKind::Attribute && t == "$HOME")
        );
        assert!(sh.iter().any(|(k, _)| *k == HighlightKind::Comment));

        let c = kinds("int main() { return 0; /* ok */ }", "c");
        assert!(
            c.iter()
                .any(|(k, t)| *k == HighlightKind::Function && t == "main")
        );
        assert!(c.iter().any(|(k, _)| *k == HighlightKind::Comment));
    }

    #[test]
    fn html_css_yaml_and_unicode_are_safe() {
        let html = kinds("<a href=\"x\" class='y'>Hi</a>", "html");
        assert!(
            html.iter()
                .filter(|(k, t)| *k == HighlightKind::Tag && t.contains("a"))
                .count()
                >= 2
        );
        assert!(
            html.iter()
                .any(|(k, t)| *k == HighlightKind::Attribute && t == "href")
        );
        assert!(
            html.iter()
                .any(|(k, t)| *k == HighlightKind::String && t == "\"x\"")
        );

        let css = kinds(".card { color: #fff; margin: 12px; }", "css");
        assert!(
            css.iter()
                .any(|(k, t)| *k == HighlightKind::Attribute && t == "color")
        );
        assert!(
            css.iter()
                .any(|(k, t)| *k == HighlightKind::Number && t == "12")
        );
        assert!(
            css.iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "px")
        );

        let yaml = kinds("name: Sol\ncount: 2 # note\n", "yaml");
        assert!(
            yaml.iter()
                .any(|(k, t)| *k == HighlightKind::Attribute && t == "name")
        );
        assert!(
            yaml.iter()
                .any(|(k, t)| *k == HighlightKind::Number && t == "2")
        );
        assert!(yaml.iter().any(|(k, _)| *k == HighlightKind::Comment));

        let unicode = highlight("let café = \"héllo 🌍\";", Some("rust"));
        for span in &unicode {
            assert!(code_boundaries_ok(
                "let café = \"héllo 🌍\";",
                span.start,
                span.end
            ));
        }
        assert!(highlight("plain", None).is_empty());
        assert!(highlight("plain", Some("unknownlang")).is_empty());
        assert_eq!(language_label(Some("rs")).as_deref(), Some("Rust"));
        assert_eq!(language_label(Some("weird")), Some("weird".to_string()));
    }

    #[test]
    fn rust_lifetimes_chars_and_unterminated_strings_stay_local() {
        let code = "fn pick<'a>(text: &'a str) -> char { '\\n' }";
        let spans = kinds(code, "rust");
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Type && t == "'a")
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::String && t == "'\\n'")
        );
        assert!(
            spans
                .iter()
                .any(|(k, t)| *k == HighlightKind::Function && t == "pick")
        );

        let broken = "let a = \"oops\nlet b = 2;";
        let raw = highlight(broken, Some("rust"));
        let quote = raw
            .iter()
            .find(|s| s.kind == HighlightKind::String)
            .expect("string token");
        assert!(quote.end <= broken.find('\n').unwrap());
        assert!(
            raw.iter()
                .any(|s| s.kind == HighlightKind::Number && &broken[s.start..s.end] == "2")
        );

        let css = kinds("@media (max-width: 640px) { .card { gap: 8px; } }", "css");
        assert!(
            css.iter()
                .any(|(k, t)| *k == HighlightKind::Keyword && t == "@media")
        );
    }

    fn code_boundaries_ok(code: &str, start: usize, end: usize) -> bool {
        start < end
            && end <= code.len()
            && code.is_char_boundary(start)
            && code.is_char_boundary(end)
    }
}
