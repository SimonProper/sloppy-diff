//! owner: C-WP3 — 02 §3.0; variants authoritative in 30-diff-engine.md §5 (S19)
//! Highlighted code: `text` plus `Vec<LineToken>` with byte offsets and a `TokenType`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Bash,
    Cpp,
    Css,
    Go,
    Html,
    Javascript,
    Json,
    Markdown,
    Python,
    Rust,
    Sql,
    Svelte,
    Toml,
    Tsx,
    Typescript,
    Yaml,
}

impl Language {
    const ALL: [Language; 16] = [
        Language::Bash,
        Language::Cpp,
        Language::Css,
        Language::Go,
        Language::Html,
        Language::Javascript,
        Language::Json,
        Language::Markdown,
        Language::Python,
        Language::Rust,
        Language::Sql,
        Language::Svelte,
        Language::Toml,
        Language::Tsx,
        Language::Typescript,
        Language::Yaml,
    ];

    /// The 16 `as_str` names, case-sensitive (`isLanguage`).
    pub fn from_name(name: &str) -> Option<Language> {
        Self::ALL.into_iter().find(|l| l.as_str() == name)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Language::Bash => "bash",
            Language::Cpp => "cpp",
            Language::Css => "css",
            Language::Go => "go",
            Language::Html => "html",
            Language::Javascript => "javascript",
            Language::Json => "json",
            Language::Markdown => "markdown",
            Language::Python => "python",
            Language::Rust => "rust",
            Language::Sql => "sql",
            Language::Svelte => "svelte",
            Language::Toml => "toml",
            Language::Tsx => "tsx",
            Language::Typescript => "typescript",
            Language::Yaml => "yaml",
        }
    }
}

/// One highlighted run within one line: byte offsets relative to the line, sorted, non-overlapping;
/// gaps are Fg text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LineToken {
    pub start: u32,
    pub end: u32,
    pub ty: TokenType,
}

/// Every twinkleplop token name in themes.ts TOKENS, in TOKENS order (`ty as usize` = index in `ALL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenType {
    Boolean,
    Comment,
    Identifier,
    Keyword,
    Number,
    Operator,
    Punctuation,
    Regex,
    String,
    Template,
    Attribute,
    Builtin,
    ClassName,
    Constant,
    Decorator,
    Lifetime,
    Namespace,
    Parameter,
    Property,
    Type,
    Variable,
    Variant,
    Function,
    AttrName,
    Doctype,
    Entity,
    TagName,
    CssVariable,
    Selector,
    SelectorClass,
    SelectorId,
    SelectorPseudo,
    Unit,
    Changed,
    ChangedMarker,
    Deleted,
    DeletedMarker,
    Hash,
    Heading,
    Inserted,
    InsertedMarker,
    Label,
    Autolink,
    Bold,
    Code,
    CodeBlock,
    CodeLanguage,
    Italic,
    LinkText,
    Strike,
    Url,
    UrlLink,
    UrlTitle,
    AutolinkOpen,
    AutolinkClose,
    BoldOpen,
    BoldClose,
    CodeOpen,
    CodeClose,
    ItalicOpen,
    ItalicClose,
    LinkTextOpen,
    LinkTextClose,
    StrikeOpen,
    StrikeClose,
    BlockquoteMarker,
    CodeFence,
    FrontMatterMarker,
    HeadingMarker,
    Hr,
    ListMarker,
    TaskMarker,
    Escape,
    HardBreak,
    Expression,
    SvelteBlock,
    SvelteDirective,
    Output,
    Prompt,
    PromptPrefix,
    RawCodeBlock,
    RawFrontMatter,
    RawJson,
    RawMarkup,
    RawScript,
    RawShell,
    RawStyle,
    RawSvelteExpression,
    StringEscape,
    Format,
    AttrSigil,
    Bit,
    ArrayTableHeader,
    Datetime,
    BlockScalarHeader,
    Directive,
    DocMarker,
    PlainScalar,
    Tag,
    Null,
}

impl TokenType {
    pub const COUNT: usize = 100;
    pub const ALL: [TokenType; Self::COUNT] = [
        TokenType::Boolean,
        TokenType::Comment,
        TokenType::Identifier,
        TokenType::Keyword,
        TokenType::Number,
        TokenType::Operator,
        TokenType::Punctuation,
        TokenType::Regex,
        TokenType::String,
        TokenType::Template,
        TokenType::Attribute,
        TokenType::Builtin,
        TokenType::ClassName,
        TokenType::Constant,
        TokenType::Decorator,
        TokenType::Lifetime,
        TokenType::Namespace,
        TokenType::Parameter,
        TokenType::Property,
        TokenType::Type,
        TokenType::Variable,
        TokenType::Variant,
        TokenType::Function,
        TokenType::AttrName,
        TokenType::Doctype,
        TokenType::Entity,
        TokenType::TagName,
        TokenType::CssVariable,
        TokenType::Selector,
        TokenType::SelectorClass,
        TokenType::SelectorId,
        TokenType::SelectorPseudo,
        TokenType::Unit,
        TokenType::Changed,
        TokenType::ChangedMarker,
        TokenType::Deleted,
        TokenType::DeletedMarker,
        TokenType::Hash,
        TokenType::Heading,
        TokenType::Inserted,
        TokenType::InsertedMarker,
        TokenType::Label,
        TokenType::Autolink,
        TokenType::Bold,
        TokenType::Code,
        TokenType::CodeBlock,
        TokenType::CodeLanguage,
        TokenType::Italic,
        TokenType::LinkText,
        TokenType::Strike,
        TokenType::Url,
        TokenType::UrlLink,
        TokenType::UrlTitle,
        TokenType::AutolinkOpen,
        TokenType::AutolinkClose,
        TokenType::BoldOpen,
        TokenType::BoldClose,
        TokenType::CodeOpen,
        TokenType::CodeClose,
        TokenType::ItalicOpen,
        TokenType::ItalicClose,
        TokenType::LinkTextOpen,
        TokenType::LinkTextClose,
        TokenType::StrikeOpen,
        TokenType::StrikeClose,
        TokenType::BlockquoteMarker,
        TokenType::CodeFence,
        TokenType::FrontMatterMarker,
        TokenType::HeadingMarker,
        TokenType::Hr,
        TokenType::ListMarker,
        TokenType::TaskMarker,
        TokenType::Escape,
        TokenType::HardBreak,
        TokenType::Expression,
        TokenType::SvelteBlock,
        TokenType::SvelteDirective,
        TokenType::Output,
        TokenType::Prompt,
        TokenType::PromptPrefix,
        TokenType::RawCodeBlock,
        TokenType::RawFrontMatter,
        TokenType::RawJson,
        TokenType::RawMarkup,
        TokenType::RawScript,
        TokenType::RawShell,
        TokenType::RawStyle,
        TokenType::RawSvelteExpression,
        TokenType::StringEscape,
        TokenType::Format,
        TokenType::AttrSigil,
        TokenType::Bit,
        TokenType::ArrayTableHeader,
        TokenType::Datetime,
        TokenType::BlockScalarHeader,
        TokenType::Directive,
        TokenType::DocMarker,
        TokenType::PlainScalar,
        TokenType::Tag,
        TokenType::Null,
    ];

    /// The twinkleplop names (30-diff-engine.md §5), in `ALL` order.
    const NAMES: [&'static str; Self::COUNT] = [
        "boolean",
        "comment",
        "identifier",
        "keyword",
        "number",
        "operator",
        "punctuation",
        "regex",
        "string",
        "template",
        "attribute",
        "builtin",
        "class_name",
        "constant",
        "decorator",
        "lifetime",
        "namespace",
        "parameter",
        "property",
        "type",
        "variable",
        "variant",
        "function",
        "attr_name",
        "doctype",
        "entity",
        "tag_name",
        "css_variable",
        "selector",
        "selector_class",
        "selector_id",
        "selector_pseudo",
        "unit",
        "changed",
        "changed_marker",
        "deleted",
        "deleted_marker",
        "hash",
        "heading",
        "inserted",
        "inserted_marker",
        "label",
        "autolink",
        "bold",
        "code",
        "code_block",
        "code_language",
        "italic",
        "link_text",
        "strike",
        "url",
        "url_link",
        "url_title",
        "autolink_open",
        "autolink_close",
        "bold_open",
        "bold_close",
        "code_open",
        "code_close",
        "italic_open",
        "italic_close",
        "link_text_open",
        "link_text_close",
        "strike_open",
        "strike_close",
        "blockquote_marker",
        "code_fence",
        "front_matter_marker",
        "heading_marker",
        "hr",
        "list_marker",
        "task_marker",
        "escape",
        "hard_break",
        "expression",
        "svelte_block",
        "svelte_directive",
        "output",
        "prompt",
        "prompt_prefix",
        "raw_code_block",
        "raw_front_matter",
        "raw_json",
        "raw_markup",
        "raw_script",
        "raw_shell",
        "raw_style",
        "raw_svelte_expression",
        "string_escape",
        "format",
        "attr_sigil",
        "bit",
        "array_table_header",
        "datetime",
        "block_scalar_header",
        "directive",
        "doc_marker",
        "plain_scalar",
        "tag",
        "null",
    ];

    pub fn from_name(name: &str) -> Option<TokenType> {
        Self::NAMES.iter().position(|n| *n == name).map(|i| Self::ALL[i])
    }
    pub fn as_str(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

/// The colour roles D2 maps per theme (25).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenRole {
    Boolean,
    Comment,
    Variable,
    Keyword,
    Number,
    Operator,
    Punct,
    Regex,
    String,
    Attribute,
    Builtin,
    Type,
    Constant,
    Decorator,
    Namespace,
    Parameter,
    Property,
    Function,
    Escape,
    Tag,
    Heading,
    Fg,
    Add,
    Del,
    Mod,
}

/// Verbatim TOKENS map (themes.ts:14–115); the table is 30-diff-engine.md §5 "TokenRole".
pub fn role_of(t: TokenType) -> TokenRole {
    use TokenRole as R;
    use TokenType::*;
    match t {
        Boolean => R::Boolean,
        Comment | Doctype | Hash | Label | BlockquoteMarker | CodeFence | FrontMatterMarker | Hr | HardBreak
        | DocMarker => R::Comment,
        Identifier | Variable | CssVariable => R::Variable,
        Keyword | Lifetime | SelectorPseudo | Unit | ListMarker | Expression | SvelteBlock | PromptPrefix
        | AttrSigil | BlockScalarHeader => R::Keyword,
        Number | Bit | Datetime => R::Number,
        Operator => R::Operator,
        Punctuation => R::Punct,
        Regex => R::Regex,
        String | Template | Autolink | Code | CodeBlock | LinkText | Url | UrlLink | UrlTitle | AutolinkOpen
        | AutolinkClose | CodeOpen | CodeClose | LinkTextOpen | LinkTextClose | PlainScalar => R::String,
        Attribute | AttrName | SvelteDirective => R::Attribute,
        Builtin => R::Builtin,
        ClassName | Type | SelectorClass | CodeLanguage | Tag => R::Type,
        Constant | Variant | SelectorId | Null => R::Constant,
        Decorator | Directive => R::Decorator,
        Namespace => R::Namespace,
        Parameter => R::Parameter,
        Property => R::Property,
        Function => R::Function,
        Entity | Escape | StringEscape | Format => R::Escape,
        TagName | Selector => R::Tag,
        Heading | HeadingMarker | ArrayTableHeader => R::Heading,
        Bold | Italic | Strike | BoldOpen | BoldClose | ItalicOpen | ItalicClose | StrikeOpen | StrikeClose
        | Output | Prompt | RawCodeBlock | RawFrontMatter | RawJson | RawMarkup | RawScript | RawShell | RawStyle
        | RawSvelteExpression => R::Fg,
        Inserted | InsertedMarker | TaskMarker => R::Add,
        Deleted | DeletedMarker => R::Del,
        Changed | ChangedMarker => R::Mod,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_is_in_declaration_order() {
        for (i, t) in TokenType::ALL.iter().enumerate() {
            assert_eq!(*t as usize, i);
        }
    }

    #[test]
    fn serde_uses_the_snake_case_names() {
        assert_eq!(serde_json::to_string(&TokenType::ClassName).unwrap(), "\"class_name\"");
        assert_eq!(serde_json::from_str::<TokenType>("\"null\"").unwrap(), TokenType::Null);
        assert_eq!(serde_json::to_string(&Language::Typescript).unwrap(), "\"typescript\"");
    }

    /// 30-diff-engine.md §5, in TOKENS order.
    const NAMES: &str = "boolean comment identifier keyword number operator punctuation regex string template attribute builtin class_name
constant decorator lifetime namespace parameter property type variable variant function attr_name doctype entity
tag_name css_variable selector selector_class selector_id selector_pseudo unit changed changed_marker deleted
deleted_marker hash heading inserted inserted_marker label autolink bold code code_block code_language italic
link_text strike url url_link url_title autolink_open autolink_close bold_open bold_close code_open code_close
italic_open italic_close link_text_open link_text_close strike_open strike_close blockquote_marker code_fence
front_matter_marker heading_marker hr list_marker task_marker escape hard_break expression svelte_block
svelte_directive output prompt prompt_prefix raw_code_block raw_front_matter raw_json raw_markup raw_script
raw_shell raw_style raw_svelte_expression string_escape format attr_sigil bit array_table_header datetime
block_scalar_header directive doc_marker plain_scalar tag null";

    #[test]
    fn serde_names_follow_the_spec_list() {
        let names: Vec<&str> = NAMES.split_whitespace().collect();
        assert_eq!(names.len(), TokenType::COUNT);
        for (t, name) in TokenType::ALL.iter().zip(names) {
            assert_eq!(serde_json::to_value(t).unwrap(), name);
        }
    }
}
