//! Разбор шейдерного файла: токенизатор и `Parser`.

use super::*;

#[derive(Clone, Debug)]
pub(super) struct Token {
    pub(super) kind: TokenKind,
    pub(super) line: usize,
    pub(super) column: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SourcePos {
    pub(super) line: usize,
    pub(super) column: usize,
}

pub(super) struct Tokenized {
    pub(super) tokens: Vec<Token>,
    pub(super) eof: SourcePos,
}

pub(super) struct ParsedDirective {
    pub(super) directive: Directive,
    pub(super) scale_positions: Option<[SourcePos; 2]>,
}

#[derive(Clone, Debug)]
pub(super) enum TokenKind {
    Word(String),
    OpenBrace,
    CloseBrace,
    Newline,
}

pub(super) fn tokenize(source: &[u8]) -> Result<Tokenized, ShaderError> {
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
                        // Намеренно сообщается открывающий разделитель: он — пригодное для действия место комментария, который так и не закрывается.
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

pub(super) fn push_token(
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

pub(super) struct Parser {
    pub(super) tokens: Vec<Token>,
    pub(super) position: usize,
    pub(super) eof_line: usize,
    pub(super) eof_column: usize,
    pub(super) diagnostics: Vec<ShaderDiagnostic>,
}

impl Parser {
    pub(super) fn new(tokenized: Tokenized) -> Self {
        Self {
            tokens: tokenized.tokens,
            position: 0,
            eof_line: tokenized.eof.line,
            eof_column: tokenized.eof.column,
            diagnostics: Vec::new(),
        }
    }

    pub(super) fn parse_file(&mut self) -> Result<ShaderFile, ShaderError> {
        let mut definitions = Vec::new();
        self.skip_newlines();
        self.skip_leading_junk();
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
            index: NameIndex::default(),
        })
    }

    pub(super) fn parse_definition(&mut self) -> Result<ShaderDef, ShaderError> {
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

    pub(super) fn parse_directives_and_stages(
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

    pub(super) fn parse_stage(&mut self) -> Result<ShaderStage, ShaderError> {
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

    pub(super) fn parse_directive(
        &mut self,
        allow_stage_open: bool,
    ) -> Result<ParsedDirective, ShaderError> {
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

    pub(super) fn validate_scale(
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

    pub(super) fn validate_scale_product(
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

    pub(super) fn take_word(&mut self, message: &str) -> Result<String, ShaderError> {
        Ok(word_from_token(&self.take_word_token(message)?))
    }

    pub(super) fn take_word_token(&mut self, message: &str) -> Result<Token, ShaderError> {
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

    pub(super) fn expect_open(&mut self, message: &str) -> Result<(), ShaderError> {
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

    pub(super) fn skip_newlines(&mut self) {
        while matches!(self.current_kind(), Some(TokenKind::Newline)) {
            self.position += 1;
        }
    }

    /// Слова в начале файла, за которыми не идёт `{`, — не заголовки материалов: доремастер 1.8.0
    /// поставил `shaders.sys/units.shader` (`upd1_04.pak`) с вклеенным в начало текстом bat-файла,
    /// которым его собирали (`del ..\units.shader` / `for %%a in (*.shader) do type ...`), и игра
    /// этот файл грузит. Пропускаются только слова ДО первого заголовка; дальше разбор строгий.
    /// {ВЫВ ПОРТА}
    fn skip_leading_junk(&mut self) {
        let start = self.position;
        while matches!(self.current_kind(), Some(TokenKind::Word(_))) {
            let mut next = self.position + 1;
            while matches!(
                self.tokens.get(next).map(|token| &token.kind),
                Some(TokenKind::Newline)
            ) {
                next += 1;
            }
            if matches!(
                self.tokens.get(next).map(|token| &token.kind),
                Some(TokenKind::OpenBrace)
            ) {
                break;
            }
            self.position = next;
        }
        if self.position > start {
            let token = &self.tokens[start];
            let (line, column) = (token.line, token.column);
            self.diagnostics.push(ShaderDiagnostic {
                line,
                column,
                message: format!(
                    "skipped {} stray token(s) before the first material definition",
                    self.position - start
                ),
            });
        }
    }

    pub(super) fn is_recoverable_definition_header(&self, after_stage: bool) -> bool {
        // В поставочных данных одна пропущенная закрывающая скобка определения. Восстанавливаемся только после полной стадии, на слове формы заголовка материала с новой строки, за которым прямо (допуская переводы строк) идёт `{`; весь остальной EOF/скобки остаются фатальными, чтобы битый ввод не принимался молча широко.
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

    pub(super) fn current(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    pub(super) fn current_kind(&self) -> Option<&TokenKind> {
        self.current().map(|token| &token.kind)
    }

    pub(super) fn current_error(&self, message: &str) -> ShaderError {
        self.current()
            .map(|token| error(token.line, token.column, message))
            .unwrap_or_else(|| error(self.eof_line, self.eof_column, message))
    }
}

pub(super) fn word_from_token(token: &Token) -> String {
    match &token.kind {
        TokenKind::Word(value) => value.clone(),
        _ => String::new(),
    }
}

pub(super) fn error(line: usize, column: usize, message: impl Into<String>) -> ShaderError {
    ShaderError {
        line,
        column,
        message: message.into(),
    }
}
