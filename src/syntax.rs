//! Syntax highlighting for the snippets in the 生成代码 window.
//!
//! The generators in [`crate::codegen`] only produce text, so this module turns
//! each line into coloured spans. It is deliberately small: a handful of
//! language families (C-like, scripting, shell, OCaml and raw HTTP), enough to
//! colour every snippet the window can show. Everything is pure and covered by
//! tests, including the invariant that the spans always rebuild the input line.

/// The colour class of one span of code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Token {
    Plain,
    Keyword,
    Type,
    String,
    Number,
    Comment,
    Function,
    Variable,
    Property,
    Operator,
    Punctuation,
}

/// A run of characters that share one colour.
pub type Span = (String, Token);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Language {
    C,
    Cpp,
    Go,
    Http,
    JavaScript,
    Php,
    Ruby,
    R,
    Dart,
    Shell,
    Java,
    Swift,
    Python,
    CSharp,
    ObjectiveC,
    Ocaml,
}

impl Language {
    fn from_name(name: &str) -> Self {
        match name {
            "C" => Self::C,
            "C++" => Self::Cpp,
            "Go" => Self::Go,
            "HTTP" => Self::Http,
            "JavaScript" => Self::JavaScript,
            "PHP" => Self::Php,
            "Ruby" => Self::Ruby,
            "R" => Self::R,
            "Dart" => Self::Dart,
            "Shell" => Self::Shell,
            "Java" => Self::Java,
            "Swift" => Self::Swift,
            "Python" => Self::Python,
            "C#" => Self::CSharp,
            "Objective-C" => Self::ObjectiveC,
            "OCaml" => Self::Ocaml,
            _ => Self::Shell,
        }
    }
}

struct Dialect {
    /// `//`, `#` and so on; the first one that matches at the cursor wins.
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    keywords: &'static [&'static str],
    types: &'static [&'static str],
    /// Commands such as `curl` and `Invoke-RestMethod`.
    commands: &'static [&'static str],
    /// `#include` lines in C and C++.
    preprocessor: bool,
    /// Single-quoted text is raw, so backslashes do not escape inside it.
    raw_single_quote: bool,
    /// `$name` in shell and PHP.
    dollar_variables: bool,
    /// `.method` member names and object keys before a colon.
    properties: bool,
    /// Upper-case identifiers are types (`CURL`, `HttpClient`, `URLSession`).
    upper_case_types: bool,
    /// Backtick starts a string (JavaScript, Go, shell).
    backtick_strings: bool,
    /// OCaml's `(* … *)` comments can span lines.
    ocaml_comments: bool,
}

const C_KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "const",
    "continue",
    "default",
    "do",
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
    "class",
    "namespace",
    "template",
    "using",
    "public",
    "private",
    "protected",
    "new",
    "delete",
    "nullptr",
    "bool",
    "true",
    "false",
    "this",
    "operator",
];

const JS_KEYWORDS: &[&str] = &[
    "const",
    "let",
    "var",
    "function",
    "return",
    "await",
    "async",
    "new",
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "class",
    "extends",
    "import",
    "from",
    "export",
    "default",
    "try",
    "catch",
    "finally",
    "throw",
    "typeof",
    "instanceof",
    "in",
    "of",
    "this",
    "null",
    "undefined",
    "true",
    "false",
];

const PY_KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield", "True",
    "False", "None",
];

const RUBY_KEYWORDS: &[&str] = &[
    "begin", "break", "case", "class", "def", "do", "else", "elsif", "end", "ensure", "for", "if",
    "in", "module", "next", "nil", "not", "or", "redo", "rescue", "retry", "return", "self",
    "super", "then", "undef", "unless", "until", "when", "while", "yield", "require", "true",
    "false",
];

const R_KEYWORDS: &[&str] = &[
    "function", "if", "else", "for", "while", "repeat", "break", "next", "return", "library",
    "require", "TRUE", "FALSE", "NULL", "NA", "in",
];

const PHP_KEYWORDS: &[&str] = &[
    "function",
    "return",
    "if",
    "else",
    "elseif",
    "foreach",
    "for",
    "while",
    "echo",
    "new",
    "class",
    "public",
    "private",
    "protected",
    "static",
    "use",
    "namespace",
    "true",
    "false",
    "null",
    "array",
    "isset",
    "unset",
    "as",
    "try",
    "catch",
    "finally",
    "throw",
];

const GO_KEYWORDS: &[&str] = &[
    "package",
    "import",
    "func",
    "return",
    "var",
    "const",
    "type",
    "struct",
    "interface",
    "map",
    "chan",
    "go",
    "defer",
    "if",
    "else",
    "for",
    "range",
    "switch",
    "case",
    "default",
    "break",
    "continue",
    "fallthrough",
    "select",
    "nil",
    "true",
    "false",
    "make",
    "new",
    "len",
    "append",
];

const JAVA_KEYWORDS: &[&str] = &[
    "public",
    "private",
    "protected",
    "class",
    "interface",
    "extends",
    "implements",
    "new",
    "return",
    "void",
    "int",
    "long",
    "double",
    "float",
    "boolean",
    "char",
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "try",
    "catch",
    "finally",
    "throw",
    "throws",
    "static",
    "final",
    "import",
    "package",
    "this",
    "super",
    "null",
    "true",
    "false",
];

const SWIFT_KEYWORDS: &[&str] = &[
    "import",
    "var",
    "let",
    "func",
    "return",
    "if",
    "else",
    "guard",
    "for",
    "while",
    "repeat",
    "switch",
    "case",
    "default",
    "break",
    "continue",
    "struct",
    "class",
    "enum",
    "protocol",
    "extension",
    "init",
    "deinit",
    "self",
    "nil",
    "true",
    "false",
    "try",
    "await",
    "async",
    "throw",
    "throws",
    "do",
    "catch",
    "in",
];

const CSHARP_KEYWORDS: &[&str] = &[
    "using",
    "namespace",
    "class",
    "public",
    "private",
    "protected",
    "static",
    "void",
    "var",
    "new",
    "return",
    "if",
    "else",
    "for",
    "foreach",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "try",
    "catch",
    "finally",
    "throw",
    "async",
    "await",
    "string",
    "int",
    "bool",
    "true",
    "false",
    "null",
    "this",
    "base",
    "get",
    "set",
];

const DART_KEYWORDS: &[&str] = &[
    "import",
    "final",
    "var",
    "const",
    "void",
    "int",
    "double",
    "String",
    "bool",
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "return",
    "class",
    "extends",
    "implements",
    "new",
    "await",
    "async",
    "true",
    "false",
    "null",
];

const OBJC_KEYWORDS: &[&str] = &[
    "if",
    "else",
    "return",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "interface",
    "end",
    "implementation",
    "property",
    "synthesize",
    "nil",
    "YES",
    "NO",
    "self",
    "super",
    "import",
];

const OCAML_KEYWORDS: &[&str] = &[
    "let", "in", "match", "with", "function", "fun", "type", "module", "open", "if", "then",
    "else", "begin", "end", "for", "while", "do", "done", "rec", "mutable", "true", "false", "and",
    "or", "not", "as", "of", "Printf",
];

const SHELL_KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "do", "done", "while", "function", "in", "export",
];

const SHELL_COMMANDS: &[&str] = &[
    "curl",
    "wget",
    "http",
    "Invoke-RestMethod",
    "echo",
    "Set-ExecutionPolicy",
];

fn dialect(language: Language) -> Dialect {
    let c_like = Dialect {
        line_comments: &["//"],
        block_comment: Some(("/*", "*/")),
        quotes: &['"', '\''],
        keywords: C_KEYWORDS,
        types: &[],
        commands: &[],
        preprocessor: false,
        raw_single_quote: false,
        dollar_variables: false,
        properties: true,
        upper_case_types: true,
        backtick_strings: false,
        ocaml_comments: false,
    };
    match language {
        Language::C | Language::Cpp => Dialect {
            preprocessor: true,
            ..c_like
        },
        Language::Java => Dialect {
            keywords: JAVA_KEYWORDS,
            ..c_like
        },
        Language::CSharp => Dialect {
            keywords: CSHARP_KEYWORDS,
            ..c_like
        },
        Language::Swift => Dialect {
            keywords: SWIFT_KEYWORDS,
            ..c_like
        },
        Language::Dart => Dialect {
            keywords: DART_KEYWORDS,
            ..c_like
        },
        Language::ObjectiveC => Dialect {
            keywords: OBJC_KEYWORDS,
            dollar_variables: false,
            ..c_like
        },
        Language::JavaScript => Dialect {
            keywords: JS_KEYWORDS,
            types: &["Promise", "JSON", "Math", "Object", "Array"],
            upper_case_types: false,
            backtick_strings: true,
            ..c_like
        },
        Language::Go => Dialect {
            keywords: GO_KEYWORDS,
            backtick_strings: true,
            raw_single_quote: true,
            ..c_like
        },
        Language::Python => Dialect {
            line_comments: &["#"],
            block_comment: None,
            quotes: &['"', '\''],
            keywords: PY_KEYWORDS,
            types: &[],
            commands: &[],
            preprocessor: false,
            raw_single_quote: false,
            dollar_variables: false,
            properties: true,
            upper_case_types: false,
            backtick_strings: false,
            ocaml_comments: false,
        },
        Language::Ruby => Dialect {
            line_comments: &["#"],
            block_comment: None,
            quotes: &['"', '\''],
            keywords: RUBY_KEYWORDS,
            types: &[],
            commands: &[],
            preprocessor: false,
            raw_single_quote: false,
            dollar_variables: false,
            properties: true,
            upper_case_types: true,
            backtick_strings: false,
            ocaml_comments: false,
        },
        Language::R => Dialect {
            line_comments: &["#"],
            block_comment: None,
            quotes: &['"', '\''],
            keywords: R_KEYWORDS,
            types: &[],
            commands: &[],
            preprocessor: false,
            raw_single_quote: false,
            dollar_variables: false,
            properties: true,
            upper_case_types: false,
            backtick_strings: false,
            ocaml_comments: false,
        },
        Language::Php => Dialect {
            line_comments: &["//", "#"],
            block_comment: Some(("/*", "*/")),
            quotes: &['"', '\''],
            keywords: PHP_KEYWORDS,
            types: &[],
            commands: &[],
            preprocessor: false,
            raw_single_quote: false,
            dollar_variables: true,
            properties: true,
            upper_case_types: true,
            backtick_strings: false,
            ocaml_comments: false,
        },
        Language::Shell => Dialect {
            line_comments: &["#"],
            block_comment: None,
            quotes: &['"', '\''],
            keywords: SHELL_KEYWORDS,
            types: &[],
            commands: SHELL_COMMANDS,
            preprocessor: false,
            raw_single_quote: true,
            dollar_variables: true,
            properties: false,
            upper_case_types: false,
            backtick_strings: true,
            ocaml_comments: false,
        },
        Language::Ocaml => Dialect {
            line_comments: &[],
            block_comment: None,
            quotes: &['"'],
            keywords: OCAML_KEYWORDS,
            types: &["int", "string", "bool", "list", "option", "unit"],
            commands: &[],
            preprocessor: false,
            raw_single_quote: false,
            dollar_variables: false,
            properties: false,
            upper_case_types: true,
            backtick_strings: false,
            ocaml_comments: true,
        },
        Language::Http => Dialect {
            line_comments: &[],
            block_comment: None,
            quotes: &[],
            keywords: &[],
            types: &[],
            commands: &[],
            preprocessor: false,
            raw_single_quote: false,
            dollar_variables: false,
            properties: false,
            upper_case_types: false,
            backtick_strings: false,
            ocaml_comments: false,
        },
    }
}

/// Colour every line of `code` for the language named in the 生成代码 list.
pub fn highlight(language: &str, code: &str) -> Vec<Vec<Span>> {
    let language = Language::from_name(language);
    if language == Language::Http {
        return highlight_http(code);
    }
    let dialect = dialect(language);
    let mut state = State::default();
    code.lines()
        .map(|line| highlight_line(&dialect, line, &mut state))
        .collect()
}

#[derive(Default)]
struct State {
    block_in_ocaml: bool,
    block_end: Option<&'static str>,
    triple_quote: Option<char>,
}

fn highlight_line(dialect: &Dialect, line: &str, state: &mut State) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<Span> = Vec::new();
    let mut pending = String::new();
    let mut i = 0;
    let first_non_space = chars.iter().position(|c| !c.is_whitespace()).unwrap_or(0);

    // Finish a comment started on an earlier line.
    if let Some(end) = state.block_end {
        if let Some(position) = find(&chars, 0, end) {
            let stop = position + end.chars().count();
            let text: String = chars[..stop].iter().collect();
            push(&mut out, Token::Comment, text, &mut pending);
            i = stop;
            state.block_end = None;
        } else {
            push(
                &mut out,
                Token::Comment,
                chars.iter().collect(),
                &mut pending,
            );
            return out;
        }
    }
    if state.block_in_ocaml {
        if let Some(position) = find(&chars, i, "*)") {
            let stop = position + 2;
            let text: String = chars[i..stop].iter().collect();
            push(&mut out, Token::Comment, text, &mut pending);
            i = stop;
            state.block_in_ocaml = false;
        } else {
            push(
                &mut out,
                Token::Comment,
                chars[i..].iter().collect(),
                &mut pending,
            );
            return out;
        }
    }

    while i < chars.len() {
        let c = chars[i];

        if c.is_whitespace() {
            pending.push(c);
            i += 1;
            continue;
        }

        // A string that has not been closed on this line ends the line for
        // highlighting purposes; the rest is string text.
        if let Some(quote) = state.triple_quote {
            let marker: String = std::iter::repeat(quote).take(3).collect();
            let (text, stop) = take_until(&chars, i, &marker, true);
            push_with_variables(&mut out, Token::String, &text, &mut pending);
            i = stop;
            if text.ends_with(&marker) {
                state.triple_quote = None;
            }
            continue;
        }

        // Comments.
        let mut handled = false;
        for marker in dialect.line_comments {
            if starts(&chars, i, marker) {
                let text: String = chars[i..].iter().collect();
                push(&mut out, Token::Comment, text, &mut pending);
                return out;
            }
        }
        if let Some((start, end)) = dialect.block_comment {
            if starts(&chars, i, start) {
                if let Some(position) = find(&chars, i + start.chars().count(), end) {
                    let stop = position + end.chars().count();
                    let text: String = chars[i..stop].iter().collect();
                    push(&mut out, Token::Comment, text, &mut pending);
                    i = stop;
                } else {
                    push(
                        &mut out,
                        Token::Comment,
                        chars[i..].iter().collect(),
                        &mut pending,
                    );
                    state.block_end = Some(end);
                    return out;
                }
                handled = true;
            }
        }
        if handled {
            continue;
        }
        if dialect.ocaml_comments && starts(&chars, i, "(*") {
            if let Some(position) = find(&chars, i + 2, "*)") {
                let stop = position + 2;
                let text: String = chars[i..stop].iter().collect();
                push(&mut out, Token::Comment, text, &mut pending);
                i = stop;
            } else {
                push(
                    &mut out,
                    Token::Comment,
                    chars[i..].iter().collect(),
                    &mut pending,
                );
                state.block_in_ocaml = true;
                return out;
            }
            continue;
        }

        // `#include <curl/curl.h>` on its own line.
        if dialect.preprocessor && c == '#' && i == first_non_space {
            let mut end = i + 1;
            while end < chars.len() && !chars[end].is_whitespace() {
                end += 1;
            }
            push(
                &mut out,
                Token::Keyword,
                chars[i..end].iter().collect(),
                &mut pending,
            );
            i = end;
            // The header name in angle brackets.
            while i < chars.len() && chars[i].is_whitespace() {
                pending.push(chars[i]);
                i += 1;
            }
            if i < chars.len() && chars[i] == '<' {
                let start = i;
                while i < chars.len() && chars[i] != '>' {
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                }
                push(
                    &mut out,
                    Token::String,
                    chars[start..i].iter().collect(),
                    &mut pending,
                );
            }
            continue;
        }

        // Strings, with `{{variable}}` runs picked out inside them.
        if dialect.quotes.contains(&c) || (dialect.backtick_strings && c == '`') {
            // Python's triple-quoted strings may span lines.
            if c == '"' || c == '\'' {
                let marker: String = std::iter::repeat(c).take(3).collect();
                if starts(&chars, i, &marker) {
                    let (text, stop) = take_string(&chars, i, c, &marker, true);
                    push_with_variables(&mut out, Token::String, &text, &mut pending);
                    i = stop;
                    if !text.ends_with(&marker) {
                        state.triple_quote = Some(c);
                    }
                    continue;
                }
            }
            let raw = c == '\'' && dialect.raw_single_quote;
            let (text, stop) = take_string(&chars, i, c, &c.to_string(), raw);
            push_with_variables(&mut out, Token::String, &text, &mut pending);
            i = stop;
            continue;
        }

        // `$name` and `${name}`.
        if dialect.dollar_variables && c == '$' {
            let mut end = i + 1;
            if end < chars.len() && chars[end] == '{' {
                end += 1;
                while end < chars.len() && chars[end] != '}' {
                    end += 1;
                }
                if end < chars.len() {
                    end += 1;
                }
            } else {
                while end < chars.len()
                    && (chars[end].is_alphanumeric() || chars[end] == '_' || chars[end] == ':')
                {
                    end += 1;
                }
            }
            push(
                &mut out,
                Token::Variable,
                chars[i..end].iter().collect(),
                &mut pending,
            );
            i = end;
            continue;
        }

        // Numbers.
        if c.is_ascii_digit() {
            let start = i;
            if c == '0' && i + 1 < chars.len() && (chars[i + 1] == 'x' || chars[i + 1] == 'X') {
                i += 2;
                while i < chars.len() && chars[i].is_ascii_hexdigit() {
                    i += 1;
                }
            } else {
                while i < chars.len()
                    && (chars[i].is_ascii_digit()
                        || chars[i] == '.'
                        || chars[i] == '_'
                        || chars[i] == 'e'
                        || chars[i] == 'E'
                        || ((chars[i] == '+' || chars[i] == '-')
                            && i > start
                            && (chars[i - 1] == 'e' || chars[i - 1] == 'E')))
                {
                    i += 1;
                }
            }
            push(
                &mut out,
                Token::Number,
                chars[start..i].iter().collect(),
                &mut pending,
            );
            continue;
        }

        // Identifiers.
        if c.is_alphabetic() || c == '_' || c == '@' {
            let start = i;
            if c == '@' {
                i += 1;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                let token = if word == "@interface"
                    || word == "@implementation"
                    || word == "@end"
                    || word == "@property"
                    || word == "@import"
                {
                    Token::Keyword
                } else {
                    Token::Punctuation
                };
                push(&mut out, token, word, &mut pending);
                continue;
            }
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let after = chars[i..].iter().find(|c| !c.is_whitespace()).copied();
            let before = chars[..start]
                .iter()
                .rev()
                .find(|c| !c.is_whitespace())
                .copied();
            let token = classify(dialect, &word, after, before, &chars[start..i]);
            push(&mut out, token, word, &mut pending);
            continue;
        }

        // Shell options and Windows-style switches.
        let long_option =
            c == '-' && i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2].is_alphabetic();
        let short_option = c == '-' && i + 1 < chars.len() && chars[i + 1].is_alphabetic();
        let switch_option = c == '/' && i + 1 < chars.len() && chars[i + 1].is_alphabetic();
        if long_option || short_option || switch_option {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '-' || chars[i] == '_')
            {
                i += 1;
            }
            push(
                &mut out,
                Token::Property,
                chars[start..i].iter().collect(),
                &mut pending,
            );
            continue;
        }

        // OCaml polymorphic variants and labelled arguments.
        if dialect.ocaml_comments && (c == '`' || c == '~') {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            push(
                &mut out,
                Token::Keyword,
                chars[start..i].iter().collect(),
                &mut pending,
            );
            continue;
        }

        if "(){}[],;:".contains(c) {
            push(&mut out, Token::Punctuation, c.to_string(), &mut pending);
            i += 1;
            continue;
        }
        if "=+-*/%<>!&|^~?".contains(c) {
            push(&mut out, Token::Operator, c.to_string(), &mut pending);
            i += 1;
            continue;
        }

        push(&mut out, Token::Plain, c.to_string(), &mut pending);
        i += 1;
    }

    if !pending.is_empty() {
        push(&mut out, Token::Plain, pending, &mut String::new());
    }
    out
}

fn classify(
    dialect: &Dialect,
    word: &str,
    after: Option<char>,
    before: Option<char>,
    chars: &[char],
) -> Token {
    if dialect.keywords.contains(&word) {
        return Token::Keyword;
    }
    if matches!(
        word,
        "true"
            | "false"
            | "null"
            | "nil"
            | "None"
            | "True"
            | "False"
            | "undefined"
            | "YES"
            | "NO"
            | "NULL"
    ) {
        return Token::Keyword;
    }
    if dialect.commands.contains(&word) {
        return Token::Function;
    }
    if dialect.types.contains(&word) {
        return Token::Type;
    }
    // `request.setValue(...)`, `client.newCall(...)`: a call is blue.
    let called = after == Some('(');
    if called {
        return Token::Function;
    }
    // `.method`, `.url`, and object keys such as `method:` / `"url":`.
    if dialect.properties && (before == Some('.') || after == Some(':')) {
        return Token::Property;
    }
    if dialect.upper_case_types
        && chars.first().is_some_and(|c| c.is_uppercase())
        && !word.chars().all(|c| c.is_ascii_digit())
    {
        return Token::Type;
    }
    if word.chars().all(|c| c.is_ascii_uppercase() || c == '_') && word.len() > 1 {
        return Token::Type;
    }
    Token::Plain
}

fn take_string(
    chars: &[char],
    start: usize,
    quote: char,
    closing: &str,
    raw: bool,
) -> (String, usize) {
    // Skip the opening quote (three characters for a triple quote).
    let mut i = start + quote.len_utf8();
    if closing.len() > 1 && closing.chars().all(|c| c == quote) {
        i = start + closing.chars().count();
    }
    let (_, stop) = take_until(chars, i, closing, raw);
    (chars[start..stop].iter().collect(), stop)
}

/// Scan from `start` to `closing` (which is included) without skipping an
/// opening quote. Used for strings that continue from a previous line.
fn take_until(chars: &[char], start: usize, closing: &str, raw: bool) -> (String, usize) {
    let mut i = start;
    let close: Vec<char> = closing.chars().collect();
    while i < chars.len() {
        if !raw && chars[i] == '\\' {
            i = (i + 2).min(chars.len());
            continue;
        }
        if starts(chars, i, closing) {
            i += close.len();
            return (chars[start..i].iter().collect(), i);
        }
        i += 1;
    }
    (chars[start..].iter().collect(), chars.len())
}

fn find(chars: &[char], start: usize, needle: &str) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() {
        return Some(start);
    }
    (start..chars.len())
        .find(|&i| i + needle.len() <= chars.len() && chars[i..i + needle.len()] == needle[..])
}

fn starts(chars: &[char], at: usize, needle: &str) -> bool {
    let mut i = at;
    for c in needle.chars() {
        if i >= chars.len() || chars[i] != c {
            return false;
        }
        i += 1;
    }
    true
}

fn push(out: &mut Vec<Span>, token: Token, text: String, pending: &mut String) {
    let text = if pending.is_empty() {
        text
    } else {
        let mut joined = std::mem::take(pending);
        joined.push_str(&text);
        joined
    };
    if text.is_empty() {
        return;
    }
    if let Some((last_text, last_token)) = out.last_mut() {
        if *last_token == token {
            last_text.push_str(&text);
            return;
        }
    }
    out.push((text, token));
}

/// Colour `{{variable}}` runs inside a string differently from the string.
fn push_with_variables(out: &mut Vec<Span>, token: Token, text: &str, pending: &mut String) {
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let Some(close_rel) = rest[open + 2..].find("}}") else {
            break;
        };
        let close = open + 2 + close_rel + 2;
        let head = &rest[..open];
        if !head.is_empty() {
            push(out, token, head.to_string(), pending);
        }
        push(out, Token::Variable, rest[open..close].to_string(), pending);
        rest = &rest[close..];
    }
    if !rest.is_empty() {
        push(out, token, rest.to_string(), pending);
    }
}

// ---------------------------------------------------------------------------
// Raw HTTP
// ---------------------------------------------------------------------------

fn highlight_http(code: &str) -> Vec<Vec<Span>> {
    let mut out = Vec::new();
    let mut body = false;
    for (index, line) in code.lines().enumerate() {
        if body {
            out.push(highlight_json_line(line));
            continue;
        }
        if line.trim().is_empty() {
            out.push(Vec::new());
            body = true;
            continue;
        }
        if index == 0 {
            out.push(http_request_line(line));
            continue;
        }
        out.push(http_header_line(line));
    }
    out
}

fn http_request_line(line: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut pending = String::new();
    let mut rest = line;
    // Method.
    if let Some(space) = rest.find(' ') {
        push(
            &mut out,
            Token::Keyword,
            rest[..space].to_string(),
            &mut pending,
        );
        rest = &rest[space..];
    }
    // Target.
    let trimmed = rest.trim_start();
    let whitespace = rest.len() - trimmed.len();
    if let Some(space) = trimmed.find(' ') {
        let (target, tail) = trimmed.split_at(space);
        if !target.is_empty() {
            pending.push_str(&rest[..whitespace]);
            push(&mut out, Token::String, target.to_string(), &mut pending);
        }
        push(&mut out, Token::Plain, tail.to_string(), &mut pending);
    } else if !trimmed.is_empty() {
        pending.push_str(&rest[..whitespace]);
        push(&mut out, Token::String, trimmed.to_string(), &mut pending);
    }
    out
}

fn http_header_line(line: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut pending = String::new();
    if let Some(colon) = line.find(':') {
        let (name, value) = line.split_at(colon);
        push(&mut out, Token::Property, name.to_string(), &mut pending);
        push(&mut out, Token::String, value.to_string(), &mut pending);
    } else if !line.is_empty() {
        push(&mut out, Token::Plain, line.to_string(), &mut pending);
    }
    out
}

fn highlight_json_line(line: &str) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut pending = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            pending.push(c);
            i += 1;
        } else if c == '"' {
            let (text, stop) = take_string(&chars, i, '"', "\"", false);
            let rest: String = chars[stop..].iter().collect();
            let token = if rest.trim_start().starts_with(':') {
                Token::Property
            } else {
                Token::String
            };
            push_with_variables(&mut out, token, &text, &mut pending);
            i = stop;
        } else if c.is_ascii_digit() || c == '-' {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || chars[i] == 'e'
                    || chars[i] == 'E'
                    || chars[i] == '+'
                    || chars[i] == '-')
            {
                i += 1;
            }
            push(
                &mut out,
                Token::Number,
                chars[start..i].iter().collect(),
                &mut pending,
            );
        } else if c.is_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_alphanumeric() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let token = if matches!(word.as_str(), "true" | "false" | "null") {
                Token::Keyword
            } else {
                Token::Plain
            };
            push(&mut out, token, word, &mut pending);
        } else {
            push(&mut out, Token::Punctuation, c.to_string(), &mut pending);
            i += 1;
        }
    }
    if !pending.is_empty() {
        push(&mut out, Token::Plain, pending, &mut String::new());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::{snippet, LANGUAGES};

    fn text_of(spans: &[Span]) -> String {
        spans.iter().map(|(text, _)| text.as_str()).collect()
    }

    #[test]
    fn every_generated_line_keeps_its_exact_text() {
        let mut api = crate::model::ApiDef::empty(1, 1, "demo");
        api.method = "POST".to_string();
        api.url = "{{baseUrl}}/users".to_string();
        api.body_mode = crate::model::BodyMode::Json;
        api.body = "{\"name\":\"Ada\"}".to_string();
        api.headers = vec![crate::model::KvRow::new("Authorization", "Bearer t", "")];
        for (index, language) in LANGUAGES.iter().enumerate() {
            for variant in 0..language.variants.len() {
                let code = snippet(&api, index, variant);
                let highlighted = highlight(language.name, &code);
                let lines: Vec<&str> = code.lines().collect();
                assert_eq!(highlighted.len(), lines.len(), "{}", language.name);
                for (line, spans) in lines.iter().zip(&highlighted) {
                    assert_eq!(&text_of(spans), line, "{}: {line:?}", language.name);
                }
            }
        }
    }

    #[test]
    fn keywords_strings_and_numbers_are_distinct() {
        let lines = highlight(
            "C",
            "#include <curl/curl.h>\nint main(void) {\n    return 30;\n}",
        );
        assert_eq!(lines[0][0], ("#include".to_string(), Token::Keyword));
        assert!(lines[1]
            .iter()
            .any(|(t, k)| t.trim() == "int" && *k == Token::Keyword));
        assert!(lines[1]
            .iter()
            .any(|(t, k)| t.trim() == "main" && *k == Token::Function));
        assert!(lines[2]
            .iter()
            .any(|(t, k)| t.trim() == "30" && *k == Token::Number));
    }

    #[test]
    fn shell_options_and_quoted_urls_are_coloured() {
        let lines = highlight(
            "Shell",
            "curl --location --request GET '{{baseUrl}}/users' \\\n  --header 'Accept: application/json'",
        );
        assert!(lines[0]
            .iter()
            .any(|(t, k)| t == "curl" && *k == Token::Function));
        assert!(lines[0]
            .iter()
            .any(|(t, k)| t.contains("--location") && *k == Token::Property));
        assert!(lines[0]
            .iter()
            .any(|(t, k)| t.contains("{{baseUrl}}") && *k == Token::Variable));
        assert!(lines[1]
            .iter()
            .any(|(t, k)| t.trim() == "--header" && *k == Token::Property));
    }

    #[test]
    fn python_imports_and_calls_are_coloured() {
        let lines = highlight(
            "Python",
            "import requests\n\nresponse = requests.request(\"POST\", url)",
        );
        assert!(lines[0]
            .iter()
            .any(|(t, k)| t.trim() == "import" && *k == Token::Keyword));
        assert!(lines[2]
            .iter()
            .any(|(t, k)| t.contains("request") && *k == Token::Function));
        assert!(lines[2]
            .iter()
            .any(|(t, k)| t.trim() == "\"POST\"" && *k == Token::String));
    }

    #[test]
    fn raw_http_highlights_the_method_headers_and_json_body() {
        let lines = highlight(
            "HTTP",
            "POST /users?limit=10 HTTP/1.1\nHost: example.com\nContent-Type: application/json\n\n{\"name\":\"Ada\",\"age\":30}",
        );
        assert_eq!(lines[0][0], ("POST".to_string(), Token::Keyword));
        assert!(lines[1]
            .iter()
            .any(|(t, k)| t == "Host" && *k == Token::Property));
        assert!(lines[1]
            .iter()
            .any(|(t, k)| t == ": example.com" && *k == Token::String));
        assert!(lines[4]
            .iter()
            .any(|(t, k)| t == "\"name\"" && *k == Token::Property));
        assert!(lines[4]
            .iter()
            .any(|(t, k)| t == "30" && *k == Token::Number));
    }

    #[test]
    fn block_comments_can_span_lines() {
        let lines = highlight("Java", "/* start\nmiddle\nend */\nint x = 1;");
        assert!(lines[0].iter().all(|(_, k)| *k == Token::Comment));
        assert!(lines[1].iter().all(|(_, k)| *k == Token::Comment));
        assert!(lines[2].iter().all(|(_, k)| *k == Token::Comment));
        assert!(lines[3]
            .iter()
            .any(|(t, k)| t.trim() == "int" && *k == Token::Keyword));
    }

    #[test]
    fn an_empty_program_has_no_lines() {
        assert!(highlight("Python", "").is_empty());
    }
}
