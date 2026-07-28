//! Parser and conservative base-texture selection for Quake-style shader files.
//!
//! The parser intentionally preserves directives it does not yet interpret.  This
//! lets later renderer milestones add semantics without re-tokenizing game data.

use std::collections::BTreeMap;
use std::fmt;

const MAX_TOKENS: usize = 262_144;
const MAX_TOKEN_BYTES: usize = 16_384;
const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;
const MAX_DEFINITIONS: usize = 32_768;
const MAX_STAGES_PER_DEFINITION: usize = 4_096;
const MAX_DIRECTIVES_PER_BLOCK: usize = 65_536;

/// A parsed shader source file. Definitions remain in source order, including
/// duplicate ASCII-case-insensitive names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaderFile {
    pub definitions: Vec<ShaderDef>,
    /// Nonfatal deterministic repairs applied to malformed source data.
    pub diagnostics: Vec<ShaderDiagnostic>,
}

/// One named shader material definition.
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderDef {
    /// Original spelling from the source file.
    pub name: String,
    /// Directives outside of a texture stage, preserved verbatim.
    pub directives: Vec<Directive>,
    pub stages: Vec<ShaderStage>,
}

/// One braced texture stage within a [`ShaderDef`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaderStage {
    pub directives: Vec<Directive>,
}

/// A directive with its original keyword and decoded argument values.
#[derive(Clone, Debug, PartialEq)]
pub struct Directive {
    pub name: String,
    pub arguments: Vec<String>,
}

/// The subset of a selected shader material currently needed by the renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct BaseMaterial {
    pub texture: String,
    pub uv_scale: [f32; 2],
}

/// A source-location-aware shader parse error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// A nonfatal source-location diagnostic emitted while recovering a known
/// malformed brace pattern in shipped shader data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderDiagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for ShaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for ShaderError {}

impl ShaderFile {
    pub fn parse(source: &str) -> Result<Self, ShaderError> {
        Self::parse_bytes(source.as_bytes())
    }

    /// Parses raw shader-file bytes. `//` and `/* ... */` comments are skipped
    /// before decoding, allowing the original CP1251 comments to be read safely.
    /// Non-comment tokens use deterministic UTF-8 lossy decoding (`U+FFFD` for
    /// invalid byte sequences); shipped directives and asset paths are ASCII.
    pub fn parse_bytes(source: &[u8]) -> Result<Self, ShaderError> {
        Parser::new(tokenize(source)?).parse_file()
    }

    /// Returns the first matching definition in source order. Duplicates are not
    /// discarded; inspect all of them with [`Self::definitions_named`].
    pub fn definition(&self, name: &str) -> Option<&ShaderDef> {
        self.definitions
            .iter()
            .find(|definition| definition.name.eq_ignore_ascii_case(name))
    }

    /// Returns every definition with this ASCII-case-insensitive name, in source
    /// order. This makes duplicate definitions explicit rather than overwriting
    /// one during parsing.
    pub fn definitions_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a ShaderDef> + 'a {
        self.definitions
            .iter()
            .filter(move |definition| definition.name.eq_ignore_ascii_case(name))
    }

    /// Produces a normalized lookup of the first source-order definition for each
    /// name. The original [`Self::definitions`] vector still retains duplicates.
    pub fn first_definitions_by_normalized_name(&self) -> BTreeMap<String, &ShaderDef> {
        let mut result = BTreeMap::new();
        for definition in &self.definitions {
            result
                .entry(definition.name.to_ascii_lowercase())
                .or_insert(definition);
        }
        result
    }
}

impl ShaderDef {
    /// Chooses a usable base texture without attempting to emulate every legacy
    /// shader directive. Ties deliberately retain first-in-file ordering.
    pub fn base_material(&self) -> Option<BaseMaterial> {
        let mut best: Option<(u8, BaseMaterial)> = None;
        for stage in &self.stages {
            let (Some(material), Some(score)) = (stage.base_material(), stage.base_score()) else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best = Some((score, material));
            }
        }
        best.map(|(_, material)| material)
    }
}

impl ShaderStage {
    fn base_material(&self) -> Option<BaseMaterial> {
        if self.has_lightmap() || self.has_reflection_tcgen() {
            return None;
        }
        let texture = self.directives.iter().find_map(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                .then(|| directive.arguments.first())
                .flatten()
                .filter(|texture| !is_word(texture, "$lightmap"))
        })?;

        let mut uv_scale = [1.0_f32, 1.0_f32];
        for directive in &self.directives {
            let Some([x, y]) = scale_values(directive) else {
                continue;
            };
            uv_scale[0] *= x;
            uv_scale[1] *= y;
        }
        // Parsing rejects scale directives whose accumulated value would be
        // non-finite, so this is a defensive assertion of that invariant.
        if !uv_scale.iter().all(|value| value.is_finite()) {
            return None;
        }
        Some(BaseMaterial {
            texture: texture.clone(),
            uv_scale,
        })
    }

    fn base_score(&self) -> Option<u8> {
        if self.has_lightmap() || self.has_reflection_tcgen() {
            return None;
        }
        self.directives.iter().find_map(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                .then(|| directive.arguments.first())
                .flatten()
                .filter(|texture| !is_word(texture, "$lightmap"))
        })?;

        if self.has_blend("one", "zero") {
            Some(3)
        } else if self.has_blend("src_alpha", "inv_src_alpha") {
            Some(2)
        } else {
            Some(1)
        }
    }

    fn has_lightmap(&self) -> bool {
        self.directives.iter().any(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                && directive
                    .arguments
                    .first()
                    .is_some_and(|texture| is_word(texture, "$lightmap"))
        })
    }

    fn has_reflection_tcgen(&self) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "tcgen")
                && directive
                    .arguments
                    .first()
                    .is_some_and(|argument| is_word(argument, "reflection"))
        })
    }

    fn has_blend(&self, source: &str, destination: &str) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "blendfunc")
                && directive.arguments.len() >= 2
                && is_word(&directive.arguments[0], source)
                && is_word(&directive.arguments[1], destination)
        })
    }
}

fn is_word(value: &str, expected: &str) -> bool {
    value.eq_ignore_ascii_case(expected)
}

fn scale_values(directive: &Directive) -> Option<[f32; 2]> {
    if !is_word(&directive.name, "tcmod")
        || directive.arguments.len() != 3
        || !is_word(&directive.arguments[0], "scale")
    {
        return None;
    }
    let x = directive.arguments[1].parse::<f32>().ok()?;
    let y = directive.arguments[2].parse::<f32>().ok()?;
    (x.is_finite() && y.is_finite()).then_some([x, y])
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    line: usize,
    column: usize,
}

#[derive(Clone, Copy, Debug)]
struct SourcePos {
    line: usize,
    column: usize,
}

struct Tokenized {
    tokens: Vec<Token>,
    eof: SourcePos,
}

struct ParsedDirective {
    directive: Directive,
    scale_positions: Option<[SourcePos; 2]>,
}

#[derive(Clone, Debug)]
enum TokenKind {
    Word(String),
    OpenBrace,
    CloseBrace,
    Newline,
}

fn tokenize(source: &[u8]) -> Result<Tokenized, ShaderError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(error(1, 1, "shader source exceeds size limit"));
    }
    let mut tokens = Vec::new();
    let mut index = 0;
    let mut line = 1;
    let mut column = 1;
    while index < source.len() {
        match source[index] {
            b' ' | b'\t' | 0x0B | 0x0C => {
                index += 1;
                column += 1;
            }
            b'\n' => {
                push_token(&mut tokens, TokenKind::Newline, line, column)?;
                index += 1;
                line += 1;
                column = 1;
            }
            b'\r' => {
                push_token(&mut tokens, TokenKind::Newline, line, column)?;
                index += 1;
                if source.get(index) == Some(&b'\n') {
                    index += 1;
                }
                line += 1;
                column = 1;
            }
            b'/' if source.get(index + 1) == Some(&b'/') => {
                index += 2;
                column += 2;
                while index < source.len() && !matches!(source[index], b'\r' | b'\n') {
                    index += 1;
                    column += 1;
                }
            }
            b'/' if source.get(index + 1) == Some(&b'*') => {
                let comment_line = line;
                let comment_column = column;
                index += 2;
                column += 2;
                loop {
                    if index == source.len() {
                        // Deliberately report the opening delimiter: it is the
                        // actionable location for a comment that never closes.
                        return Err(error(
                            comment_line,
                            comment_column,
                            "unterminated block comment",
                        ));
                    }
                    if source[index] == b'*' && source.get(index + 1) == Some(&b'/') {
                        index += 2;
                        column += 2;
                        break;
                    }
                    if source[index] == b'\r' {
                        index += 1;
                        if source.get(index) == Some(&b'\n') {
                            index += 1;
                        }
                        line += 1;
                        column = 1;
                    } else if source[index] == b'\n' {
                        index += 1;
                        line += 1;
                        column = 1;
                    } else {
                        index += 1;
                        column += 1;
                    }
                }
            }
            b'{' => {
                push_token(&mut tokens, TokenKind::OpenBrace, line, column)?;
                index += 1;
                column += 1;
            }
            b'}' => {
                push_token(&mut tokens, TokenKind::CloseBrace, line, column)?;
                index += 1;
                column += 1;
            }
            b'"' => {
                let token_line = line;
                let token_column = column;
                index += 1;
                column += 1;
                let start = index;
                while index < source.len() && source[index] != b'"' {
                    if matches!(source[index], b'\r' | b'\n') {
                        return Err(error(token_line, token_column, "unterminated quote"));
                    }
                    index += 1;
                    column += 1;
                }
                if index == source.len() {
                    return Err(error(token_line, token_column, "unterminated quote"));
                }
                let value = String::from_utf8_lossy(&source[start..index]).into_owned();
                if value.len() > MAX_TOKEN_BYTES {
                    return Err(error(token_line, token_column, "token exceeds size limit"));
                }
                push_token(
                    &mut tokens,
                    TokenKind::Word(value),
                    token_line,
                    token_column,
                )?;
                index += 1;
                column += 1;
            }
            _ => {
                let token_line = line;
                let token_column = column;
                let start = index;
                while index < source.len()
                    && !matches!(
                        source[index],
                        b' ' | b'\t' | 0x0B | 0x0C | b'\r' | b'\n' | b'{' | b'}'
                    )
                    && !(source[index] == b'/'
                        && matches!(source.get(index + 1), Some(b'/') | Some(b'*')))
                {
                    index += 1;
                    column += 1;
                }
                let value = String::from_utf8_lossy(&source[start..index]).into_owned();
                if value.len() > MAX_TOKEN_BYTES {
                    return Err(error(token_line, token_column, "token exceeds size limit"));
                }
                push_token(
                    &mut tokens,
                    TokenKind::Word(value),
                    token_line,
                    token_column,
                )?;
            }
        }
    }
    Ok(Tokenized {
        tokens,
        eof: SourcePos { line, column },
    })
}

fn push_token(
    tokens: &mut Vec<Token>,
    kind: TokenKind,
    line: usize,
    column: usize,
) -> Result<(), ShaderError> {
    if tokens.len() == MAX_TOKENS {
        return Err(error(line, column, "token count exceeds limit"));
    }
    tokens.push(Token { kind, line, column });
    Ok(())
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    eof_line: usize,
    eof_column: usize,
    diagnostics: Vec<ShaderDiagnostic>,
}

impl Parser {
    fn new(tokenized: Tokenized) -> Self {
        Self {
            tokens: tokenized.tokens,
            position: 0,
            eof_line: tokenized.eof.line,
            eof_column: tokenized.eof.column,
            diagnostics: Vec::new(),
        }
    }

    fn parse_file(&mut self) -> Result<ShaderFile, ShaderError> {
        let mut definitions = Vec::new();
        self.skip_newlines();
        while self.current().is_some() {
            if definitions.len() == MAX_DEFINITIONS {
                return Err(self.current_error("definition count exceeds limit"));
            }
            if matches!(
                self.current_kind(),
                Some(TokenKind::OpenBrace | TokenKind::CloseBrace)
            ) {
                return Err(self.current_error("unexpected brace at shader-file scope"));
            }
            definitions.push(self.parse_definition()?);
            self.skip_newlines();
        }
        Ok(ShaderFile {
            definitions,
            diagnostics: std::mem::take(&mut self.diagnostics),
        })
    }

    fn parse_definition(&mut self) -> Result<ShaderDef, ShaderError> {
        let name = self.take_word("expected shader definition name")?;
        self.skip_newlines();
        self.expect_open("expected '{' after shader definition name")?;
        let directives = self.parse_directives_and_stages()?;
        Ok(ShaderDef {
            name,
            directives: directives.0,
            stages: directives.1,
        })
    }

    fn parse_directives_and_stages(
        &mut self,
    ) -> Result<(Vec<Directive>, Vec<ShaderStage>), ShaderError> {
        let mut directives = Vec::new();
        let mut stages = Vec::new();
        loop {
            self.skip_newlines();
            match self.current_kind() {
                Some(TokenKind::CloseBrace) => {
                    self.position += 1;
                    return Ok((directives, stages));
                }
                Some(TokenKind::OpenBrace) => {
                    if stages.len() == MAX_STAGES_PER_DEFINITION {
                        return Err(self.current_error("stage count exceeds limit"));
                    }
                    self.position += 1;
                    stages.push(self.parse_stage()?);
                }
                Some(TokenKind::Word(_)) => {
                    if self.is_recoverable_definition_header(!stages.is_empty()) {
                        let (line, column) = self
                            .current()
                            .map(|token| (token.line, token.column))
                            .unwrap_or((self.eof_line, self.eof_column));
                        self.diagnostics.push(ShaderDiagnostic {
                            line,
                            column,
                            message: "implicit close before next material definition".into(),
                        });
                        return Ok((directives, stages));
                    }
                    if directives.len() == MAX_DIRECTIVES_PER_BLOCK {
                        return Err(self.current_error("directive count exceeds limit"));
                    }
                    directives.push(self.parse_directive(true)?.directive);
                }
                Some(TokenKind::Newline) => self.position += 1,
                None => return Err(error(self.eof_line, self.eof_column, "unclosed '{'")),
            }
        }
    }

    fn parse_stage(&mut self) -> Result<ShaderStage, ShaderError> {
        let mut directives = Vec::new();
        let mut scale_positions = Vec::new();
        loop {
            self.skip_newlines();
            match self.current_kind() {
                Some(TokenKind::CloseBrace) => {
                    self.position += 1;
                    self.validate_scale_product(&directives, &scale_positions)?;
                    return Ok(ShaderStage { directives });
                }
                Some(TokenKind::OpenBrace) => {
                    return Err(self.current_error("unexpected '{' inside shader stage"));
                }
                Some(TokenKind::Word(_)) => {
                    if directives.len() == MAX_DIRECTIVES_PER_BLOCK {
                        return Err(self.current_error("directive count exceeds limit"));
                    }
                    let parsed = self.parse_directive(false)?;
                    scale_positions.push(parsed.scale_positions);
                    directives.push(parsed.directive);
                }
                Some(TokenKind::Newline) => self.position += 1,
                None => return Err(error(self.eof_line, self.eof_column, "unclosed '{'")),
            }
        }
    }

    fn parse_directive(&mut self, allow_stage_open: bool) -> Result<ParsedDirective, ShaderError> {
        let name_token = self.take_word_token("expected directive")?;
        let mut argument_tokens = Vec::new();
        while let Some(token) = self.current() {
            match &token.kind {
                TokenKind::Word(_) => {
                    argument_tokens.push(self.take_word_token("expected directive argument")?);
                }
                TokenKind::Newline | TokenKind::CloseBrace => break,
                TokenKind::OpenBrace if !allow_stage_open => {
                    return Err(error(
                        token.line,
                        token.column,
                        "unexpected brace in directive",
                    ));
                }
                TokenKind::OpenBrace => break,
            }
        }
        let directive = Directive {
            name: word_from_token(&name_token),
            arguments: argument_tokens.iter().map(word_from_token).collect(),
        };
        let scale_positions = self.validate_scale(&directive, &name_token, &argument_tokens)?;
        Ok(ParsedDirective {
            directive,
            scale_positions,
        })
    }

    fn validate_scale(
        &self,
        directive: &Directive,
        name_token: &Token,
        arguments: &[Token],
    ) -> Result<Option<[SourcePos; 2]>, ShaderError> {
        if !is_word(&directive.name, "tcmod")
            || !directive
                .arguments
                .first()
                .is_some_and(|argument| is_word(argument, "scale"))
        {
            return Ok(None);
        }
        if arguments.len() != 3 {
            return Err(error(
                name_token.line,
                name_token.column,
                "tcMod scale requires exactly two finite values",
            ));
        }
        for token in &arguments[1..] {
            let value = word_from_token(token).parse::<f32>();
            if !matches!(value, Ok(value) if value.is_finite()) {
                return Err(error(
                    token.line,
                    token.column,
                    "tcMod scale values must be finite f32 numbers",
                ));
            }
        }
        Ok(Some([
            SourcePos {
                line: arguments[1].line,
                column: arguments[1].column,
            },
            SourcePos {
                line: arguments[2].line,
                column: arguments[2].column,
            },
        ]))
    }

    fn validate_scale_product(
        &self,
        directives: &[Directive],
        scale_positions: &[Option<[SourcePos; 2]>],
    ) -> Result<(), ShaderError> {
        let mut scale = [1.0_f32, 1.0_f32];
        for (directive, position) in directives.iter().zip(scale_positions) {
            let Some([x, y]) = scale_values(directive) else {
                continue;
            };
            for (axis, value) in [x, y].into_iter().enumerate() {
                scale[axis] *= value;
                if !scale[axis].is_finite() {
                    let position = position.map(|positions| positions[axis]);
                    return Err(error(
                        position.map_or(self.eof_line, |position| position.line),
                        position.map_or(self.eof_column, |position| position.column),
                        "tcMod scale product must remain finite",
                    ));
                }
            }
        }
        Ok(())
    }

    fn take_word(&mut self, message: &str) -> Result<String, ShaderError> {
        Ok(word_from_token(&self.take_word_token(message)?))
    }

    fn take_word_token(&mut self, message: &str) -> Result<Token, ShaderError> {
        let Some(token) = self.current().cloned() else {
            return Err(error(self.eof_line, self.eof_column, message));
        };
        if matches!(token.kind, TokenKind::Word(_)) {
            self.position += 1;
            Ok(token)
        } else {
            Err(error(token.line, token.column, message))
        }
    }

    fn expect_open(&mut self, message: &str) -> Result<(), ShaderError> {
        match self.current() {
            Some(Token {
                kind: TokenKind::OpenBrace,
                ..
            }) => {
                self.position += 1;
                Ok(())
            }
            Some(Token {
                kind: TokenKind::CloseBrace,
                line,
                column,
            }) => Err(error(*line, *column, "unexpected '}'")),
            Some(token) => Err(error(token.line, token.column, message)),
            None => Err(error(self.eof_line, self.eof_column, message)),
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.current_kind(), Some(TokenKind::Newline)) {
            self.position += 1;
        }
    }

    fn is_recoverable_definition_header(&self, after_stage: bool) -> bool {
        // Shipped data has one missing definition-closing brace. Recover only
        // after a complete stage, at a new line's material-header-shaped word
        // followed directly (allowing newlines) by `{`; all other EOF/braces
        // remain fatal so malformed input is not silently accepted broadly.
        if !after_stage || !matches!(self.current_kind(), Some(TokenKind::Word(_))) {
            return false;
        }
        if self.position > 0 && !matches!(self.tokens[self.position - 1].kind, TokenKind::Newline) {
            return false;
        }
        let mut next = self.position + 1;
        while matches!(
            self.tokens.get(next).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            next += 1;
        }
        matches!(
            self.tokens.get(next).map(|token| &token.kind),
            Some(TokenKind::OpenBrace)
        )
    }

    fn current(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn current_kind(&self) -> Option<&TokenKind> {
        self.current().map(|token| &token.kind)
    }

    fn current_error(&self, message: &str) -> ShaderError {
        self.current()
            .map(|token| error(token.line, token.column, message))
            .unwrap_or_else(|| error(self.eof_line, self.eof_column, message))
    }
}

fn word_from_token(token: &Token) -> String {
    match &token.kind {
        TokenKind::Word(value) => value.clone(),
        _ => String::new(),
    }
}

fn error(line: usize, column: usize, message: impl Into<String>) -> ShaderError {
    ShaderError {
        line,
        column,
        message: message.into(),
    }
}
