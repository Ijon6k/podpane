use crate::error::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuoteState {
    None,
    Single,
    Double,
}

/// Splits a shell command line into tokens, supporting quotes, escapes, and line continuations.
pub fn tokenize_command(input: &str) -> Result<Vec<String>, CoreError> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut has_token = false;
    let mut quote = QuoteState::None;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            QuoteState::Single => {
                if ch == '\'' {
                    quote = QuoteState::None;
                } else {
                    current.push(ch);
                }
            }
            QuoteState::Double => match ch {
                '"' => quote = QuoteState::None,
                '\\' => {
                    if let Some(&next) = chars.peek()
                        && matches!(next, '"' | '\\' | '$' | '`' | '\n' | '\r')
                    {
                        let _ = chars.next();
                        if next == '\r' && chars.peek() == Some(&'\n') {
                            let _ = chars.next();
                        } else if next != '\n' {
                            current.push(next);
                        }
                    } else {
                        current.push('\\');
                    }
                }
                _ => current.push(ch),
            },
            QuoteState::None => match ch {
                c if c.is_whitespace() => {
                    if has_token {
                        tokens.push(std::mem::take(&mut current));
                        has_token = false;
                    }
                }
                '\'' => {
                    quote = QuoteState::Single;
                    has_token = true;
                }
                '"' => {
                    quote = QuoteState::Double;
                    has_token = true;
                }
                '\\' | '`' => {
                    if let Some(&next) = chars.peek() {
                        if next == '\n' {
                            let _ = chars.next();
                        } else if next == '\r' {
                            let _ = chars.next();
                            if chars.peek() == Some(&'\n') {
                                let _ = chars.next();
                            }
                        } else if ch == '\\' {
                            let _ = chars.next();
                            current.push(next);
                            has_token = true;
                        } else {
                            current.push(ch);
                            has_token = true;
                        }
                    } else if ch == '\\' {
                        current.push('\\');
                        has_token = true;
                    }
                }
                _ => {
                    current.push(ch);
                    has_token = true;
                }
            },
        }
    }

    if quote != QuoteState::None {
        return Err(CoreError::CliParse(
            "unterminated quote in command".to_string(),
        ));
    }

    if has_token {
        tokens.push(current);
    }

    Ok(tokens)
}
