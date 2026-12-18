use std::path::Path;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::theme::Theme;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntaxLang {
    Plain,
    Rust,
    Python,
    JsTs,
    Go,
    C,
    Cpp,
    Java,
    CSharp,
    Kotlin,
    Swift,
    Scala,
    Zig,
    Dart,
    Ruby,
    Lua,
    Sql,
    Php,
    Css,
    HtmlXml,
    Shell,
    Json,
    Markdown,
}
pub(crate) fn syntax_lang_for_path(path: Option<&Path>) -> SyntaxLang {
    let Some(path) = path else {
        return SyntaxLang::Plain;
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => SyntaxLang::Rust,
        "py" | "pyi" => SyntaxLang::Python,
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" => SyntaxLang::JsTs,
        "go" => SyntaxLang::Go,
        // `.h` is shared by both languages; it gets the C keywords.
        "c" | "h" => SyntaxLang::C,
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => SyntaxLang::Cpp,
        "java" => SyntaxLang::Java,
        "cs" => SyntaxLang::CSharp,
        "kt" | "kts" => SyntaxLang::Kotlin,
        "swift" => SyntaxLang::Swift,
        "scala" | "sc" => SyntaxLang::Scala,
        "zig" => SyntaxLang::Zig,
        "dart" => SyntaxLang::Dart,
        "rb" => SyntaxLang::Ruby,
        "lua" => SyntaxLang::Lua,
        "sql" => SyntaxLang::Sql,
        "php" | "phtml" => SyntaxLang::Php,
        "css" | "scss" | "sass" | "less" => SyntaxLang::Css,
        "html" | "htm" | "xml" | "svg" | "xhtml" | "vue" | "svelte" | "astro" | "jsp" | "erb"
        | "hbs" | "ejs" => SyntaxLang::HtmlXml,
        "sh" | "bash" | "zsh" | "fish" | "ksh" => SyntaxLang::Shell,
        "json" | "jsonc" | "toml" | "yaml" | "yml" => SyntaxLang::Json,
        "md" | "markdown" => SyntaxLang::Markdown,
        _ => SyntaxLang::Plain,
    }
}

/// Languages that share C's lexical rules: `//` and `/* */` comments, and
/// numbers with letters in them (`0x1F`, `10UL`, `1.5f`).
pub(crate) fn is_c_like(lang: SyntaxLang) -> bool {
    matches!(
        lang,
        SyntaxLang::C
            | SyntaxLang::Cpp
            | SyntaxLang::Java
            | SyntaxLang::CSharp
            | SyntaxLang::Kotlin
            | SyntaxLang::Swift
            | SyntaxLang::Scala
            | SyntaxLang::Zig
            | SyntaxLang::Dart
    )
}

/// SQL keywords match in any case; the list is lower case.
fn is_keyword(lang: SyntaxLang, token: &str) -> bool {
    let keywords = keywords_for_lang(lang);
    if lang == SyntaxLang::Sql {
        keywords.contains(&token.to_ascii_lowercase().as_str())
    } else {
        keywords.contains(&token)
    }
}

pub(crate) fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub(crate) fn keywords_for_lang(lang: SyntaxLang) -> &'static [&'static str] {
    match lang {
        SyntaxLang::Rust => &[
            "fn", "let", "mut", "impl", "trait", "struct", "enum", "match", "if", "else", "for",
            "while", "loop", "pub", "use", "mod", "crate", "self", "super", "return", "async",
            "await", "move", "const", "static", "where", "in", "break", "continue", "type", "dyn",
        ],
        SyntaxLang::Python => &[
            "def", "class", "if", "elif", "else", "for", "while", "try", "except", "return",
            "import", "from", "as", "with", "async", "await", "yield", "lambda", "pass", "None",
            "True", "False",
        ],
        SyntaxLang::JsTs => &[
            "function",
            "const",
            "let",
            "var",
            "class",
            "if",
            "else",
            "for",
            "while",
            "return",
            "import",
            "from",
            "export",
            "default",
            "async",
            "await",
            "try",
            "catch",
            "switch",
            "case",
            "break",
            "continue",
            "interface",
            "type",
            "extends",
            "implements",
        ],
        SyntaxLang::Go => &[
            "package",
            "import",
            "func",
            "var",
            "const",
            "type",
            "struct",
            "interface",
            "map",
            "chan",
            "go",
            "defer",
            "select",
            "if",
            "else",
            "switch",
            "case",
            "default",
            "for",
            "range",
            "return",
            "break",
            "continue",
            "fallthrough",
        ],
        SyntaxLang::Php => &[
            "function",
            "class",
            "interface",
            "trait",
            "public",
            "private",
            "protected",
            "static",
            "if",
            "else",
            "elseif",
            "switch",
            "case",
            "default",
            "for",
            "foreach",
            "while",
            "do",
            "return",
            "new",
            "use",
            "namespace",
            "try",
            "catch",
            "finally",
            "fn",
        ],
        SyntaxLang::Css => &[
            "@media",
            "@supports",
            "@keyframes",
            "display",
            "position",
            "color",
            "background",
            "border",
            "margin",
            "padding",
            "width",
            "height",
            "font",
            "grid",
            "flex",
        ],
        SyntaxLang::C => &[
            "auto",
            "break",
            "case",
            "char",
            "const",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extern",
            "float",
            "for",
            "goto",
            "if",
            "inline",
            "int",
            "long",
            "register",
            "restrict",
            "return",
            "short",
            "signed",
            "sizeof",
            "static",
            "struct",
            "switch",
            "typedef",
            "union",
            "unsigned",
            "void",
            "volatile",
            "while",
            // Underscored standard keyword spellings used across C99 through C23.
            "_Alignas",
            "_Alignof",
            "_Atomic",
            "_BitInt",
            "_Bool",
            "_Complex",
            "_Decimal128",
            "_Decimal32",
            "_Decimal64",
            "_Generic",
            "_Imaginary",
            "_Noreturn",
            "_Static_assert",
            "_Thread_local",
            // C23 spellings, plus the conventional NULL macro supported by this highlighter.
            "alignas",
            "alignof",
            "bool",
            "constexpr",
            "false",
            "nullptr",
            "static_assert",
            "thread_local",
            "true",
            "typeof",
            "typeof_unqual",
            "NULL",
        ],
        // Every C keyword, then the words C++ adds.
        SyntaxLang::Cpp => &[
            "auto",
            "break",
            "case",
            "char",
            "const",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extern",
            "float",
            "for",
            "goto",
            "if",
            "inline",
            "int",
            "long",
            "register",
            "restrict",
            "return",
            "short",
            "signed",
            "sizeof",
            "static",
            "struct",
            "switch",
            "typedef",
            "union",
            "unsigned",
            "void",
            "volatile",
            "while",
            "_Alignas",
            "_Alignof",
            "_Atomic",
            "_BitInt",
            "_Bool",
            "_Complex",
            "_Decimal128",
            "_Decimal32",
            "_Decimal64",
            "_Generic",
            "_Imaginary",
            "_Noreturn",
            "_Static_assert",
            "_Thread_local",
            "alignas",
            "alignof",
            "bool",
            "constexpr",
            "false",
            "nullptr",
            "static_assert",
            "thread_local",
            "true",
            "typeof",
            "typeof_unqual",
            "NULL",
            "and",
            "and_eq",
            "asm",
            "bitand",
            "bitor",
            "catch",
            "char8_t",
            "char16_t",
            "char32_t",
            "class",
            "co_await",
            "co_return",
            "co_yield",
            "compl",
            "concept",
            "const_cast",
            "consteval",
            "constinit",
            "decltype",
            "delete",
            "dynamic_cast",
            "explicit",
            "export",
            "final",
            "friend",
            "mutable",
            "namespace",
            "new",
            "noexcept",
            "not",
            "not_eq",
            "operator",
            "or",
            "or_eq",
            "override",
            "private",
            "protected",
            "public",
            "reinterpret_cast",
            "requires",
            "static_cast",
            "template",
            "this",
            "throw",
            "try",
            "typeid",
            "typename",
            "using",
            "virtual",
            "wchar_t",
            "xor",
            "xor_eq",
        ],
        SyntaxLang::Java => &[
            "abstract",
            "assert",
            "boolean",
            "break",
            "byte",
            "case",
            "catch",
            "char",
            "class",
            "const",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extends",
            "final",
            "finally",
            "float",
            "for",
            "goto",
            "if",
            "implements",
            "import",
            "instanceof",
            "int",
            "interface",
            "long",
            "native",
            "new",
            "package",
            "private",
            "protected",
            "public",
            "record",
            "return",
            "sealed",
            "short",
            "static",
            "super",
            "switch",
            "synchronized",
            "this",
            "throw",
            "throws",
            "transient",
            "try",
            "var",
            "void",
            "volatile",
            "while",
            "yield",
            "true",
            "false",
            "null",
        ],
        SyntaxLang::CSharp => &[
            "abstract",
            "as",
            "async",
            "await",
            "base",
            "bool",
            "break",
            "byte",
            "case",
            "catch",
            "char",
            "checked",
            "class",
            "const",
            "continue",
            "decimal",
            "default",
            "delegate",
            "do",
            "double",
            "else",
            "enum",
            "event",
            "explicit",
            "extern",
            "false",
            "finally",
            "fixed",
            "float",
            "for",
            "foreach",
            "get",
            "goto",
            "if",
            "implicit",
            "in",
            "int",
            "interface",
            "internal",
            "is",
            "lock",
            "long",
            "namespace",
            "new",
            "null",
            "object",
            "operator",
            "out",
            "override",
            "params",
            "partial",
            "private",
            "protected",
            "public",
            "readonly",
            "record",
            "ref",
            "return",
            "sbyte",
            "sealed",
            "set",
            "short",
            "sizeof",
            "stackalloc",
            "static",
            "string",
            "struct",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "typeof",
            "uint",
            "ulong",
            "unchecked",
            "unsafe",
            "ushort",
            "using",
            "var",
            "virtual",
            "void",
            "volatile",
            "where",
            "while",
            "yield",
        ],
        SyntaxLang::Kotlin => &[
            "abstract",
            "annotation",
            "as",
            "break",
            "by",
            "catch",
            "class",
            "companion",
            "const",
            "constructor",
            "continue",
            "data",
            "do",
            "else",
            "enum",
            "false",
            "final",
            "finally",
            "for",
            "fun",
            "get",
            "if",
            "import",
            "in",
            "infix",
            "init",
            "inline",
            "interface",
            "internal",
            "is",
            "lateinit",
            "null",
            "object",
            "open",
            "operator",
            "override",
            "package",
            "private",
            "protected",
            "public",
            "return",
            "sealed",
            "set",
            "super",
            "suspend",
            "this",
            "throw",
            "true",
            "try",
            "typealias",
            "val",
            "var",
            "vararg",
            "when",
            "where",
            "while",
        ],
        SyntaxLang::Swift => &[
            "actor",
            "any",
            "as",
            "associatedtype",
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "continue",
            "default",
            "defer",
            "deinit",
            "do",
            "else",
            "enum",
            "extension",
            "fallthrough",
            "false",
            "fileprivate",
            "final",
            "for",
            "func",
            "guard",
            "if",
            "import",
            "in",
            "init",
            "inout",
            "internal",
            "is",
            "lazy",
            "let",
            "mutating",
            "nil",
            "open",
            "operator",
            "override",
            "private",
            "protocol",
            "public",
            "repeat",
            "rethrows",
            "return",
            "self",
            "Self",
            "some",
            "static",
            "struct",
            "subscript",
            "super",
            "switch",
            "throw",
            "throws",
            "true",
            "try",
            "typealias",
            "var",
            "weak",
            "where",
            "while",
        ],
        SyntaxLang::Scala => &[
            "abstract",
            "case",
            "catch",
            "class",
            "def",
            "do",
            "else",
            "enum",
            "export",
            "extends",
            "false",
            "final",
            "finally",
            "for",
            "given",
            "if",
            "implicit",
            "import",
            "lazy",
            "match",
            "new",
            "null",
            "object",
            "override",
            "package",
            "private",
            "protected",
            "return",
            "sealed",
            "super",
            "then",
            "this",
            "throw",
            "trait",
            "true",
            "try",
            "type",
            "using",
            "val",
            "var",
            "while",
            "with",
            "yield",
        ],
        SyntaxLang::Zig => &[
            "align",
            "allowzero",
            "and",
            "anyframe",
            "anytype",
            "asm",
            "async",
            "await",
            "break",
            "callconv",
            "catch",
            "comptime",
            "const",
            "continue",
            "defer",
            "else",
            "enum",
            "errdefer",
            "error",
            "export",
            "extern",
            "false",
            "fn",
            "for",
            "if",
            "inline",
            "noalias",
            "noinline",
            "nosuspend",
            "null",
            "opaque",
            "or",
            "orelse",
            "packed",
            "pub",
            "resume",
            "return",
            "struct",
            "suspend",
            "switch",
            "test",
            "threadlocal",
            "true",
            "try",
            "undefined",
            "union",
            "unreachable",
            "usingnamespace",
            "var",
            "volatile",
            "while",
        ],
        SyntaxLang::Dart => &[
            "abstract",
            "as",
            "assert",
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "covariant",
            "default",
            "deferred",
            "do",
            "dynamic",
            "else",
            "enum",
            "export",
            "extends",
            "extension",
            "external",
            "factory",
            "false",
            "final",
            "finally",
            "for",
            "Function",
            "get",
            "if",
            "implements",
            "import",
            "in",
            "interface",
            "is",
            "late",
            "library",
            "mixin",
            "new",
            "null",
            "on",
            "operator",
            "part",
            "required",
            "rethrow",
            "return",
            "sealed",
            "set",
            "show",
            "static",
            "super",
            "switch",
            "sync",
            "this",
            "throw",
            "true",
            "try",
            "typedef",
            "var",
            "void",
            "when",
            "while",
            "with",
            "yield",
        ],
        SyntaxLang::Ruby => &[
            "alias", "and", "begin", "break", "case", "class", "def", "defined", "do", "else",
            "elsif", "end", "ensure", "false", "for", "if", "in", "module", "next", "nil", "not",
            "or", "redo", "require", "rescue", "retry", "return", "self", "super", "then", "true",
            "undef", "unless", "until", "when", "while", "yield",
        ],
        SyntaxLang::Lua => &[
            "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto",
            "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until",
            "while",
        ],
        SyntaxLang::Sql => &[
            "add",
            "all",
            "alter",
            "and",
            "as",
            "asc",
            "begin",
            "between",
            "boolean",
            "by",
            "case",
            "column",
            "commit",
            "constraint",
            "create",
            "cross",
            "date",
            "default",
            "delete",
            "desc",
            "distinct",
            "drop",
            "else",
            "end",
            "exists",
            "false",
            "foreign",
            "from",
            "full",
            "group",
            "having",
            "if",
            "in",
            "index",
            "inner",
            "insert",
            "int",
            "integer",
            "into",
            "is",
            "join",
            "key",
            "left",
            "like",
            "limit",
            "not",
            "null",
            "numeric",
            "offset",
            "on",
            "or",
            "order",
            "outer",
            "primary",
            "references",
            "returning",
            "right",
            "rollback",
            "select",
            "set",
            "table",
            "text",
            "then",
            "timestamp",
            "transaction",
            "true",
            "union",
            "unique",
            "update",
            "values",
            "varchar",
            "view",
            "when",
            "where",
            "with",
        ],
        SyntaxLang::Shell => &[
            "if", "then", "else", "fi", "for", "do", "done", "while", "case", "esac", "function",
            "export", "local",
        ],
        SyntaxLang::HtmlXml | SyntaxLang::Json | SyntaxLang::Markdown | SyntaxLang::Plain => &[],
    }
}

pub(crate) fn comment_start_for_lang(lang: SyntaxLang) -> Option<&'static str> {
    match lang {
        SyntaxLang::Rust
        | SyntaxLang::JsTs
        | SyntaxLang::Go
        | SyntaxLang::C
        | SyntaxLang::Cpp
        | SyntaxLang::Java
        | SyntaxLang::CSharp
        | SyntaxLang::Kotlin
        | SyntaxLang::Swift
        | SyntaxLang::Scala
        | SyntaxLang::Zig
        | SyntaxLang::Dart => Some("//"),
        SyntaxLang::Php | SyntaxLang::Css => Some("/*"),
        SyntaxLang::Python | SyntaxLang::Shell | SyntaxLang::Ruby => Some("#"),
        SyntaxLang::Lua | SyntaxLang::Sql => Some("--"),
        SyntaxLang::HtmlXml | SyntaxLang::Json | SyntaxLang::Markdown | SyntaxLang::Plain => None,
    }
}

pub(crate) fn highlight_line(
    line: &str,
    lang: SyntaxLang,
    theme: &Theme,
    bracket_depth: u16,
    bracket_colors: &[Color; 3],
) -> Line<'static> {
    let base = Style::default().fg(theme.fg);
    if lang == SyntaxLang::Plain {
        return Line::from(vec![Span::styled(line.to_string(), base)]);
    }
    let keyword_style = Style::default()
        .fg(theme.accent)
        .add_modifier(Modifier::BOLD);
    let string_style = Style::default().fg(theme.syntax_string);
    let number_style = Style::default().fg(theme.syntax_number);
    let comment_style = Style::default().fg(theme.comment);
    let heading_style = Style::default()
        .fg(theme.syntax_tag)
        .add_modifier(Modifier::BOLD);

    if lang == SyntaxLang::Markdown {
        if line.starts_with('#') {
            return Line::from(vec![Span::styled(line.to_string(), heading_style)]);
        }
        return Line::from(vec![Span::styled(line.to_string(), base)]);
    }
    if lang == SyntaxLang::HtmlXml {
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut i = 0usize;
        let bytes = line.as_bytes();
        let tag_style = Style::default()
            .fg(theme.syntax_tag)
            .add_modifier(Modifier::BOLD);
        let attr_style = Style::default().fg(theme.syntax_attribute);
        while i < bytes.len() {
            if line[i..].starts_with("<!--") {
                spans.push(Span::styled(line[i..].to_string(), comment_style));
                break;
            }
            let ch = line[i..].chars().next().unwrap_or('\0');
            if ch == '<' {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap_or('\0');
                    i += c.len_utf8();
                    if c == '>' {
                        break;
                    }
                }
                let tag = &line[start..i];
                let mut parts = tag.split_whitespace();
                if let Some(head) = parts.next() {
                    spans.push(Span::styled(head.to_string(), tag_style));
                    for part in parts {
                        spans.push(Span::raw(" ".to_string()));
                        if let Some(eq_idx) = part.find('=') {
                            let (k, v) = part.split_at(eq_idx);
                            spans.push(Span::styled(k.to_string(), attr_style));
                            spans.push(Span::raw(v.to_string()));
                        } else {
                            spans.push(Span::styled(part.to_string(), attr_style));
                        }
                    }
                } else {
                    spans.push(Span::styled(tag.to_string(), tag_style));
                }
                continue;
            }
            if ch == '"' || ch == '\'' {
                let quote = ch;
                let start = i;
                i += ch.len_utf8();
                while i < bytes.len() {
                    let c = line[i..].chars().next().unwrap_or('\0');
                    i += c.len_utf8();
                    if c == quote {
                        break;
                    }
                }
                spans.push(Span::styled(line[start..i].to_string(), string_style));
                continue;
            }
            spans.push(Span::styled(ch.to_string(), base));
            i += ch.len_utf8();
        }
        return Line::from(spans);
    }

    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut bd = bracket_depth;
    let is_block_comment_lang = matches!(lang, SyntaxLang::Php | SyntaxLang::Css);

    // Heuristic for middle lines of multiline block comments in CSS/PHP.
    let trimmed = line.trim_start();
    if is_block_comment_lang && (trimmed.starts_with('*') || trimmed.starts_with("*/")) {
        return Line::from(vec![Span::styled(line.to_string(), comment_style)]);
    }
    if is_c_like(lang) {
        // The same heuristic, but `*p = 1;` is code: only ` * text`, a bare `*` and `*/` count.
        if trimmed == "*" || trimmed.starts_with("* ") || trimmed.starts_with("*/") {
            return Line::from(vec![Span::styled(line.to_string(), comment_style)]);
        }
        // Preprocessor directive: `#include`, `#define`, `# ifdef`, C# `#region`. The rest of
        // the line is highlighted as code, except the `<file>` of an include.
        if matches!(lang, SyntaxLang::C | SyntaxLang::Cpp | SyntaxLang::CSharp)
            && let Some(after_hash) = trimmed.strip_prefix('#')
        {
            let name = after_hash.trim_start();
            let name_len = name.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
            i = line.len() - name.len() + name_len;
            spans.push(Span::styled(line[..i].to_string(), heading_style));
            let rest = &line[i..];
            if &name[..name_len] == "include"
                && rest.trim_start().starts_with('<')
                && let Some(close) = rest.find('>')
            {
                let open = rest.len() - rest.trim_start().len();
                spans.push(Span::styled(rest[..open].to_string(), base));
                spans.push(Span::styled(rest[open..=close].to_string(), string_style));
                i += close + 1;
            }
        }
    }
    while i < bytes.len() {
        if let Some(comment) = comment_start_for_lang(lang) {
            // C has both forms: `//` is its toggle prefix, `/* */` is styled here too.
            if (comment == "/*" || is_c_like(lang)) && line[i..].starts_with("/*") {
                // Style only the block segment when it closes on this line.
                if let Some(close_rel) = line[i + 2..].find("*/") {
                    let end = i + 2 + close_rel + 2;
                    spans.push(Span::styled(line[i..end].to_string(), comment_style));
                    i = end;
                    continue;
                }
                spans.push(Span::styled(line[i..].to_string(), comment_style));
                break;
            } else if comment != "/*" && line[i..].starts_with(comment) {
                spans.push(Span::styled(line[i..].to_string(), comment_style));
                break;
            }
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        if ch == '"' || ch == '\'' {
            let quote = ch;
            let start = i;
            i += ch.len_utf8();
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap_or('\0');
                i += c.len_utf8();
                if c == '\\' && i < bytes.len() {
                    let escaped = line[i..].chars().next().unwrap_or('\0');
                    i += escaped.len_utf8();
                    continue;
                }
                if c == quote {
                    break;
                }
            }
            spans.push(Span::styled(line[start..i].to_string(), string_style));
            continue;
        }
        if ch.is_ascii_digit() {
            let start = i;
            i += ch.len_utf8();
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap_or('\0');
                // C-like: keep `0x1F`, `10UL` and `1.5f` as one number.
                if c.is_ascii_digit()
                    || c == '_'
                    || c == '.'
                    || (is_c_like(lang) && c.is_ascii_alphanumeric())
                    // C++ digit separator: `1'000'000`.
                    || (lang == SyntaxLang::Cpp
                        && c == '\''
                        && bytes.get(i + 1).is_some_and(u8::is_ascii_alphanumeric))
                {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            spans.push(Span::styled(line[start..i].to_string(), number_style));
            continue;
        }
        if is_ident_char(ch) {
            let start = i;
            i += ch.len_utf8();
            while i < bytes.len() {
                let c = line[i..].chars().next().unwrap_or('\0');
                if is_ident_char(c) {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            let token = &line[start..i];
            if is_keyword(lang, token) {
                spans.push(Span::styled(token.to_string(), keyword_style));
            } else {
                spans.push(Span::styled(token.to_string(), base));
            }
            continue;
        }
        if ch == '{' || ch == '(' || ch == '[' {
            let color = bracket_colors[(bd % 3) as usize];
            spans.push(Span::styled(ch.to_string(), Style::default().fg(color)));
            bd = bd.saturating_add(1);
        } else if ch == '}' || ch == ')' || ch == ']' {
            bd = bd.saturating_sub(1);
            let color = bracket_colors[(bd % 3) as usize];
            spans.push(Span::styled(ch.to_string(), Style::default().fg(color)));
        } else {
            spans.push(Span::styled(ch.to_string(), base));
        }
        i += ch.len_utf8();
    }
    Line::from(spans)
}
#[cfg(test)]
mod syntax_and_lang_tests {
    use super::*;
    use crate::util::{comment_prefix_for_path, leading_indent_bytes};
    use ratatui::style::Color;
    use std::path::Path;

    const BC: [Color; 3] = [
        Color::Rgb(210, 168, 75),
        Color::Rgb(176, 82, 204),
        Color::Rgb(0, 175, 215),
    ];

    fn create_test_theme() -> Theme {
        Theme {
            name: "test_theme".to_string(),
            theme_type: "dark".to_string(),
            bg: Color::Rgb(30, 30, 30),
            bg_alt: Color::Rgb(40, 40, 40),
            fg: Color::Rgb(220, 220, 220),
            fg_muted: Color::Rgb(100, 100, 120),
            border: Color::Rgb(100, 100, 100),
            accent: Color::Rgb(86, 156, 214),
            accent_secondary: Color::Rgb(206, 198, 130),
            selection: Color::Rgb(60, 60, 60),
            comment: Color::Rgb(100, 100, 120),
            syntax_string: Color::Rgb(156, 220, 140),
            syntax_number: Color::Rgb(181, 206, 168),
            syntax_tag: Color::Rgb(86, 156, 214),
            syntax_attribute: Color::Rgb(78, 201, 176),
            bracket_1: Color::Rgb(210, 168, 75),
            bracket_2: Color::Rgb(176, 82, 204),
            bracket_3: Color::Rgb(0, 175, 215),
            git_added: Color::Green,
            git_modified: Color::Yellow,
            git_deleted: Color::Red,
        }
    }

    #[test]
    fn test_syntax_lang_for_path_rust() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.rs"))),
            SyntaxLang::Rust
        );
    }

    #[test]
    fn test_syntax_lang_for_path_python() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.py"))),
            SyntaxLang::Python
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.pyi"))),
            SyntaxLang::Python
        );
    }

    #[test]
    fn test_syntax_lang_for_path_javascript_typescript() {
        for file in &[
            "test.js", "test.jsx", "test.ts", "test.tsx", "test.mjs", "test.cjs", "test.mts",
            "test.cts",
        ] {
            assert_eq!(
                syntax_lang_for_path(Some(Path::new(file))),
                SyntaxLang::JsTs,
                "Failed for {}",
                file
            );
        }
    }

    #[test]
    fn test_syntax_lang_for_path_go() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("main.go"))),
            SyntaxLang::Go
        );
    }

    #[test]
    fn test_syntax_lang_for_path_php() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("index.php"))),
            SyntaxLang::Php
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("page.phtml"))),
            SyntaxLang::Php
        );
    }

    #[test]
    fn test_syntax_lang_for_path_css() {
        for file in &["style.css", "app.scss", "design.sass", "theme.less"] {
            assert_eq!(
                syntax_lang_for_path(Some(Path::new(file))),
                SyntaxLang::Css,
                "Failed for {}",
                file
            );
        }
    }

    #[test]
    fn test_syntax_lang_for_path_html_xml() {
        for file in &[
            "index.html",
            "page.htm",
            "data.xml",
            "icon.svg",
            "doc.xhtml",
            "App.vue",
            "Component.svelte",
            "Page.astro",
            "page.jsp",
            "template.erb",
            "partial.hbs",
            "view.ejs",
        ] {
            assert_eq!(
                syntax_lang_for_path(Some(Path::new(file))),
                SyntaxLang::HtmlXml,
                "Failed for {}",
                file
            );
        }
    }

    #[test]
    fn test_syntax_lang_for_path_shell() {
        for file in &["script.sh", "init.bash", "setup.zsh", "run.fish", "env.ksh"] {
            assert_eq!(
                syntax_lang_for_path(Some(Path::new(file))),
                SyntaxLang::Shell,
                "Failed for {}",
                file
            );
        }
    }

    #[test]
    fn test_syntax_lang_for_path_json() {
        for file in &[
            "package.json",
            "config.jsonc",
            "Cargo.toml",
            "config.yaml",
            "data.yml",
        ] {
            assert_eq!(
                syntax_lang_for_path(Some(Path::new(file))),
                SyntaxLang::Json,
                "Failed for {}",
                file
            );
        }
    }

    #[test]
    fn test_syntax_lang_for_path_markdown() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("README.md"))),
            SyntaxLang::Markdown
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("NOTES.markdown"))),
            SyntaxLang::Markdown
        );
    }

    #[test]
    fn test_syntax_lang_for_path_unknown_extension() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.xyz"))),
            SyntaxLang::Plain
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.unknown"))),
            SyntaxLang::Plain
        );
    }

    #[test]
    fn test_syntax_lang_for_path_no_extension() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("Makefile"))),
            SyntaxLang::Plain
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("README"))),
            SyntaxLang::Plain
        );
    }

    #[test]
    fn test_syntax_lang_for_path_none() {
        assert_eq!(syntax_lang_for_path(None), SyntaxLang::Plain);
    }

    #[test]
    fn test_syntax_lang_for_path_case_insensitive() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.RS"))),
            SyntaxLang::Rust
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.PY"))),
            SyntaxLang::Python
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("test.HTML"))),
            SyntaxLang::HtmlXml
        );
    }

    #[test]
    fn test_is_ident_char_alphanumeric() {
        assert!(is_ident_char('a'));
        assert!(is_ident_char('z'));
        assert!(is_ident_char('A'));
        assert!(is_ident_char('Z'));
        assert!(is_ident_char('0'));
        assert!(is_ident_char('9'));
    }

    #[test]
    fn test_is_ident_char_underscore() {
        assert!(is_ident_char('_'));
    }

    #[test]
    fn test_is_ident_char_special_chars() {
        assert!(!is_ident_char('-'));
        assert!(!is_ident_char('.'));
        assert!(!is_ident_char('!'));
        assert!(!is_ident_char('@'));
        assert!(!is_ident_char(' '));
        assert!(!is_ident_char('\t'));
        assert!(!is_ident_char('\n'));
    }

    #[test]
    fn test_is_ident_char_unicode() {
        assert!(!is_ident_char('ñ'));
        assert!(!is_ident_char('ü'));
        assert!(!is_ident_char('中'));
        assert!(!is_ident_char('🦀'));
    }

    #[test]
    fn test_keywords_for_lang_rust() {
        let keywords = keywords_for_lang(SyntaxLang::Rust);
        assert!(!keywords.is_empty());
        assert!(keywords.contains(&"fn"));
        assert!(keywords.contains(&"let"));
        assert!(keywords.contains(&"mut"));
        assert!(keywords.contains(&"struct"));
        assert!(keywords.contains(&"enum"));
        assert!(keywords.contains(&"impl"));
    }

    #[test]
    fn test_keywords_for_lang_python() {
        let keywords = keywords_for_lang(SyntaxLang::Python);
        assert!(!keywords.is_empty());
        assert!(keywords.contains(&"def"));
        assert!(keywords.contains(&"class"));
        assert!(keywords.contains(&"import"));
        assert!(keywords.contains(&"None"));
        assert!(keywords.contains(&"True"));
        assert!(keywords.contains(&"False"));
    }

    #[test]
    fn test_keywords_for_lang_jsts() {
        let keywords = keywords_for_lang(SyntaxLang::JsTs);
        assert!(!keywords.is_empty());
        assert!(keywords.contains(&"function"));
        assert!(keywords.contains(&"const"));
        assert!(keywords.contains(&"let"));
        assert!(keywords.contains(&"async"));
        assert!(keywords.contains(&"await"));
    }

    #[test]
    fn test_keywords_for_lang_go() {
        let keywords = keywords_for_lang(SyntaxLang::Go);
        assert!(!keywords.is_empty());
        assert!(keywords.contains(&"package"));
        assert!(keywords.contains(&"func"));
        assert!(keywords.contains(&"go"));
        assert!(keywords.contains(&"defer"));
    }

    #[test]
    fn test_keywords_for_lang_no_keywords() {
        assert!(keywords_for_lang(SyntaxLang::HtmlXml).is_empty());
        assert!(keywords_for_lang(SyntaxLang::Json).is_empty());
        assert!(keywords_for_lang(SyntaxLang::Markdown).is_empty());
        assert!(keywords_for_lang(SyntaxLang::Plain).is_empty());
    }

    #[test]
    fn test_comment_start_for_lang_slash_slash() {
        assert_eq!(comment_start_for_lang(SyntaxLang::Rust), Some("//"));
        assert_eq!(comment_start_for_lang(SyntaxLang::JsTs), Some("//"));
        assert_eq!(comment_start_for_lang(SyntaxLang::Go), Some("//"));
    }

    fn c_line(line: &str) -> Vec<(String, Style)> {
        highlight_line(line, SyntaxLang::C, &create_test_theme(), 0, &BC)
            .spans
            .iter()
            .map(|s| (s.content.to_string(), s.style))
            .collect()
    }

    /// The style of the span that is exactly `text`.
    fn c_style(line: &str, text: &str) -> Style {
        let spans = c_line(line);
        spans
            .iter()
            .find(|(content, _)| content == text)
            .unwrap_or_else(|| panic!("no span {text:?} in {spans:?}"))
            .1
    }

    #[test]
    fn c_and_cpp_files_use_the_c_highlighter() {
        for file in &[
            "main.c", "util.h", "MAIN.C", "a.cc", "a.cpp", "a.cxx", "a.hpp", "a.hh", "a.hxx",
        ] {
            let c = file.to_ascii_lowercase().ends_with(".c") || file.ends_with(".h");
            assert_eq!(
                syntax_lang_for_path(Some(Path::new(file))),
                if c { SyntaxLang::C } else { SyntaxLang::Cpp },
                "{file}"
            );
            assert_eq!(
                comment_prefix_for_path(Path::new(file)),
                Some("//"),
                "{file}"
            );
        }
    }

    #[test]
    fn c_keywords_strings_chars_and_numbers_are_styled() {
        let theme = create_test_theme();
        let keyword = Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD);
        let string = Style::default().fg(theme.syntax_string);
        let number = Style::default().fg(theme.syntax_number);
        let base = Style::default().fg(theme.fg);
        let line = "static unsigned int n = 0x1F + 10UL; char c = 'a'; puts(\"hi\");";
        for word in ["static", "unsigned", "int", "char"] {
            assert_eq!(c_style(line, word), keyword, "{word}");
        }
        assert_eq!(c_style(line, "n"), base);
        assert_eq!(c_style(line, "puts"), base);
        assert_eq!(c_style(line, "0x1F"), number);
        assert_eq!(c_style(line, "10UL"), number);
        assert_eq!(c_style(line, "'a'"), string);
        assert_eq!(c_style(line, "\"hi\""), string);
        // The wider number rule is for C only.
        let go = highlight_line("x := 10UL", SyntaxLang::Go, &theme, 0, &BC);
        assert!(go.spans.iter().any(|s| s.content == "10"));
    }

    #[test]
    fn c_standard_keywords_are_styled() {
        let theme = create_test_theme();
        let keyword = Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD);
        let line =
            "_Static_assert(sizeof(_Atomic int) >= 4, \"int\"); _Bool ready = true; _BitInt(16) n;";
        for word in [
            "_Static_assert",
            "sizeof",
            "_Atomic",
            "_BitInt",
            "int",
            "_Bool",
            "true",
        ] {
            assert_eq!(c_style(line, word), keyword, "{word}");
        }
    }

    #[test]
    fn cpp_adds_its_keywords_to_the_c_ones() {
        let theme = create_test_theme();
        let keyword = Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD);
        let base = Style::default().fg(theme.fg);
        let style = |lang, line: &str, text: &str| {
            highlight_line(line, lang, &theme, 0, &BC)
                .spans
                .iter()
                .find(|s| s.content == text)
                .unwrap_or_else(|| panic!("no span {text:?} in {line:?}"))
                .style
        };
        let line = "template <typename T> class Box : public Base { virtual int get() const; };";
        for word in [
            "template", "typename", "class", "public", "virtual", "int", "const",
        ] {
            assert_eq!(style(SyntaxLang::Cpp, line, word), keyword, "{word}");
        }
        assert_eq!(style(SyntaxLang::Cpp, line, "Box"), base);
        // In C, `new` and `class` are ordinary names.
        let c_line = "struct node *new = class;";
        assert_eq!(style(SyntaxLang::C, c_line, "new"), base);
        assert_eq!(style(SyntaxLang::C, c_line, "class"), base);
        assert_eq!(style(SyntaxLang::C, c_line, "struct"), keyword);
        assert_eq!(style(SyntaxLang::Cpp, c_line, "new"), keyword);
        // C++ shares comments, directives and numbers with C.
        let comment = Style::default().fg(theme.comment);
        let number = Style::default().fg(theme.syntax_number);
        assert_eq!(
            style(SyntaxLang::Cpp, "x = /* one */ 0x1F;", "/* one */"),
            comment
        );
        assert_eq!(
            style(SyntaxLang::Cpp, "x = /* one */ 0x1F;", "0x1F"),
            number
        );
        assert_eq!(
            style(SyntaxLang::Cpp, "#include <vector>", "<vector>"),
            Style::default().fg(theme.syntax_string)
        );
        assert_eq!(comment_start_for_lang(SyntaxLang::Cpp), Some("//"));
    }

    #[test]
    fn cpp_digit_separators_stay_in_the_number() {
        let theme = create_test_theme();
        let number = Style::default().fg(theme.syntax_number);
        let string = Style::default().fg(theme.syntax_string);
        let spans = |lang, line: &str| -> Vec<(String, Style)> {
            highlight_line(line, lang, &theme, 0, &BC)
                .spans
                .iter()
                .map(|s| (s.content.to_string(), s.style))
                .collect()
        };
        let cpp = spans(SyntaxLang::Cpp, "int n = 1'000'000; char c = '1';");
        assert!(cpp.contains(&("1'000'000".to_string(), number)), "{cpp:?}");
        assert!(cpp.contains(&("'1'".to_string(), string)), "{cpp:?}");
        // A number right before a closing quote is not a separator.
        let cpp = spans(SyntaxLang::Cpp, "f(1') + 2");
        assert!(cpp.contains(&("1".to_string(), number)), "{cpp:?}");
        // C has no digit separator.
        let c = spans(SyntaxLang::C, "int n = 1'000'000;");
        assert!(!c.iter().any(|(text, _)| text == "1'000'000"), "{c:?}");
    }

    /// (file, language, a line of code, a keyword in it, a plain name in it, a comment)
    const MORE_LANGS: &[(&str, SyntaxLang, &str, &str, &str, &str)] = &[
        (
            "A.java",
            SyntaxLang::Java,
            "public final class Box extends Base {",
            "extends",
            "Box",
            "// note",
        ),
        (
            "A.cs",
            SyntaxLang::CSharp,
            "internal sealed class Box : Base {",
            "sealed",
            "Box",
            "// note",
        ),
        (
            "a.kt",
            SyntaxLang::Kotlin,
            "suspend fun load(id: Int): Box {",
            "suspend",
            "load",
            "// note",
        ),
        (
            "a.kts",
            SyntaxLang::Kotlin,
            "val box = Box()",
            "val",
            "box",
            "// note",
        ),
        (
            "a.swift",
            SyntaxLang::Swift,
            "guard let box = find(id) else {",
            "guard",
            "box",
            "// note",
        ),
        (
            "a.scala",
            SyntaxLang::Scala,
            "sealed trait Shape extends Base {",
            "trait",
            "Shape",
            "// note",
        ),
        (
            "a.zig",
            SyntaxLang::Zig,
            "pub fn main() void {",
            "pub",
            "main",
            "// note",
        ),
        (
            "a.dart",
            SyntaxLang::Dart,
            "final box = await load(id);",
            "await",
            "box",
            "// note",
        ),
        (
            "a.rb",
            SyntaxLang::Ruby,
            "def load(id) unless ready",
            "unless",
            "load",
            "# note",
        ),
        (
            "a.lua",
            SyntaxLang::Lua,
            "local function load(id)",
            "local",
            "load",
            "-- note",
        ),
        (
            "a.sql",
            SyntaxLang::Sql,
            "select name from users",
            "select",
            "users",
            "-- note",
        ),
    ];

    fn span_style(lang: SyntaxLang, line: &str, text: &str) -> Style {
        highlight_line(line, lang, &create_test_theme(), 0, &BC)
            .spans
            .iter()
            .find(|s| s.content == text)
            .unwrap_or_else(|| panic!("no span {text:?} in {line:?}"))
            .style
    }

    #[test]
    fn more_languages_have_keywords_and_comments() {
        let theme = create_test_theme();
        let keyword = Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD);
        let base = Style::default().fg(theme.fg);
        let comment = Style::default().fg(theme.comment);
        for (file, lang, code, word, name, note) in MORE_LANGS {
            assert_eq!(syntax_lang_for_path(Some(Path::new(file))), *lang, "{file}");
            let prefix = note.split(' ').next().expect("prefix");
            assert_eq!(
                comment_prefix_for_path(Path::new(file)),
                Some(prefix),
                "{file}"
            );
            let line = format!("{code} {note}");
            assert_eq!(span_style(*lang, &line, word), keyword, "{file} {word}");
            assert_eq!(span_style(*lang, &line, name), base, "{file} {name}");
            assert_eq!(span_style(*lang, &line, note), comment, "{file} {note}");
            // A comment mark inside a string is not a comment.
            let quoted = format!("x = \"{note}\"");
            assert_eq!(
                span_style(*lang, &quoted, &format!("\"{note}\"")),
                Style::default().fg(theme.syntax_string),
                "{file}"
            );
        }
    }

    #[test]
    fn c_like_languages_share_block_comments_and_numbers() {
        let theme = create_test_theme();
        let comment = Style::default().fg(theme.comment);
        let number = Style::default().fg(theme.syntax_number);
        for lang in [
            SyntaxLang::Java,
            SyntaxLang::CSharp,
            SyntaxLang::Kotlin,
            SyntaxLang::Swift,
            SyntaxLang::Scala,
            SyntaxLang::Zig,
            SyntaxLang::Dart,
        ] {
            assert!(is_c_like(lang));
            let line = "x = /* one */ 0x1F + 10L;";
            assert_eq!(span_style(lang, line, "/* one */"), comment, "{lang:?}");
            assert_eq!(span_style(lang, line, "0x1F"), number, "{lang:?}");
            assert_eq!(span_style(lang, line, "10L"), number, "{lang:?}");
            assert_eq!(span_style(lang, " * doc line", " * doc line"), comment);
        }
        // Not for the others: `10L` splits and `/*` is not a comment.
        for lang in [SyntaxLang::Ruby, SyntaxLang::Lua, SyntaxLang::Sql] {
            assert!(!is_c_like(lang));
            assert_eq!(span_style(lang, "x = 10L", "10"), number, "{lang:?}");
        }
    }

    #[test]
    fn sql_keywords_match_in_any_case() {
        let theme = create_test_theme();
        let keyword = Style::default()
            .fg(theme.accent)
            .add_modifier(Modifier::BOLD);
        let line = "SELECT name From users where id = 1 -- one row";
        for word in ["SELECT", "From", "where"] {
            assert_eq!(span_style(SyntaxLang::Sql, line, word), keyword, "{word}");
        }
        assert_eq!(
            span_style(SyntaxLang::Sql, line, "name"),
            Style::default().fg(theme.fg)
        );
        // Other languages stay case sensitive.
        assert_eq!(
            span_style(SyntaxLang::Lua, "LOCAL x", "LOCAL"),
            Style::default().fg(theme.fg)
        );
    }

    #[test]
    fn directives_are_for_c_cpp_and_csharp_only() {
        let theme = create_test_theme();
        let directive = Style::default()
            .fg(theme.syntax_tag)
            .add_modifier(Modifier::BOLD);
        assert_eq!(
            span_style(SyntaxLang::CSharp, "#region Helpers", "#region"),
            directive
        );
        for lang in [SyntaxLang::Java, SyntaxLang::Kotlin, SyntaxLang::Zig] {
            let line = highlight_line("#region Helpers", lang, &theme, 0, &BC);
            assert!(line.spans.iter().all(|s| s.style != directive), "{lang:?}");
        }
    }

    #[test]
    fn every_keyword_list_is_free_of_duplicates() {
        for (_, lang, ..) in MORE_LANGS {
            let words = keywords_for_lang(*lang);
            assert!(!words.is_empty());
            let unique: std::collections::HashSet<_> = words.iter().collect();
            assert_eq!(unique.len(), words.len(), "{lang:?}");
        }
        let cpp = keywords_for_lang(SyntaxLang::Cpp);
        for word in keywords_for_lang(SyntaxLang::C) {
            assert!(cpp.contains(word), "{word}");
        }
        let unique: std::collections::HashSet<_> = cpp.iter().collect();
        assert_eq!(unique.len(), cpp.len());
    }

    #[test]
    fn c_comments_are_styled_in_both_forms() {
        let comment = Style::default().fg(create_test_theme().comment);
        assert_eq!(c_style("x = 1; // set x", "// set x"), comment);
        assert_eq!(c_style("x = /* one */ 1;", "/* one */"), comment);
        assert_ne!(c_style("x = /* one */ 1;", "1"), comment);
        assert_eq!(c_style("/* open", "/* open"), comment);
        for line in [" * middle of a block", " *", " */"] {
            assert_eq!(c_line(line), vec![(line.to_string(), comment)], "{line}");
        }
    }

    #[test]
    fn c_pointer_lines_are_not_comments() {
        let comment = Style::default().fg(create_test_theme().comment);
        for line in ["*p = 1;", "    *out++ = c;", "**pp = NULL;"] {
            assert!(
                c_line(line).iter().all(|(_, style)| *style != comment),
                "{line}"
            );
        }
    }

    #[test]
    fn c_preprocessor_lines_are_styled() {
        let theme = create_test_theme();
        let directive = Style::default()
            .fg(theme.syntax_tag)
            .add_modifier(Modifier::BOLD);
        let string = Style::default().fg(theme.syntax_string);
        let number = Style::default().fg(theme.syntax_number);
        let comment = Style::default().fg(theme.comment);

        assert_eq!(c_style("#include <stdio.h>", "#include"), directive);
        assert_eq!(c_style("#include <stdio.h>", "<stdio.h>"), string);
        assert_eq!(c_style("#include \"util.h\"", "\"util.h\""), string);
        assert_eq!(c_style("#define MAX 64 // cap", "#define"), directive);
        assert_eq!(c_style("#define MAX 64 // cap", "64"), number);
        assert_eq!(c_style("#define MAX 64 // cap", "// cap"), comment);
        assert_eq!(c_style("  #  ifdef DEBUG", "  #  ifdef"), directive);
        assert_eq!(c_style("#endif", "#endif"), directive);
        assert_eq!(c_style("#", "#"), directive);
        // Every line keeps all of its text.
        for line in ["#include <stdio.h> // io", "#include <broken", "#if a < b"] {
            let text: String = c_line(line).into_iter().map(|(t, _)| t).collect();
            assert_eq!(text, line);
        }
        // Not a directive in other languages.
        let rust = highlight_line("#include <x>", SyntaxLang::Rust, &theme, 0, &BC);
        assert!(rust.spans.iter().all(|s| s.style != directive));
    }

    #[test]
    fn test_comment_start_for_lang_hash() {
        assert_eq!(comment_start_for_lang(SyntaxLang::Python), Some("#"));
        assert_eq!(comment_start_for_lang(SyntaxLang::Shell), Some("#"));
    }

    #[test]
    fn test_comment_start_for_lang_slash_star() {
        assert_eq!(comment_start_for_lang(SyntaxLang::Php), Some("/*"));
        assert_eq!(comment_start_for_lang(SyntaxLang::Css), Some("/*"));
    }

    #[test]
    fn test_comment_start_for_lang_no_comment() {
        assert_eq!(comment_start_for_lang(SyntaxLang::HtmlXml), None);
        assert_eq!(comment_start_for_lang(SyntaxLang::Json), None);
        assert_eq!(comment_start_for_lang(SyntaxLang::Markdown), None);
        assert_eq!(comment_start_for_lang(SyntaxLang::Plain), None);
    }

    #[test]
    fn test_comment_prefix_for_path_slash_slash() {
        for file in &[
            "test.rs",
            "test.js",
            "test.ts",
            "test.go",
            "test.java",
            "test.c",
            "test.cpp",
            "test.cs",
            "test.swift",
        ] {
            assert_eq!(
                comment_prefix_for_path(Path::new(file)),
                Some("//"),
                "Failed for {}",
                file
            );
        }
    }

    #[test]
    fn test_comment_prefix_for_path_hash() {
        for file in &[
            "test.py",
            "test.sh",
            "test.bash",
            "test.zsh",
            "config.yaml",
            "config.yml",
            "Cargo.toml",
            "test.rb",
        ] {
            assert_eq!(
                comment_prefix_for_path(Path::new(file)),
                Some("#"),
                "Failed for {}",
                file
            );
        }
    }

    #[test]
    fn test_comment_prefix_for_path_html_not_supported() {
        // comment_prefix_for_path doesn't handle html/xml
        assert_eq!(comment_prefix_for_path(Path::new("index.html")), None);
        assert_eq!(comment_prefix_for_path(Path::new("data.xml")), None);
    }

    #[test]
    fn test_comment_prefix_for_path_unknown() {
        assert_eq!(comment_prefix_for_path(Path::new("Makefile")), None);
        assert_eq!(comment_prefix_for_path(Path::new("test.xyz")), None);
    }

    #[test]
    fn test_leading_indent_bytes_no_indent() {
        assert_eq!(leading_indent_bytes("hello world"), 0);
        assert_eq!(leading_indent_bytes("fn main() {"), 0);
    }

    #[test]
    fn test_leading_indent_bytes_spaces() {
        assert_eq!(leading_indent_bytes("  hello"), 2);
        assert_eq!(leading_indent_bytes("    fn test() {"), 4);
        assert_eq!(leading_indent_bytes("        nested"), 8);
    }

    #[test]
    fn test_leading_indent_bytes_tabs() {
        assert_eq!(leading_indent_bytes("\thello"), 1);
        assert_eq!(leading_indent_bytes("\t\tfn test() {"), 2);
    }

    #[test]
    fn test_leading_indent_bytes_mixed() {
        assert_eq!(leading_indent_bytes("\t  hello"), 3);
        assert_eq!(leading_indent_bytes("  \t  fn"), 5);
    }

    #[test]
    fn test_leading_indent_bytes_empty_and_whitespace() {
        assert_eq!(leading_indent_bytes(""), 0);
        assert_eq!(leading_indent_bytes("    "), 4);
        assert_eq!(leading_indent_bytes("\t\t"), 2);
    }

    #[test]
    fn test_highlight_line_plain() {
        let theme = create_test_theme();
        let result = highlight_line("this is plain text", SyntaxLang::Plain, &theme, 0, &BC);
        assert!(!result.spans.is_empty());
    }

    #[test]
    fn test_highlight_line_rust_keyword() {
        let theme = create_test_theme();
        let result = highlight_line("fn main() {", SyntaxLang::Rust, &theme, 0, &BC);
        assert!(!result.spans.is_empty());
    }

    #[test]
    fn test_highlight_line_rust_comment() {
        let theme = create_test_theme();
        let result = highlight_line("// this is a comment", SyntaxLang::Rust, &theme, 0, &BC);
        assert!(!result.spans.is_empty());
    }

    #[test]
    fn test_highlight_line_rust_string() {
        let theme = create_test_theme();
        let result = highlight_line(
            r#"let s = "hello world";"#,
            SyntaxLang::Rust,
            &theme,
            0,
            &BC,
        );
        assert!(!result.spans.is_empty());
    }

    #[test]
    fn test_highlight_line_python() {
        let theme = create_test_theme();
        assert!(
            !highlight_line("def hello():", SyntaxLang::Python, &theme, 0, &BC)
                .spans
                .is_empty()
        );
        assert!(
            !highlight_line("# comment", SyntaxLang::Python, &theme, 0, &BC)
                .spans
                .is_empty()
        );
    }

    #[test]
    fn test_highlight_line_js_go_shell_css_php() {
        let theme = create_test_theme();
        assert!(
            !highlight_line("function test() {", SyntaxLang::JsTs, &theme, 0, &BC)
                .spans
                .is_empty()
        );
        assert!(
            !highlight_line("package main", SyntaxLang::Go, &theme, 0, &BC)
                .spans
                .is_empty()
        );
        assert!(
            !highlight_line("if [ -f file ]; then", SyntaxLang::Shell, &theme, 0, &BC)
                .spans
                .is_empty()
        );
        assert!(
            !highlight_line("  display: flex;", SyntaxLang::Css, &theme, 0, &BC)
                .spans
                .is_empty()
        );
        assert!(
            !highlight_line("function test() {", SyntaxLang::Php, &theme, 0, &BC)
                .spans
                .is_empty()
        );
    }

    #[test]
    fn test_highlight_line_markdown() {
        let theme = create_test_theme();
        assert!(
            !highlight_line("# Heading 1", SyntaxLang::Markdown, &theme, 0, &BC)
                .spans
                .is_empty()
        );
        assert!(
            !highlight_line("Normal text", SyntaxLang::Markdown, &theme, 0, &BC)
                .spans
                .is_empty()
        );
    }

    #[test]
    fn test_highlight_line_html() {
        let theme = create_test_theme();
        assert!(
            !highlight_line(
                "<div class=\"container\">",
                SyntaxLang::HtmlXml,
                &theme,
                0,
                &BC
            )
            .spans
            .is_empty()
        );
        assert!(
            !highlight_line("<!-- comment -->", SyntaxLang::HtmlXml, &theme, 0, &BC)
                .spans
                .is_empty()
        );
    }

    #[test]
    fn test_syntax_lang_multiple_dots() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("my.test.file.rs"))),
            SyntaxLang::Rust
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("config.test.json"))),
            SyntaxLang::Json
        );
    }

    #[test]
    fn test_syntax_lang_path_with_directories() {
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("src/main.rs"))),
            SyntaxLang::Rust
        );
        assert_eq!(
            syntax_lang_for_path(Some(Path::new("/usr/bin/script.py"))),
            SyntaxLang::Python
        );
    }

    #[test]
    fn test_keywords_uniqueness() {
        let rust_keywords = keywords_for_lang(SyntaxLang::Rust);
        let mut seen = std::collections::HashSet::new();
        for keyword in rust_keywords {
            assert!(seen.insert(keyword), "Duplicate keyword: {}", keyword);
        }
    }

    #[test]
    fn test_bracket_pair_colorization() {
        let theme = create_test_theme();
        let bc = [theme.bracket_1, theme.bracket_2, theme.bracket_3];
        // "{ ( ) }" — { at depth 0, ( at depth 1, ) at depth 1, } at depth 0
        let result = highlight_line("{ ( ) }", SyntaxLang::Rust, &theme, 0, &bc);
        let bracket_spans: Vec<_> = result
            .spans
            .iter()
            .filter(|s| matches!(s.content.as_ref(), "{" | "}" | "(" | ")"))
            .collect();
        assert_eq!(bracket_spans.len(), 4);
        // { and } should both be depth 0 → bracket_1 color
        let open_brace = bracket_spans[0].style.fg;
        let close_brace = bracket_spans[3].style.fg;
        assert_eq!(
            open_brace, close_brace,
            "matching brackets should have same color"
        );
        assert_eq!(open_brace, Some(theme.bracket_1));
        // ( and ) should both be depth 1 → bracket_2 color
        let open_paren = bracket_spans[1].style.fg;
        let close_paren = bracket_spans[2].style.fg;
        assert_eq!(
            open_paren, close_paren,
            "matching brackets should have same color"
        );
        assert_eq!(open_paren, Some(theme.bracket_2));
        // Different depths should differ
        assert_ne!(
            open_brace, open_paren,
            "different depth brackets should have different colors"
        );
    }
}
