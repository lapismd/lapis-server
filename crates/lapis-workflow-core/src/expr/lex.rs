use super::{ErrorKind, ExprError};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Token {
    Ident(String),
    Str(String),
    Num(f64),
    Punct(&'static str),
}

const PUNCT: [&str; 17] = [
    "==", "!=", "<=", ">=", "&&", "||", "<", ">", "!", "(", ")", "[", "]", ",", ".", "-", "+",
];

fn syntax(message: impl Into<String>) -> ExprError {
    ExprError::new(ErrorKind::Syntax, message)
}

/// A token and the byte offset where it starts.
pub(super) type Spanned = (Token, usize);

pub(super) fn lex(source: &str) -> Result<Vec<Spanned>, ExprError> {
    let chars: Vec<char> = source.chars().collect();
    let offsets: Vec<usize> = source
        .char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(source.len()))
        .collect();
    let (mut tokens, mut index) = (Vec::new(), 0);
    while index < chars.len() {
        let c = chars[index];
        if c.is_whitespace() {
            index += 1;
        } else if c == '\'' || c == '"' {
            let (text, next) = string(&chars, index).map_err(|e| e.at(offsets[index]))?;
            tokens.push((Token::Str(text), offsets[index]));
            index = next;
        } else if c.is_ascii_digit() {
            let start = index;
            while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '.') {
                index += 1;
            }
            let text: String = chars[start..index].iter().collect();
            let number = text
                .parse::<f64>()
                .map_err(|_| syntax(format!("invalid number `{text}`")).at(offsets[start]))?;
            tokens.push((Token::Num(number), offsets[start]));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = index;
            while index < chars.len()
                && (chars[index].is_ascii_alphanumeric() || chars[index] == '_')
            {
                index += 1;
            }
            tokens.push((
                Token::Ident(chars[start..index].iter().collect()),
                offsets[start],
            ));
        } else {
            let rest: String = chars[index..chars.len().min(index + 2)].iter().collect();
            let Some(punct) = PUNCT.iter().find(|p| rest.starts_with(**p)) else {
                return Err(syntax(format!("unexpected character `{c}`")).at(offsets[index]));
            };
            tokens.push((Token::Punct(punct), offsets[index]));
            index += punct.len();
        }
    }
    Ok(tokens)
}

fn string(chars: &[char], start: usize) -> Result<(String, usize), ExprError> {
    let quote = chars[start];
    let (mut text, mut index) = (String::new(), start + 1);
    while index < chars.len() {
        match chars[index] {
            c if c == quote => return Ok((text, index + 1)),
            '\\' if index + 1 < chars.len() => {
                index += 1;
                text.push(match chars[index] {
                    'n' => '\n',
                    't' => '\t',
                    other => other,
                });
            }
            c => text.push(c),
        }
        index += 1;
    }
    Err(syntax("unterminated string"))
}
